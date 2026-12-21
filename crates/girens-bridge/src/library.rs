//! What the connected server has.

use girens_model::ItemId;

use crate::types::{items, Item, ItemPage, Kind, Section, Sort};
use crate::{Bridge, BridgeError};

#[uniffi::export]
impl Bridge {
    /// The libraries of the server.
    pub async fn sections(&self) -> Result<Vec<Section>, BridgeError> {
        self.ask(|server| async move {
            let sections = server.sections().await?;
            Ok(sections.iter().map(Section::from).collect())
        })
        .await
    }

    /// What the user is in the middle of.
    pub async fn on_deck(&self) -> Result<Vec<Item>, BridgeError> {
        self.ask(|server| async move { Ok(items(&server.on_deck().await?)) })
            .await
    }

    pub async fn recently_added(&self) -> Result<Vec<Item>, BridgeError> {
        self.ask(|server| async move { Ok(items(&server.recently_added().await?)) })
            .await
    }

    /// The ways the library `section` can be sorted.
    pub async fn section_sorts(&self, section: String) -> Result<Vec<Sort>, BridgeError> {
        self.ask(move |server| async move {
            let sorts = server.section_sorts(ItemId::new(&section)).await?;
            Ok(sorts.iter().map(Sort::from).collect())
        })
        .await
    }

    /// `size` items of the library `section` from position `offset`, in
    /// the order `sort` (see [`Sort`]) or that of the server.
    pub async fn section_items(
        &self,
        section: String,
        offset: u32,
        size: u32,
        sort: Option<String>,
    ) -> Result<ItemPage, BridgeError> {
        self.ask(move |server| async move {
            let page = server
                .section_items(ItemId::new(&section), offset, size, sort.as_deref())
                .await?;
            Ok(page.into())
        })
        .await
    }

    /// The `size` newest of the library `section` of kind `kind`; of a
    /// library with music its albums.
    pub async fn section_newest(
        &self,
        section: String,
        kind: Kind,
        size: u32,
    ) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move {
            Ok(items(
                &server
                    .section_newest(ItemId::new(&section), kind.into(), size)
                    .await?,
            ))
        })
        .await
    }

    pub async fn item(&self, id: String) -> Result<Item, BridgeError> {
        self.ask(move |server| async move { Ok(Item::from(&server.item(ItemId::new(&id)).await?)) })
            .await
    }

    /// What an item holds directly: the seasons of a show, the episodes of
    /// a season, the albums of an artist, the tracks of an album.
    pub async fn children(&self, id: String) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move { Ok(items(&server.children(ItemId::new(&id)).await?)) })
            .await
    }

    pub async fn playlists(&self) -> Result<Vec<Item>, BridgeError> {
        self.ask(|server| async move { Ok(items(&server.playlists().await?)) })
            .await
    }

    /// `size` items of a playlist from position `offset`.
    pub async fn playlist_items(
        &self,
        id: String,
        offset: u32,
        size: u32,
    ) -> Result<ItemPage, BridgeError> {
        self.ask(move |server| async move {
            Ok(server
                .playlist_page(ItemId::new(&id), offset, size)
                .await?
                .into())
        })
        .await
    }

    /// At most `limit` items of one kind whose name matches `query`.
    pub async fn search(
        &self,
        query: String,
        kind: Kind,
        limit: u32,
    ) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move {
            Ok(items(&server.search(&query, kind.into(), limit).await?))
        })
        .await
    }

    pub async fn mark_watched(&self, id: String) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.mark_watched(ItemId::new(&id)).await })
            .await
    }

    pub async fn mark_unwatched(&self, id: String) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.mark_unwatched(ItemId::new(&id)).await })
            .await
    }

    /// Rates an item from 0 to 10.
    pub async fn rate(&self, id: String, rating: f32) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.rate(ItemId::new(&id), rating).await })
            .await
    }
}
