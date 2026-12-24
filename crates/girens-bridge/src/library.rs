//! What the connected server has.

use girens_model::ItemId;

use girens_core::session::Session;
use girens_core::store;

use crate::types::{items, ArtistDiscover, CastMember, Discover, Item, ItemPage, Kind, Section, Sort};
use crate::{Bridge, BridgeError};

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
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

    /// The ways the library `section` can be sorted, browsed by `of` (see
    /// [`Section::kinds`]).
    pub async fn section_sorts(
        &self,
        section: String,
        of: Option<Kind>,
    ) -> Result<Vec<Sort>, BridgeError> {
        self.ask(move |server| async move {
            let sorts = server
                .section_sorts(ItemId::new(&section), of.map(Into::into))
                .await?;
            Ok(sorts.iter().map(Sort::from).collect())
        })
        .await
    }

    /// `size` items of the library `section` from position `offset`, in
    /// the order `sort` (see [`Sort`]) or that of the server. With `of` not
    /// what the library holds itself, but another of [`Section::kinds`].
    pub async fn section_items(
        &self,
        section: String,
        of: Option<Kind>,
        offset: u32,
        size: u32,
        sort: Option<String>,
    ) -> Result<ItemPage, BridgeError> {
        self.ask(move |server| async move {
            let page = server
                .section_items_of(
                    ItemId::new(&section),
                    of.map(Into::into),
                    offset,
                    size,
                    sort.as_deref(),
                )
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

    /// Who is in a film, a series or an episode.
    pub async fn cast(&self, id: String) -> Result<Vec<CastMember>, BridgeError> {
        self.ask(move |server| async move {
            let cast = server.cast(ItemId::new(&id)).await?;
            Ok(cast.into_iter().map(|member| CastMember::of(&server, member)).collect())
        })
        .await
    }

    /// The films and series the person `id` of [`Self::cast`] is in.
    pub async fn person_credits(&self, id: String) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move { Ok(items(&server.person_credits(&id).await?)) })
            .await
    }

    /// At most `size` items that are like the item `id`.
    pub async fn related(&self, id: String, size: u32) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move {
            Ok(items(&server.related(ItemId::new(&id), size).await?))
        })
        .await
    }

    /// What the page of the artist `id` shows besides the artist's own
    /// albums: `size` tracks each of most played, last played, highest
    /// rated and last added, and the albums of others the artist is on.
    pub async fn artist_discover(&self, id: String, size: u32) -> Result<ArtistDiscover, BridgeError> {
        self.ask(move |server| async move {
            Ok(server.artist_discover(ItemId::new(&id), size).await?.into())
        })
        .await
    }

    /// What the user is in the middle of in the library `section`.
    pub async fn section_on_deck(&self, section: String) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move {
            Ok(items(&server.section_on_deck(ItemId::new(&section)).await?))
        })
        .await
    }

    /// What the user played last, played most and rated highest of the
    /// library `section` of kind `kind`: `size` of each.
    pub async fn section_discover(
        &self,
        section: String,
        kind: Kind,
        size: u32,
    ) -> Result<Discover, BridgeError> {
        self.ask(move |server| async move {
            Ok(server
                .section_discover(ItemId::new(&section), kind.into(), size)
                .await?
                .into())
        })
        .await
    }

    /// The order (`<key>:<asc|desc>`, see [`Sort`]) the user had the
    /// library with this `uuid` in last, when it was browsed by `of`.
    pub async fn section_sort(
        &self,
        uuid: String,
        of: Option<Kind>,
    ) -> Result<Option<String>, BridgeError> {
        self.on_core(move || async move {
            let Some(user) = Session::current().user_key() else {
                return Ok(None);
            };
            let name = store::sort_name(&uuid, of.map(Into::into));
            // What a library holds itself is in the order the server
            // keeps, which another device may have changed.
            if of.is_none() {
                if let Some(server) = Session::current().server() {
                    let kept = girens_core::runtime::run(async move { server.kept_section_sort(&uuid).await }).await;
                    if let Some((key, direction)) = kept.as_deref().and_then(|kept| kept.split_once(':')) {
                        store::set_section_sort(&user, &name, key, direction);
                    }
                }
            }
            Ok(store::section_sort(&user, &name).map(|(key, direction)| format!("{key}:{direction}")))
        })
        .await
    }

    /// What the user browsed the library with this `uuid` by last; nothing
    /// is what it holds itself.
    pub async fn section_view(&self, uuid: String) -> Result<Option<Kind>, BridgeError> {
        self.on_core(move || async move {
            let user = Session::current().user_key();
            Ok(user
                .and_then(|user| store::section_view(&user, &uuid))
                .map(Kind::from))
        })
        .await
    }

    /// Remembers what the user browses a library by.
    pub async fn set_section_view(
        &self,
        uuid: String,
        of: Option<Kind>,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            if let Some(user) = Session::current().user_key() {
                store::set_section_view(&user, &uuid, of.map(Into::into));
            }
            Ok(())
        })
        .await
    }

    /// Remembers the order the user has a library in, browsed by `of`.
    pub async fn set_section_sort(
        &self,
        uuid: String,
        of: Option<Kind>,
        sort: String,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let (Some(user), Some((key, direction))) =
                (Session::current().user_key(), sort.split_once(':'))
            else {
                return Ok(());
            };
            let name = store::sort_name(&uuid, of.map(Into::into));
            store::set_section_sort(&user, &name, key, direction);
            if of.is_none() {
                if let Some(server) = Session::current().server() {
                    girens_core::runtime::run(async move { server.keep_section_sort(&uuid, &sort).await }).await;
                }
            }
            Ok(())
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

    /// One page of what an item holds, for what may hold thousands: an
    /// album of photos.
    pub async fn children_page(&self, id: String, offset: u32, size: u32) -> Result<ItemPage, BridgeError> {
        self.ask(move |server| async move {
            Ok(server.children_page(ItemId::new(&id), offset, size).await?.into())
        })
        .await
    }

    pub async fn playlists(&self) -> Result<Vec<Item>, BridgeError> {
        self.ask(|server| async move { Ok(items(&server.playlists().await?)) })
            .await
    }

    /// Adds an item to the end of a playlist.
    pub async fn add_to_playlist(&self, playlist: String, item: String) -> Result<(), BridgeError> {
        self.ask(move |server| async move {
            let item = server.item(ItemId::new(&item)).await?;
            server.add_to_playlist(ItemId::new(&playlist), &item).await
        })
        .await
    }

    /// Makes a playlist called `name` with an item as the first in it;
    /// gives the id of the playlist.
    pub async fn create_playlist(&self, name: String, item: String) -> Result<String, BridgeError> {
        self.ask(move |server| async move {
            let item = server.item(ItemId::new(&item)).await?;
            Ok(server.create_playlist(&name, &item).await?.to_string())
        })
        .await
    }

    /// Makes a playlist that holds whatever fits its rules, where
    /// `can_smart_playlists` of the server says so; gives its id.
    pub async fn create_smart_playlist(&self, wanted: crate::types::SmartPlaylist) -> Result<String, BridgeError> {
        self.ask(move |server| async move {
            Ok(server.create_smart_playlist(&wanted.into()).await?.to_string())
        })
        .await
    }

    /// The rules of a playlist that fills itself, to change them; nothing
    /// for one the user fills or one whose rules cannot be changed here.
    pub async fn smart_playlist(&self, playlist: String) -> Result<Option<crate::types::SmartPlaylist>, BridgeError> {
        self.ask(move |server| async move {
            Ok(server
                .smart_playlist(ItemId::new(&playlist))
                .await?
                .map(Into::into))
        })
        .await
    }

    /// Gives a playlist that fills itself another name, other rules or
    /// another order; the library stays what it was.
    pub async fn update_smart_playlist(
        &self,
        playlist: String,
        wanted: crate::types::SmartPlaylist,
    ) -> Result<(), BridgeError> {
        self.ask(move |server| async move {
            server
                .update_smart_playlist(ItemId::new(&playlist), &wanted.into())
                .await
        })
        .await
    }

    /// What in a library fits rules, without a playlist being made.
    pub async fn filtered_items(&self, wanted: crate::types::SmartPlaylist) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move { Ok(items(&server.filtered_items(&wanted.into()).await?)) })
            .await
    }

    pub async fn delete_playlist(&self, playlist: String) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.delete_playlist(ItemId::new(&playlist)).await })
            .await
    }

    pub async fn rename_playlist(&self, playlist: String, name: String) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.rename_playlist(ItemId::new(&playlist), &name).await })
            .await
    }

    /// Puts an item of a playlist right after another, or first without
    /// one: both by their [`Item::playlist_entry`].
    pub async fn move_in_playlist(
        &self,
        playlist: String,
        entry: String,
        after: Option<String>,
    ) -> Result<(), BridgeError> {
        self.ask(move |server| async move {
            let after = after.as_deref().map(ItemId::new);
            server
                .move_in_playlist(ItemId::new(&playlist), ItemId::new(&entry), after)
                .await
        })
        .await
    }

    /// Takes an item out of a playlist: `entry` is its
    /// [`Item::playlist_entry`].
    pub async fn remove_from_playlist(
        &self,
        playlist: String,
        entry: String,
    ) -> Result<(), BridgeError> {
        self.ask(move |server| async move {
            server
                .remove_from_playlist(ItemId::new(&playlist), ItemId::new(&entry))
                .await
        })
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

    /// About `limit` items of any kind that match `query`, in the library
    /// `section` or on the whole server: the best first as far as the
    /// server tells.
    pub async fn search_all(
        &self,
        query: String,
        section: Option<String>,
        limit: u32,
    ) -> Result<Vec<Item>, BridgeError> {
        self.ask(move |server| async move {
            let section = section.as_deref().map(ItemId::new);
            Ok(items(&server.search_all(&query, section, limit).await?))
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

    /// Has the server fetch an item it does not have yet; see `pending`
    /// of an item.
    pub async fn fetch_pending(&self, id: String) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.fetch_pending(ItemId::new(&id)).await })
            .await
    }

    /// Rates an item from 0 to 10.
    pub async fn rate(&self, id: String, rating: f32) -> Result<(), BridgeError> {
        self.ask(move |server| async move { server.rate(ItemId::new(&id), rating).await })
            .await
    }
}
