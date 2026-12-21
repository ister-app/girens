//! Books to read and comics: what a book is made of besides the chapters
//! one listens to, where the user is in it, and the series a comic library
//! is made of.
//!
//! A book to listen to is an album of chapters (see `map`); what is here
//! is for the readers, which get the pages from the node that has the
//! file.

use girens_model::model::Item;
use girens_model::{Error, ItemId, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::epub;
use crate::map::{self, Kind};
use crate::queries;
use crate::server::IsterServer;
use crate::wire;

static SHOWS_BOOKS_TO_READ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Has the lists of a library of books hold the books that can only be
/// read as well, for an app that has a reader. Without this they hold
/// what can be listened to.
pub fn show_books_to_read(show: bool) {
    SHOWS_BOOKS_TO_READ.store(show, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn shows_books_to_read() -> bool {
    SHOWS_BOOKS_TO_READ.load(std::sync::atomic::Ordering::Relaxed)
}

/// What kind of file a book is in, which decides how it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Epub,
    /// A comic: an archive of pictures.
    Cbz,
    /// The server makes pictures of its pages.
    Pdf,
    Other,
}

/// A file of a book that can be read.
#[derive(Debug, Clone)]
pub struct File {
    pub id: String,
    /// The node that hands out what is in it.
    pub node_url: String,
    pub format: Format,
    /// How many pages a comic has, once the server looked.
    pub pages: Option<u32>,
    /// Whether an epub comes with someone reading it aloud.
    pub read_aloud: bool,
}

#[derive(Debug, Clone)]
pub struct Book {
    /// The book as an album, the way lists show it.
    pub item: Item,
    pub series: Option<(String, String)>,
    /// Which one of its series it is; `1.5` exists.
    pub series_index: Option<f64>,
    pub files: Vec<File>,
    /// Whether it has chapters to listen to.
    pub listens: bool,
    /// Where the user is, as the reader that wrote it down put it.
    pub location: Option<String>,
    /// How far the user is in the whole book, 0 to 1.
    pub fraction: Option<f64>,
    pub finished: bool,
    /// Whether its pages turn from right to left, as manga does.
    pub right_to_left: bool,
}

#[derive(Debug, Clone)]
pub struct Series {
    pub id: String,
    pub name: String,
    pub year: Option<u32>,
    pub cover: Option<String>,
    pub cover_blur: Option<String>,
    pub summary: Option<String>,
    pub right_to_left: bool,
    /// The volumes in order; empty in a list of series.
    pub books: Vec<Book>,
}

/// What a comic is made of.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// `CBZ`, `PDF` or `EPUB`.
    pub format: String,
    pub page_count: Option<u32>,
    #[serde(default)]
    pages: Vec<Value>,
}

impl Manifest {
    /// How many pages there are to show.
    pub fn pages(&self) -> u32 {
        self.page_count.unwrap_or(self.pages.len() as u32)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFile {
    id: String,
    format: Option<String>,
    page_count: Option<u32>,
    media_overlays: Option<bool>,
    directory: wire::Directory,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireStatus {
    #[serde(default)]
    watched: bool,
    reading_location: Option<String>,
    reading_progress: Option<f64>,
}

#[derive(Deserialize)]
struct WireProgress {
    mode: String,
    progress: f64,
    finished: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireSeriesRef {
    id: String,
    name: String,
    reading_direction: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireBook {
    #[serde(flatten)]
    book: wire::Book,
    series_index: Option<f64>,
    series: Option<WireSeriesRef>,
    epub_files: Option<Vec<WireFile>>,
    watch_status: Option<Vec<WireStatus>>,
    progress: Option<WireProgress>,
    metadata: Option<Vec<wire::Metadata>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireSeries {
    id: String,
    name: String,
    #[serde(default)]
    start_year: u32,
    reading_direction: Option<String>,
    cover: Option<wire::Image>,
    metadata: Option<Vec<wire::Metadata>>,
    books: Option<Vec<WireBook>>,
}

fn format(name: Option<&str>) -> Format {
    match name.unwrap_or_default() {
        "EPUB" => Format::Epub,
        "CBZ" => Format::Cbz,
        "PDF" => Format::Pdf,
        _ => Format::Other,
    }
}

fn right_to_left(direction: Option<&str>) -> bool {
    direction == Some("RTL")
}

impl IsterServer {
    fn book_read(&self, book: WireBook) -> Book {
        let context = self.context();
        let mut item = context.book(&book.book);
        context.describe_as(&mut item, book.metadata.as_deref().unwrap_or_default());
        // The title of a book is cleaner than what its metadata calls it.
        item.title = book.book.title.clone();
        let statuses = book.watch_status.unwrap_or_default();
        let status = statuses
            .iter()
            .find(|status| status.reading_location.is_some())
            .or(statuses.first());
        let reading = book
            .progress
            .as_ref()
            .filter(|progress| progress.mode == "READING");
        Book {
            listens: !book.book.chapters.is_empty(),
            series_index: book.series_index,
            files: book
                .epub_files
                .unwrap_or_default()
                .into_iter()
                .map(|file| File {
                    format: format(file.format.as_deref()),
                    node_url: file.directory.serving_node.url,
                    pages: file.page_count,
                    read_aloud: file.media_overlays.unwrap_or(false),
                    id: file.id,
                })
                .collect(),
            location: status.and_then(|status| status.reading_location.clone()),
            fraction: reading
                .map(|progress| progress.progress)
                .or(status.and_then(|status| status.reading_progress)),
            finished: book.progress.as_ref().is_some_and(|progress| progress.finished)
                || status.is_some_and(|status| status.watched),
            right_to_left: right_to_left(
                book.series
                    .as_ref()
                    .and_then(|series| series.reading_direction.as_deref()),
            ),
            series: book.series.map(|series| (series.id, series.name)),
            item,
        }
    }

    fn series_read(&self, series: WireSeries) -> Series {
        let mut described = Item::default();
        self.context()
            .describe_as(&mut described, series.metadata.as_deref().unwrap_or_default());
        let cover = series.cover.as_slice();
        Series {
            name: series.name,
            year: Some(series.start_year).filter(|year| *year > 0),
            cover: map::cover(cover),
            cover_blur: map::cover_blur(cover),
            summary: described.summary,
            right_to_left: right_to_left(series.reading_direction.as_deref()),
            books: series
                .books
                .unwrap_or_default()
                .into_iter()
                .map(|book| self.book_read(book))
                .collect(),
            id: series.id,
        }
    }

    /// A book with what there is to read of it and where the user is.
    pub async fn book_to_read(&self, id: ItemId) -> Result<Book> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            book_by_id: Option<WireBook>,
        }
        let (kind, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        if kind != Kind::Book {
            return Err(Error::NotFound(id));
        }
        let answer: Answer = self.query(queries::BOOK_TO_READ, json!({ "id": uuid })).await?;
        answer
            .book_by_id
            .map(|book| self.book_read(book))
            .ok_or(Error::NotFound(id))
    }

    /// The libraries of comics, which are browsed by series: their id and
    /// their name.
    pub async fn comic_libraries(&self) -> Result<Vec<(String, String)>> {
        #[derive(Deserialize)]
        struct Libraries {
            #[serde(default)]
            libraries: Vec<wire::Library>,
        }
        let answer: Libraries = self.query(queries::LIBRARIES, json!({})).await?;
        Ok(answer
            .libraries
            .into_iter()
            .filter(|library| library.kind == "COMIC")
            .map(|library| (library.id, library.name))
            .collect())
    }

    /// `size` series of a comic library from position `offset`, and how
    /// many there are.
    pub async fn comic_series(&self, library: &str, offset: u32, size: u32) -> Result<(Vec<Series>, u32)> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            #[serde(default)]
            content: Vec<WireSeries>,
            #[serde(default)]
            total_elements: u32,
        }
        #[derive(Deserialize)]
        struct Answer {
            series: Option<Page>,
        }
        let size = size.clamp(1, 200);
        let variables = json!({ "library": library, "page": offset / size, "size": size });
        let answer: Answer = self.query(queries::SERIES_LIST, variables).await?;
        let Some(page) = answer.series else {
            return Ok((Vec::new(), 0));
        };
        Ok((
            page.content
                .into_iter()
                .map(|series| self.series_read(series))
                .collect(),
            page.total_elements,
        ))
    }

    /// A series with its volumes.
    pub async fn series(&self, id: &str) -> Result<Series> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            series_by_id: Option<WireSeries>,
        }
        let answer: Answer = self.query(queries::SERIES, json!({ "id": id })).await?;
        answer
            .series_by_id
            .map(|series| self.series_read(series))
            .ok_or_else(|| Error::Server(format!("there is no series {id}")))
    }

    /// Writes down where the user is in a book: `location` as the reader
    /// puts it, `fraction` of the whole book from 0 to 1. At 1 the server
    /// takes the book as read.
    pub async fn set_reading_progress(&self, book: ItemId, location: &str, fraction: f64) -> Result<()> {
        let (_, uuid) = map::split(book).ok_or(Error::NotFound(book))?;
        let variables = json!({
            "book": uuid,
            "location": location,
            "progress": fraction.clamp(0.0, 1.0),
        });
        let _: Value = self.query(queries::UPDATE_READING_PROGRESS, variables).await?;
        Ok(())
    }

    /// Has the pages of a series turn from right to left or from left to
    /// right for this user, on all their devices; `None` leaves it to what
    /// the series is by itself.
    pub async fn set_series_direction(&self, series: &str, right_to_left: Option<bool>) -> Result<()> {
        let direction = right_to_left.map(|rtl| if rtl { "RTL" } else { "LTR" });
        let variables = json!({ "series": series, "direction": direction });
        let _: Value = self.query(queries::SET_SERIES_DIRECTION, variables).await?;
        Ok(())
    }

    /// What the comic in the file `file` is made of, asked of the node that
    /// has it.
    pub async fn comic_manifest(&self, node_url: &str, file: &str) -> Result<Manifest> {
        let url = format!(
            "{}/comic/{file}/manifest?token={}",
            node_url.trim_end_matches('/'),
            self.stream_token()
        );
        let bytes = girens_model::net::download(&url).await?;
        serde_json::from_slice(&bytes).map_err(|source| Error::Decode {
            url: "comic manifest".into(),
            source,
        })
    }

    /// Where the picture of page `index` (from 0) of a comic is, no wider
    /// than `width` when one is given.
    pub fn comic_page_url(&self, node_url: &str, file: &str, index: u32, width: Option<u32>) -> String {
        let base = format!("{}/comic/{file}/page/{index}", node_url.trim_end_matches('/'));
        let token = self.stream_token();
        match width {
            Some(width) => format!("{base}?width={width}&token={token}"),
            None => format!("{base}?token={token}"),
        }
    }

    /// Where the file `path` out of an epub is.
    pub fn epub_resource_url(&self, node_url: &str, file: &str, path: &str) -> String {
        format!(
            "{}/epub/{file}/resource/{}?token={}",
            node_url.trim_end_matches('/'),
            epub::encoded(path),
            self.stream_token()
        )
    }

    /// One file out of an epub.
    pub async fn epub_resource(&self, node_url: &str, file: &str, path: &str) -> Result<Vec<u8>> {
        girens_model::net::download(&self.epub_resource_url(node_url, file, path)).await
    }

    /// Which sound reads which sentence of a chapter, from the media overlay
    /// at `path` in the epub.
    pub async fn epub_read_aloud(&self, node_url: &str, file: &str, path: &str) -> Result<Vec<epub::Spoken>> {
        let bytes = self.epub_resource(node_url, file, path).await?;
        Ok(epub::read_aloud(path, &String::from_utf8_lossy(&bytes)))
    }

    /// What the epub in the file `file` is made of, with its table of
    /// contents.
    pub async fn epub_package(&self, node_url: &str, file: &str) -> Result<(epub::Package, Vec<epub::Entry>)> {
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        let container = text(self.epub_resource(node_url, file, "META-INF/container.xml").await?);
        let path = epub::rootfile(&container)
            .ok_or_else(|| Error::Server("the epub does not say where its package is".into()))?;
        let package = text(self.epub_resource(node_url, file, &path).await?);
        let package = epub::package(&path, &package)
            .map_err(|err| Error::Server(format!("the package of the epub cannot be read: {err}")))?;
        // A book without a table of contents still reads from front to back.
        let contents = match &package.contents {
            Some(epub::Contents::Nav(path)) => self
                .epub_resource(node_url, file, path)
                .await
                .map(|bytes| epub::nav(path, &text(bytes)))
                .unwrap_or_default(),
            Some(epub::Contents::Ncx(path)) => self
                .epub_resource(node_url, file, path)
                .await
                .map(|bytes| epub::ncx(path, &text(bytes)))
                .unwrap_or_default(),
            None => Vec::new(),
        };
        Ok((package, contents))
    }
}
