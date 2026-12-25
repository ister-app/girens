//! Play queues: the server-side list of what plays next.

use girens_model::http::Method;
use crate::model::{Item, ItemKind, LibrarySection};
pub use girens_model::PlayQueue;
use girens_model::ItemId;
use crate::server::{Envelope, Items, LIBRARY_IDENTIFIER};
use crate::{PlexServer, Result};

/// `video` or `audio`, as play queues want it.
fn list_type(kind: ItemKind) -> &'static str {
    if kind.is_audio() {
        "audio"
    } else {
        "video"
    }
}

impl PlexServer {
    fn item_uri(&self, path: &str) -> String {
        format!(
            "server://{}/{}{}",
            self.machine_identifier(),
            LIBRARY_IDENTIFIER,
            path
        )
    }

    async fn play_queue(
        &self,
        method: Method,
        path: &str,
        params: &[(&str, &str)],
    ) -> Result<PlayQueue> {
        let envelope: Envelope<PlayQueue> = self.request(method, path, params).await?;
        Ok(envelope.container)
    }

    /// Queue for `item` (anything but a track or a whole section). With
    /// `continuous`, a show continues with the next episodes.
    pub async fn create_play_queue(
        &self,
        item: &Item,
        start_item: Option<&Item>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        let uri = self.item_uri(&item.key);
        let playlist_id = item.rating_key.to_string();
        let mut params = vec![
            ("includeChapters", "1"),
            ("includeRelated", "1"),
            ("repeat", "0"),
            ("shuffle", if shuffle { "1" } else { "0" }),
            ("continuous", "1"),
            ("uri", uri.as_str()),
        ];
        if item.kind == ItemKind::Playlist {
            params.push(("type", item.playlist_type.as_deref().unwrap_or("video")));
            params.push(("playlistID", &playlist_id));
        } else {
            params.push(("type", list_type(item.kind)));
        }
        if let Some(start_item) = start_item {
            params.push(("key", &start_item.key));
        }
        self.play_queue(Method::POST, "/playQueues", &params).await
    }

    /// Queue with everything in a library section, in the given sort order.
    pub async fn create_section_play_queue(
        &self,
        section: &LibrarySection,
        of: Option<ItemKind>,
        sort: Option<&str>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        let kind = of.and_then(ItemKind::search_type).map(|kind| format!("type={kind}"));
        let sort = sort.map(|sort| format!("sort={sort}"));
        let filter: Vec<String> = kind.into_iter().chain(sort).collect();
        let mut path = format!("/library/sections/{}/all", section.key);
        if !filter.is_empty() {
            path.push('?');
            path.push_str(&filter.join("&"));
        }
        let uri = self.item_uri(&path);
        let params = [
            ("type", list_type(section.kind)),
            ("uri", uri.as_str()),
            ("shuffle", if shuffle { "1" } else { "0" }),
            ("continuous", "0"),
            ("repeat", "0"),
            ("includeChapters", "1"),
            ("includeRelated", "1"),
        ];
        self.play_queue(Method::POST, "/playQueues", &params).await
    }

    /// Fetches the current state of a queue.
    pub async fn refresh_play_queue(&self, id: ItemId) -> Result<PlayQueue> {
        self.play_queue(Method::GET, &format!("/playQueues/{id}"), &[])
            .await
    }

    /// Adds `item` to a queue: right after what is playing with `next`, at
    /// the end otherwise.
    pub async fn add_to_play_queue(&self, id: ItemId, item: &Item, next: bool) -> Result<PlayQueue> {
        let uri = self.item_uri(&item.key);
        let mut params = vec![("uri", uri.as_str())];
        if next {
            params.push(("next", "1"));
        }
        self.command(Method::PUT, &format!("/playQueues/{id}"), &params)
            .await?;
        // The answer may hold only a part of the queue.
        self.refresh_play_queue(id).await
    }

    /// Takes the entry `entry` (the `playQueueItemID` of an item) out of a
    /// queue.
    pub async fn remove_from_play_queue(&self, id: ItemId, entry: ItemId) -> Result<PlayQueue> {
        self.command(Method::DELETE, &format!("/playQueues/{id}/items/{entry}"), &[])
            .await?;
        self.refresh_play_queue(id).await
    }

    /// Puts the entry `entry` of a queue right after the entry `after`, or
    /// in front of all without one.
    pub async fn move_in_play_queue(
        &self,
        id: ItemId,
        entry: ItemId,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        let after = after.map(|after| after.to_string());
        let params: Vec<(&str, &str)> = after.iter().map(|after| ("after", after.as_str())).collect();
        self.command(
            Method::PUT,
            &format!("/playQueues/{id}/items/{entry}/move"),
            &params,
        )
        .await?;
        self.refresh_play_queue(id).await
    }

    /// Makes a playlist called `name` with `item` as the first in it.
    pub async fn create_playlist(&self, name: &str, item: &Item) -> Result<ItemId> {
        let uri = self.item_uri(&item.key);
        let kind = if item.kind.is_audio() { "audio" } else { "video" };
        let made: Envelope<Items> = self
            .request(
                Method::POST,
                "/playlists",
                &[("type", kind), ("title", name), ("smart", "0"), ("uri", uri.as_str())],
            )
            .await?;
        made.container
            .metadata
            .first()
            .map(|playlist| playlist.rating_key)
            .ok_or(girens_model::Error::NotFound(item.rating_key))
    }

    pub async fn delete_playlist(&self, playlist: ItemId) -> Result<()> {
        self.command(Method::DELETE, &format!("/playlists/{playlist}"), &[])
            .await
    }

    /// Gives a playlist another name.
    pub async fn rename_playlist(&self, playlist: ItemId, name: &str) -> Result<()> {
        self.command(Method::PUT, &format!("/playlists/{playlist}"), &[("title", name)])
            .await
    }

    /// Puts the entry `entry` of a playlist right after the entry `after`,
    /// or first when there is none.
    pub async fn move_in_playlist(&self, playlist: ItemId, entry: ItemId, after: Option<ItemId>) -> Result<()> {
        let after = after.map(|after| after.to_string());
        let params: Vec<(&str, &str)> = after.iter().map(|after| ("after", after.as_str())).collect();
        self.command(
            Method::PUT,
            &format!("/playlists/{playlist}/items/{entry}/move"),
            &params,
        )
        .await
    }

    /// Takes the entry `entry` (the `playlistItemID` of an item) out of a
    /// playlist.
    pub async fn remove_from_playlist(&self, playlist: ItemId, entry: ItemId) -> Result<()> {
        self.command(
            Method::DELETE,
            &format!("/playlists/{playlist}/items/{entry}"),
            &[],
        )
        .await
    }

    /// Adds `item` to the end of a playlist.
    pub async fn add_to_playlist(&self, playlist: ItemId, item: &Item) -> Result<()> {
        let uri = self.item_uri(&item.key);
        self.command(
            Method::PUT,
            &format!("/playlists/{playlist}/items"),
            &[("uri", uri.as_str())],
        )
        .await
    }

    pub async fn shuffle_play_queue(&self, id: ItemId, shuffle: bool) -> Result<PlayQueue> {
        let action = if shuffle { "shuffle" } else { "unshuffle" };
        self.play_queue(Method::PUT, &format!("/playQueues/{id}/{action}"), &[])
            .await
    }
}
