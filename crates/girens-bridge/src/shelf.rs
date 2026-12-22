//! Books kept on this device, to read without the server; the keeping
//! itself is in the core, which every interface of Girens shares.

use girens_core::shelf;
pub(crate) use girens_core::shelf::{
    all, forget, local, note, note_position, open, page, pages, pending, read,
};
use girens_model::model::{Item as ModelItem, ItemKind};
use girens_model::ItemId;

use crate::books::{BookFile, BookFormat, BookInfo};
use crate::error::BridgeError;
use crate::types::Item;
use crate::Bridge;

/// A book that is kept on this device.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct KeptBook {
    /// The file that is kept, which is what it is opened and removed by.
    pub file_id: String,
    pub book_id: String,
    pub title: String,
    pub author: Option<String>,
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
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
        let epub = shelf::Epub {
            book: book_id,
            file: file_id,
            node: node_url,
            title,
            author,
            read_aloud,
            location,
            progress,
        };
        self.ister(move |server| async move { shelf::keep_epub(&server, epub).await })
            .await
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
        forget(&file_id);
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
