//! Books kept on this device, to read without the server: every file of
//! an epub, laid out as it is in the book, with a note of what book it is
//! and where the user is in it. Reading a kept book asks the server
//! nothing; where the user got to is told once the server is there again.

use std::fs;
use std::path::PathBuf;

use girens_ister::epub;
use girens_model::model::{Item as ModelItem, ItemKind};
use girens_model::ItemId;

use crate::books::{BookFile, BookFormat, BookInfo};
use crate::error::BridgeError;
use crate::types::Item;
use crate::Bridge;

/// A book that is kept on this device.
#[derive(Debug, Clone, uniffi::Record)]
pub struct KeptBook {
    /// The file that is kept, which is what it is opened and removed by.
    pub file_id: String,
    pub book_id: String,
    pub title: String,
    pub author: Option<String>,
}

/// What is written down about a kept book.
#[derive(Debug, Clone, Default, PartialEq)]
struct Note {
    book: String,
    node: String,
    title: String,
    author: Option<String>,
    read_aloud: bool,
    /// How many pages it has, for a comic: those are kept as pictures.
    pages: Option<u32>,
    /// Whether the pages of a comic turn from right to left.
    right_to_left: bool,
    location: Option<String>,
    progress: Option<f64>,
    /// Whether the server still has to hear where the user is.
    pending: bool,
}

impl Note {
    /// One `name<tab>value` a line; a value has no line ends.
    fn written(&self) -> String {
        let clean = |text: &str| text.replace(['\n', '\r'], " ");
        let mut lines = vec![
            format!("book\t{}", clean(&self.book)),
            format!("node\t{}", clean(&self.node)),
            format!("title\t{}", clean(&self.title)),
            format!("read_aloud\t{}", self.read_aloud),
            format!("pending\t{}", self.pending),
        ];
        if let Some(author) = &self.author {
            lines.push(format!("author\t{}", clean(author)));
        }
        if let Some(location) = &self.location {
            lines.push(format!("location\t{}", clean(location)));
        }
        if let Some(progress) = self.progress {
            lines.push(format!("progress\t{progress}"));
        }
        if let Some(pages) = self.pages {
            lines.push(format!("pages\t{pages}"));
            lines.push(format!("right_to_left\t{}", self.right_to_left));
        }
        lines.join("\n")
    }

    fn read(text: &str) -> Option<Self> {
        let mut note = Note::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('\t') else {
                continue;
            };
            match name {
                "book" => note.book = value.to_owned(),
                "node" => note.node = value.to_owned(),
                "title" => note.title = value.to_owned(),
                "author" => note.author = Some(value.to_owned()),
                "read_aloud" => note.read_aloud = value == "true",
                "pending" => note.pending = value == "true",
                "location" => note.location = Some(value.to_owned()),
                "progress" => note.progress = value.parse().ok(),
                "pages" => note.pages = value.parse().ok(),
                "right_to_left" => note.right_to_left = value == "true",
                _ => {}
            }
        }
        (!note.book.is_empty()).then_some(note)
    }
}

fn shelf() -> PathBuf {
    girens_core::host::config_dir().join("books")
}

/// Whether an id is safe as the name of a folder.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn folder(file: &str) -> Option<PathBuf> {
    plain(file).then(|| shelf().join(file))
}

/// Where the file `path` of the epub is kept; none for a path that would
/// lead out of the folder of the book.
fn place(file: &str, path: &str) -> Option<PathBuf> {
    Some(folder(file)?.join("files").join(inside(path)?))
}

/// A path of an epub as one below a folder; none for one that leads out.
fn inside(path: &str) -> Option<PathBuf> {
    let mut inside = PathBuf::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            part if part.contains('\\') => return None,
            part => inside.push(part),
        }
    }
    (!inside.as_os_str().is_empty()).then_some(inside)
}

fn note(file: &str) -> Option<Note> {
    Note::read(&fs::read_to_string(folder(file)?.join("book")).ok()?)
}

fn write_note(file: &str, note: &Note) -> std::io::Result<()> {
    let folder = folder(file).ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("book"), note.written())
}

/// The files that are kept, with what is written down about each.
fn all() -> Vec<(String, Note)> {
    let Ok(entries) = fs::read_dir(shelf()) else {
        return Vec::new();
    };
    let mut all: Vec<(String, Note)> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|file| note(&file).map(|note| (file, note)))
        .collect();
    all.sort_by_key(|kept| kept.1.title.to_lowercase());
    all
}

/// One file of a kept epub; none when the book is not kept.
pub(crate) fn read(file: &str, path: &str) -> Option<Vec<u8>> {
    note(file)?;
    fs::read(place(file, path)?).ok()
}

/// Where a file of a kept epub is on this device, for what plays it.
pub(crate) fn local(file: &str, path: &str) -> Option<String> {
    note(file)?;
    Some(place(file, path)?.to_string_lossy().into_owned())
}

/// How many pages a kept comic has; none when it is not kept.
pub(crate) fn pages(file: &str) -> Option<u32> {
    note(file)?.pages
}

/// Where page `index` of a kept comic is on this device.
pub(crate) fn page(file: &str, index: u32) -> Option<PathBuf> {
    pages(file)?;
    place(file, &format!("pages/{index}")).filter(|place| place.is_file())
}

/// Where page `index` of a comic that is being kept goes.
pub(crate) fn page_place(file: &str, index: u32) -> Option<PathBuf> {
    place(file, &format!("pages/{index}"))
}

/// What there is to say about a comic that is kept.
pub(crate) struct Comic {
    pub book: String,
    pub node: String,
    pub title: String,
    pub author: Option<String>,
    pub pages: u32,
    pub right_to_left: bool,
    pub location: Option<String>,
    pub progress: Option<f64>,
}

/// Writes down that all pages of a comic are here.
pub(crate) fn note_comic(file: &str, comic: Comic) -> std::io::Result<()> {
    let note = Note {
        book: comic.book,
        node: comic.node,
        title: comic.title,
        author: comic.author,
        read_aloud: false,
        pages: Some(comic.pages),
        right_to_left: comic.right_to_left,
        location: comic.location,
        progress: comic.progress,
        pending: false,
    };
    write_note(file, &note)
}

/// Takes away what is here of a book.
pub(crate) fn forget(file: &str) {
    if let Some(folder) = folder(file) {
        let _ = fs::remove_dir_all(folder);
    }
}

/// What a kept epub is made of, with its table of contents.
pub(crate) fn open(file: &str) -> Option<(epub::Package, Vec<epub::Entry>)> {
    let text = |path: &str| read(file, path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let path = epub::rootfile(&text("META-INF/container.xml")?)?;
    let package = epub::package(&path, &text(&path)?).ok()?;
    let contents = match &package.contents {
        Some(epub::Contents::Nav(path)) => text(path).map(|nav| epub::nav(path, &nav)),
        Some(epub::Contents::Ncx(path)) => text(path).map(|ncx| epub::ncx(path, &ncx)),
        None => None,
    };
    Some((package, contents.unwrap_or_default()))
}

/// Writes down where the user is in a book, for every kept file of it.
/// `sent` tells whether the server heard it too. Whether one was kept.
pub(crate) fn note_position(book: &str, location: &str, progress: f64, sent: bool) -> bool {
    let mut kept = false;
    for (file, mut note) in all().into_iter().filter(|(_, note)| note.book == book) {
        note.location = Some(location.to_owned());
        note.progress = Some(progress);
        note.pending = !sent;
        kept |= write_note(&file, &note).is_ok();
    }
    kept
}

/// Where the user got to in a book while the server was not there.
pub(crate) fn pending(book: &str) -> Option<(String, f64)> {
    all()
        .into_iter()
        .find(|(_, note)| note.book == book && note.pending)
        .and_then(|(_, note)| Some((note.location?, note.progress.unwrap_or(0.0))))
}

#[uniffi::export]
impl Bridge {
    /// Keeps the epub in a file of a book on this device: all of it is
    /// fetched now. `location` and `progress` are where the user is.
    #[allow(clippy::too_many_arguments)]
    pub async fn keep_book(
        &self,
        book_id: String,
        file_id: String,
        node_url: String,
        title: String,
        author: Option<String>,
        read_aloud: bool,
        location: Option<String>,
        progress: Option<f64>,
    ) -> Result<(), BridgeError> {
        if place(&file_id, "x").is_none() {
            return Err(BridgeError::failed("this book cannot be kept"));
        }
        let file = file_id.clone();
        let node = node_url.clone();
        let fetched = self
            .ister(move |server| async move {
                let io = |err: std::io::Error| girens_model::Error::Server(format!("the book could not be kept: {err}"));
                let keep = |path: &str, bytes: &[u8]| -> girens_model::Result<()> {
                    let place = place(&file, path)
                        .ok_or_else(|| girens_model::Error::Server("the book has a file that cannot be kept".into()))?;
                    if let Some(parent) = place.parent() {
                        fs::create_dir_all(parent).map_err(io)?;
                    }
                    fs::write(place, bytes).map_err(io)
                };
                let container = server.epub_resource(&node, &file, "META-INF/container.xml").await?;
                keep("META-INF/container.xml", &container)?;
                let path = epub::rootfile(&String::from_utf8_lossy(&container))
                    .ok_or_else(|| girens_model::Error::Server("the epub does not say where its package is".into()))?;
                let package = server.epub_resource(&node, &file, &path).await?;
                keep(&path, &package)?;
                for path in epub::manifest(&path, &String::from_utf8_lossy(&package)) {
                    // A file the package names and the epub lacks is not missed in reading either.
                    match server.epub_resource(&node, &file, &path).await {
                        Ok(bytes) => keep(&path, &bytes)?,
                        Err(girens_model::Error::Status { .. }) => {}
                        Err(err) => return Err(err),
                    }
                }
                Ok(())
            })
            .await;
        let noted = fetched.and_then(|()| {
            let note = Note {
                book: book_id,
                node: node_url,
                title,
                author,
                read_aloud,
                pages: None,
                right_to_left: false,
                location,
                progress,
                pending: false,
            };
            write_note(&file_id, &note).map_err(|err| BridgeError::failed(format!("the book could not be kept: {err}")))
        });
        if noted.is_err() {
            // Half a book is no book.
            if let Some(folder) = folder(&file_id) {
                let _ = fs::remove_dir_all(folder);
            }
        }
        noted
    }

    /// The books that are kept on this device, by their title. Works
    /// without the server.
    pub fn kept_books(&self) -> Vec<KeptBook> {
        all()
            .into_iter()
            .map(|(file_id, note)| KeptBook {
                file_id,
                book_id: note.book,
                title: note.title,
                author: note.author,
            })
            .collect()
    }

    pub fn is_book_kept(&self, file_id: String) -> bool {
        note(&file_id).is_some()
    }

    /// No longer keeps a book on this device.
    pub fn forget_book(&self, file_id: String) {
        if let Some(folder) = folder(&file_id) {
            let _ = fs::remove_dir_all(folder);
        }
    }

    /// A kept book as the reader wants it, with where the user was in it.
    /// Works without the server.
    pub fn kept_book(&self, file_id: String) -> Option<BookInfo> {
        let note = note(&file_id)?;
        let id = ItemId::new(&note.book);
        let item = ModelItem {
            rating_key: id,
            key: note.book.clone(),
            kind: ItemKind::Album,
            title: note.title,
            parent_title: note.author,
            ..ModelItem::default()
        };
        Some(BookInfo {
            item: Item::from(&item),
            series_id: None,
            series: None,
            series_index: None,
            files: vec![BookFile {
                id: file_id,
                node_url: note.node,
                format: if note.pages.is_some() { BookFormat::Cbz } else { BookFormat::Epub },
                pages: note.pages,
                read_aloud: note.read_aloud,
            }],
            listens: false,
            location: note.location,
            progress: note.progress,
            finished: false,
            right_to_left: note.right_to_left,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_reads_back_as_it_was_written() {
        let note = Note {
            book: "book-1".into(),
            node: "http://node".into(),
            title: "A title\nover two lines".into(),
            author: Some("Someone".into()),
            read_aloud: true,
            pages: Some(24),
            right_to_left: true,
            location: Some("ister:v1;spine=a;block=2".into()),
            progress: Some(0.25),
            pending: true,
        };
        let read = Note::read(&note.written()).unwrap();
        assert_eq!(read.title, "A title over two lines");
        assert_eq!(Note { title: note.title.clone(), ..read }, note);
    }

    #[test]
    fn a_note_without_a_book_is_none() {
        assert_eq!(Note::read("title\tx"), None);
    }

    #[test]
    fn a_path_cannot_leave_the_folder_of_its_book() {
        assert_eq!(inside("OEBPS/../../x"), None);
        assert_eq!(inside("a\\..\\b"), None);
        assert_eq!(inside(""), None);
        assert!(!plain("../abc"));
        assert!(plain("abc-123"));
        assert_eq!(inside("/OEBPS/./ch1.xhtml"), Some(PathBuf::from("OEBPS/ch1.xhtml")));
    }
}
