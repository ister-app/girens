//! Books to read and comics of an Ister server: what there is to read of
//! a book, the series of a comic library, the pages of a comic and the
//! files of an epub. Another server has none of this.

use std::future::Future;

use girens_ister::books as wire;
use girens_ister::IsterServer;
use girens_model::ItemId;

use crate::error::BridgeError;
use crate::types::Item;
use crate::{server, Bridge};

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum BookFormat {
    Epub,
    /// A comic: an archive of pictures.
    Cbz,
    /// The server makes pictures of its pages.
    Pdf,
    Other,
}

/// A file of a book that can be read.
#[derive(Debug, Clone, uniffi::Record)]
pub struct BookFile {
    pub id: String,
    /// The node that hands out what is in it; goes back in with the id.
    pub node_url: String,
    pub format: BookFormat,
    pub pages: Option<u32>,
    /// Whether an epub comes with someone reading it aloud.
    pub read_aloud: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct BookInfo {
    pub item: Item,
    pub series_id: Option<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub files: Vec<BookFile>,
    /// Whether it has chapters to listen to.
    pub listens: bool,
    /// Where the user is, as the reader that wrote it down put it.
    pub location: Option<String>,
    /// How far the user is in the whole book, 0 to 1.
    pub progress: Option<f64>,
    pub finished: bool,
    pub right_to_left: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ComicLibrary {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ComicSeries {
    pub id: String,
    pub title: String,
    pub year: Option<u32>,
    /// What to hand to `Bridge::cover` as the picture, with the id.
    pub cover: Option<String>,
    pub cover_blur: Option<String>,
    pub summary: Option<String>,
    pub right_to_left: bool,
    /// The volumes in order; empty in a list of series.
    pub books: Vec<BookInfo>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ComicSeriesPage {
    pub series: Vec<ComicSeries>,
    pub total: u32,
}

/// One document of an epub, in reading order.
#[derive(Debug, Clone, uniffi::Record)]
pub struct EpubChapter {
    /// What a reading position names it by.
    pub id: String,
    pub path: String,
    /// The file to ask [`Bridge::epub_read_aloud`] with, when the chapter
    /// comes with someone reading it aloud.
    pub read_aloud: Option<String>,
}

/// A sentence of a chapter and the sound that reads it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct EpubSpoken {
    /// The id of the sentence in the chapter.
    pub fragment: String,
    /// Where the sound is to be played from.
    pub audio_url: String,
    pub begin_ms: u64,
    /// 0 when the sentence runs to the end of the sound.
    pub end_ms: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EpubEntry {
    pub title: String,
    pub path: String,
    pub fragment: Option<String>,
    pub depth: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EpubBook {
    pub title: Option<String>,
    pub chapters: Vec<EpubChapter>,
    pub contents: Vec<EpubEntry>,
}

fn book(book: wire::Book) -> BookInfo {
    let (series_id, series) = book.series.unzip();
    BookInfo {
        item: Item::from(&book.item),
        series_id,
        series,
        series_index: book.series_index,
        files: book
            .files
            .into_iter()
            .map(|file| BookFile {
                id: file.id,
                node_url: file.node_url,
                format: match file.format {
                    wire::Format::Epub => BookFormat::Epub,
                    wire::Format::Cbz => BookFormat::Cbz,
                    wire::Format::Pdf => BookFormat::Pdf,
                    wire::Format::Other => BookFormat::Other,
                },
                pages: file.pages,
                read_aloud: file.read_aloud,
            })
            .collect(),
        listens: book.listens,
        location: book.location,
        progress: book.fraction,
        finished: book.finished,
        right_to_left: book.right_to_left,
    }
}

fn series(series: wire::Series) -> ComicSeries {
    ComicSeries {
        id: series.id,
        title: series.name,
        year: series.year,
        cover: series.cover,
        cover_blur: series.cover_blur,
        summary: series.summary,
        right_to_left: series.right_to_left,
        books: series.books.into_iter().map(book).collect(),
    }
}

impl Bridge {
    /// Asks the connected server about its books, off the thread of the
    /// core. Only an Ister server has them to read.
    async fn books<T, Ask, Asking>(&self, ask: Ask) -> Result<T, BridgeError>
    where
        T: Send + 'static,
        Ask: FnOnce(IsterServer) -> Asking + Send + 'static,
        Asking: Future<Output = girens_model::Result<T>> + Send + 'static,
    {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server has no books to read"));
            };
            Ok(girens_core::runtime::run(ask(ister)).await?)
        })
        .await
    }

    /// What is kept on this device, or else what the server answers.
    async fn books_or<T, Ask, Asking>(&self, kept: Option<T>, ask: Ask) -> Result<T, BridgeError>
    where
        T: Send + 'static,
        Ask: FnOnce(IsterServer) -> Asking + Send + 'static,
        Asking: Future<Output = girens_model::Result<T>> + Send + 'static,
    {
        match kept {
            Some(kept) => Ok(kept),
            None => self.books(ask).await,
        }
    }

    fn reads_books(&self) -> impl Future<Output = Result<bool, BridgeError>> + '_ {
        self.on_core(|| async { Ok(server()?.as_ister().is_some()) })
    }
}

#[uniffi::export]
impl Bridge {
    /// What there is to read of the book `item` and where the user is in
    /// it; nothing for what is not a book of an Ister server.
    pub async fn book_info(&self, item: String) -> Result<Option<BookInfo>, BridgeError> {
        if !item.starts_with("book-") || !self.reads_books().await? {
            return Ok(None);
        }
        // Where the user got to without the server is told to it first.
        let behind = crate::shelf::pending(&item);
        self.books(move |server| async move {
            let id = ItemId::new(&item);
            if let Some((location, progress)) = behind {
                if server.set_reading_progress(id, &location, progress).await.is_ok() {
                    crate::shelf::note_position(&item, &location, progress, true);
                }
            }
            Ok(Some(book(server.book_to_read(id).await?)))
        })
        .await
    }

    /// The libraries of comics, which are browsed by series. None on a
    /// server that has no comics.
    pub async fn comic_libraries(&self) -> Result<Vec<ComicLibrary>, BridgeError> {
        if !self.reads_books().await? {
            return Ok(Vec::new());
        }
        self.books(|server| async move {
            Ok(server
                .comic_libraries()
                .await?
                .into_iter()
                .map(|(id, title)| ComicLibrary { id, title })
                .collect())
        })
        .await
    }

    /// `size` series of a comic library from position `offset`.
    pub async fn comic_series(
        &self,
        library: String,
        offset: u32,
        size: u32,
    ) -> Result<ComicSeriesPage, BridgeError> {
        self.books(move |server| async move {
            let (found, total) = server.comic_series(&library, offset, size).await?;
            Ok(ComicSeriesPage {
                series: found.into_iter().map(series).collect(),
                total,
            })
        })
        .await
    }

    /// A series with its volumes.
    pub async fn comic_series_details(&self, id: String) -> Result<ComicSeries, BridgeError> {
        self.books(move |server| async move { Ok(series(server.series(&id).await?)) })
            .await
    }

    /// Writes down where the user is in the book `item`: `location` as the
    /// reader puts it, `progress` of the whole book from 0 to 1.
    pub async fn set_reading_progress(
        &self,
        item: String,
        location: String,
        progress: f64,
    ) -> Result<(), BridgeError> {
        // A kept book remembers it here too, and reads on without the server.
        let kept = crate::shelf::note_position(&item, &location, progress, false);
        let (book, place) = (item.clone(), location.clone());
        let sent = self
            .books(move |server| async move {
                server
                    .set_reading_progress(ItemId::new(&item), &location, progress)
                    .await
            })
            .await;
        match sent {
            Ok(()) => {
                if kept {
                    crate::shelf::note_position(&book, &place, progress, true);
                }
                Ok(())
            }
            Err(_) if kept => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Has the pages of a series turn from right to left or not, for this
    /// user on all their devices; nothing leaves it to the series.
    pub async fn set_comic_direction(
        &self,
        series: String,
        right_to_left: Option<bool>,
    ) -> Result<(), BridgeError> {
        self.books(move |server| async move {
            server.set_series_direction(&series, right_to_left).await
        })
        .await
    }

    /// How many pages the comic in a file has.
    pub async fn comic_pages(&self, file: String, node_url: String) -> Result<u32, BridgeError> {
        if let Some(pages) = crate::shelf::pages(&file) {
            return Ok(pages);
        }
        self.books(move |server| async move {
            Ok(server.comic_manifest(&node_url, &file).await?.pages())
        })
        .await
    }

    /// Keeps the comic in a file of a book on this device: all its pages
    /// are fetched now, as they are. `location` and `progress` are where
    /// the user is.
    #[allow(clippy::too_many_arguments)]
    pub async fn keep_comic(
        &self,
        book_id: String,
        file_id: String,
        node_url: String,
        title: String,
        author: Option<String>,
        right_to_left: bool,
        location: Option<String>,
        progress: Option<f64>,
    ) -> Result<(), BridgeError> {
        use crate::shelf;
        if shelf::page_place(&file_id, 0).is_none() {
            return Err(BridgeError::failed("this comic cannot be kept"));
        }
        let file = file_id.clone();
        let kept = self
            .on_core(move || async move {
                use girens_core::covers;
                let server = server()?;
                let Some(ister) = server.as_ister().cloned() else {
                    return Err(BridgeError::failed("only an Ister server has comics"));
                };
                let (node, of) = (node_url.clone(), file.clone());
                let manifest = ister.clone();
                let pages = girens_core::runtime::run(async move { manifest.comic_manifest(&node, &of).await })
                    .await?
                    .pages();
                for index in 0..pages {
                    let place = shelf::page_place(&file, index)
                        .ok_or_else(|| BridgeError::failed("the comic has a page that cannot be kept"))?;
                    if let Some(parent) = place.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|err| BridgeError::failed(format!("the comic could not be kept: {err}")))?;
                    }
                    covers::fetch_url(ister.comic_page_url(&node_url, &file, index, None), &place)
                        .await
                        .map_err(|err| BridgeError::failed(format!("page {} could not be fetched: {err}", index + 1)))?;
                }
                let comic = shelf::Comic {
                    book: book_id,
                    node: node_url,
                    title,
                    author,
                    pages,
                    right_to_left,
                    location,
                    progress,
                };
                shelf::note_comic(&file, comic)
                    .map_err(|err| BridgeError::failed(format!("the comic could not be kept: {err}")))
            })
            .await;
        if kept.is_err() {
            // Half a comic is no comic.
            shelf::forget(&file_id);
        }
        kept
    }

    /// Makes sure the picture of page `index` (from 0) of a comic is on
    /// the device, no wider than `width` (0 for as it is), and says where.
    pub async fn comic_page(
        &self,
        file: String,
        node_url: String,
        index: u32,
        width: u32,
    ) -> Result<Option<String>, BridgeError> {
        // A kept comic has its pages here, as they are.
        if let Some(page) = crate::shelf::page(&file, index) {
            return Ok(Some(page.to_string_lossy().into_owned()));
        }
        self.on_core(move || async move {
            use girens_core::covers;
            let server = server()?;
            let Some(ister) = server.as_ister() else {
                return Ok(None);
            };
            let width = Some(width).filter(|width| *width > 0);
            let name = format!("page{index}w{}", width.unwrap_or(0));
            let target = covers::photo_target(&server, &file, &name);
            let url = ister.comic_page_url(&node_url, &file, index, width);
            if let Err(err) = covers::fetch_url(url, &target).await {
                log::warn!("Could not download page {index} of the comic {file}: {err}");
                return Ok(None);
            }
            Ok(Some(target.to_string_lossy().into_owned()))
        })
        .await
    }

    /// What the epub in a file is made of.
    pub async fn epub_open(&self, file: String, node_url: String) -> Result<EpubBook, BridgeError> {
        self.books_or(crate::shelf::open(&file), move |server| async move {
            server.epub_package(&node_url, &file).await
        })
        .await
        .map(|(package, contents)| {
            EpubBook {
                title: package.title,
                chapters: package
                    .chapters
                    .into_iter()
                    .map(|chapter| EpubChapter {
                        id: chapter.id,
                        path: chapter.path,
                        read_aloud: chapter.read_aloud,
                    })
                    .collect(),
                contents: contents
                    .into_iter()
                    .map(|entry| EpubEntry {
                        title: entry.title,
                        path: entry.path,
                        fragment: entry.fragment,
                        depth: entry.depth,
                    })
                    .collect(),
            }
        })
    }

    /// Which sound reads which sentence of a chapter: `path` is the
    /// chapter's `read_aloud`.
    pub async fn epub_read_aloud(
        &self,
        file: String,
        node_url: String,
        path: String,
    ) -> Result<Vec<EpubSpoken>, BridgeError> {
        // Of a kept book the sound is on this device as well.
        if let Some(bytes) = crate::shelf::read(&file, &path) {
            let spoken = girens_ister::epub::read_aloud(&path, &String::from_utf8_lossy(&bytes));
            return Ok(spoken
                .into_iter()
                .filter_map(|one| {
                    Some(EpubSpoken {
                        audio_url: crate::shelf::local(&file, &one.audio)?,
                        fragment: one.fragment,
                        begin_ms: one.begin_ms,
                        end_ms: one.end_ms,
                    })
                })
                .collect());
        }
        self.books(move |server| async move {
            let spoken = server.epub_read_aloud(&node_url, &file, &path).await?;
            Ok(spoken
                .into_iter()
                .map(|one| EpubSpoken {
                    audio_url: server.epub_resource_url(&node_url, &file, &one.audio),
                    fragment: one.fragment,
                    begin_ms: one.begin_ms,
                    end_ms: one.end_ms,
                })
                .collect())
        })
        .await
    }

    /// One file out of an epub: a chapter, a picture, a style sheet.
    pub async fn epub_resource(
        &self,
        file: String,
        node_url: String,
        path: String,
    ) -> Result<Vec<u8>, BridgeError> {
        self.books_or(crate::shelf::read(&file, &path), move |server| async move {
            server.epub_resource(&node_url, &file, &path).await
        })
        .await
    }
}
