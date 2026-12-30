//! A connection to one Jellyfin server, as one of its users.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use girens_model::plays::{Plays, Step};
use girens_model::http::{Method, StatusCode};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{json, Value};
use url::Url;

use girens_model::model::{
    CastMember, Item, ItemKind, LibrarySection, Part, Segment, SegmentKind, SortOption,
};
use girens_model::{ArtistDiscover, Discover, Error, ItemId, Page, PlayQueue, PlaybackState, Result};

use crate::client::{self, ClientInfo};
use crate::map::{self, Chosen, TICKS_PER_MS};
use crate::playback::{self, Opened};
use crate::queue::{self, Queues};
use crate::wire;

/// What is asked of every item in a list.
const FIELDS: &str = "Overview,SortName,ChildCount,RecursiveItemCount,Genres";
/// What can be played by itself.
const LEAVES: &str = "Movie,Episode,Audio,MusicVideo,Video";
/// What a search over everything looks for.
const SEARCHED: &str = "Movie,Series,Episode,MusicArtist,MusicAlbum,Audio,Playlist";
/// How much goes in a queue at most.
const QUEUE_SIZE: u32 = 1000;
/// How much of a row of the start page is asked for.
const ROW: u32 = 24;

/// Who is signed in.
#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub name: String,
}

struct Inner {
    http: girens_model::http::Client,
    client: ClientInfo,
    base: Url,
    token: String,
    id: String,
    name: Option<String>,
    user: User,
    /// The kinds of the libraries, once they were listed.
    sections: Mutex<HashMap<ItemId, ItemKind>>,
    /// The kinds of the items that were seen, to know how to list what is
    /// in one.
    kinds: Mutex<HashMap<ItemId, ItemKind>>,
    /// The streams the user chose; the server keeps no such choice.
    chosen: Mutex<Chosen>,
    queues: Mutex<Queues>,
    /// How what plays was opened, by item.
    opened: Mutex<HashMap<ItemId, Opened>>,
}

#[derive(Clone)]
pub struct JellyfinServer {
    inner: Arc<Inner>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `path` with `params` as its query.
fn with_query(path: &str, params: &[(&str, &str)]) -> String {
    if params.is_empty() {
        return path.to_owned();
    }
    let query = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();
    format!("{path}?{query}")
}

/// How the server names an order (`titleSort:desc`, as a library is
/// sorted): what to sort by, and which way.
fn order(sort: Option<&str>, default: &'static str) -> (&'static str, &'static str) {
    let (key, direction) = match sort.filter(|sort| !sort.is_empty()) {
        Some(sort) => sort.split_once(':').unwrap_or((sort, "")),
        None => (default, ""),
    };
    let (by, usual) = match key {
        "originallyAvailableAt" => ("PremiereDate,ProductionYear,SortName", "desc"),
        "addedAt" => ("DateCreated,SortName", "desc"),
        _ => ("SortName", "asc"),
    };
    let direction = if direction.is_empty() { usual } else { direction };
    (by, if direction == "desc" { "Descending" } else { "Ascending" })
}

impl JellyfinServer {
    /// Connects to the server at `url` as whoever `token` belongs to.
    pub async fn connect(
        http: girens_model::http::Client,
        client: ClientInfo,
        url: &str,
        token: &str,
    ) -> Result<Self> {
        let found = crate::auth::discover(&http, &client, url).await?;
        let base = client::base_url(&found.url)?;
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Me {
            id: String,
            #[serde(default)]
            name: String,
        }
        let request = client::request(&http, &client, Some(token), Method::GET, &base, "/Users/Me");
        let me: Me = client::send(request).await?;
        Ok(Self {
            inner: Arc::new(Inner {
                http,
                client,
                base,
                token: token.to_owned(),
                id: found.id,
                name: found.server_name,
                user: User {
                    id: me.id,
                    name: me.name,
                },
                sections: Mutex::default(),
                kinds: Mutex::default(),
                chosen: Mutex::default(),
                queues: Mutex::default(),
                opened: Mutex::default(),
            }),
        })
    }

    pub fn machine_identifier(&self) -> &str {
        &self.inner.id
    }

    pub fn friendly_name(&self) -> Option<&str> {
        self.inner.name.as_deref()
    }

    /// Where the server is, without a slash at the end.
    pub fn base_url(&self) -> &str {
        self.inner.base.as_str().trim_end_matches('/')
    }

    pub fn token(&self) -> &str {
        &self.inner.token
    }

    pub fn user(&self) -> &User {
        &self.inner.user
    }

    /// Ends the session on the server; the token is no good afterwards.
    pub async fn sign_out(&self) -> Result<()> {
        self.post::<IgnoredAny>("/Sessions/Logout", &[], None).await.map(drop)
    }

    // Requests

    fn request(&self, method: Method, path: &str) -> girens_model::http::RequestBuilder {
        let inner = &self.inner;
        client::request(
            &inner.http,
            &inner.client,
            Some(&inner.token),
            method,
            &inner.base,
            path,
        )
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, params: &[(&str, &str)]) -> Result<T> {
        client::send(self.request(Method::GET, &with_query(path, params))).await
    }

    async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<T> {
        let request = self.request(Method::POST, &with_query(path, params));
        client::send(match body {
            Some(body) => request.json(body),
            None => request.header(girens_model::http::header::CONTENT_LENGTH, "0"),
        })
        .await
    }

    async fn delete(&self, path: &str, params: &[(&str, &str)]) -> Result<()> {
        client::send::<IgnoredAny>(self.request(Method::DELETE, &with_query(path, params)))
            .await
            .map(drop)
    }

    /// A list of items, with what is asked of every one of them.
    async fn list(&self, path: &str, params: &[(&str, &str)]) -> Result<Page<Item>> {
        let all = [
            params,
            &[
                ("userId", self.inner.user.id.as_str()),
                ("fields", FIELDS),
                ("enableImageTypes", "Primary,Backdrop"),
                ("imageTypeLimit", "1"),
            ],
        ]
        .concat();
        let answer: wire::Items = self.get(path, &all).await?;
        Ok(Page {
            items: self.mapped(&answer.items),
            offset: answer.start_index,
            total: answer.total_record_count,
        })
    }

    async fn items(&self, path: &str, params: &[(&str, &str)]) -> Result<Vec<Item>> {
        Ok(self.list(path, params).await?.items)
    }

    fn mapped(&self, items: &[wire::BaseItem]) -> Vec<Item> {
        let chosen = locked(&self.inner.chosen);
        let mapped: Vec<Item> = items
            .iter()
            .map(|item| map::item(item, &chosen))
            .filter(|item| item.kind != ItemKind::Other)
            .collect();
        let mut kinds = locked(&self.inner.kinds);
        for item in &mapped {
            kinds.insert(item.rating_key, item.kind);
        }
        mapped
    }

    /// The kind of the item `id`.
    async fn kind_of(&self, id: ItemId) -> Result<ItemKind> {
        let known = locked(&self.inner.kinds).get(&id).copied();
        match known {
            Some(kind) => Ok(kind),
            None => Ok(self.item(id).await?.kind),
        }
    }

    /// The kind of the library `section`.
    async fn section_kind(&self, section: ItemId) -> Result<ItemKind> {
        let known = |server: &Self| locked(&server.inner.sections).get(&section).copied();
        if let Some(kind) = known(self) {
            return Ok(kind);
        }
        self.sections().await?;
        known(self).ok_or(Error::NotFound(section))
    }

    // Libraries

    pub async fn sections(&self) -> Result<Vec<LibrarySection>> {
        let user = self.inner.user.id.as_str();
        let answer: wire::Items = self.get("/UserViews", &[("userId", user)]).await?;
        let sections: Vec<LibrarySection> = answer.items.iter().filter_map(map::section).collect();
        let mut kinds = locked(&self.inner.sections);
        for section in &sections {
            kinds.insert(section.key, section.kind);
        }
        Ok(sections)
    }

    /// What was added last, anywhere or in the library `section`.
    async fn latest(&self, section: Option<ItemId>, size: u32) -> Result<Vec<Item>> {
        let size = size.to_string();
        let mut params = vec![
            ("userId", self.inner.user.id.as_str()),
            ("limit", size.as_str()),
            ("fields", FIELDS),
            ("enableImageTypes", "Primary,Backdrop"),
            ("imageTypeLimit", "1"),
        ];
        if let Some(section) = section {
            params.push(("parentId", section.as_str()));
        }
        let answer: Vec<wire::BaseItem> = self.get("/Items/Latest", &params).await?;
        Ok(self.mapped(&answer))
    }

    pub async fn recently_added(&self) -> Result<Vec<Item>> {
        self.latest(None, 50).await
    }

    pub async fn section_newest(&self, section: ItemId, size: u32) -> Result<Vec<Item>> {
        self.latest(Some(section), size).await
    }

    /// What was begun, then the next episodes of the series that are
    /// being watched.
    async fn deck(&self, section: Option<ItemId>) -> Result<Vec<Item>> {
        let size = ROW.to_string();
        let mut params = vec![("limit", size.as_str())];
        if let Some(section) = section {
            params.push(("parentId", section.as_str()));
        }
        let resume = [params.as_slice(), &[("mediaTypes", "Video")]].concat();
        let next = [params.as_slice(), &[("enableResumable", "false")]].concat();
        let mut deck = self.items("/UserItems/Resume", &resume).await?;
        // A music library has no series.
        let following = self.items("/Shows/NextUp", &next).await.unwrap_or_default();
        for item in following {
            if !deck.iter().any(|other| other.rating_key == item.rating_key) {
                deck.push(item);
            }
        }
        Ok(deck)
    }

    pub async fn on_deck(&self) -> Result<Vec<Item>> {
        self.deck(None).await
    }

    pub async fn section_on_deck(&self, section: ItemId) -> Result<Vec<Item>> {
        self.deck(Some(section)).await
    }

    pub async fn section_items(
        &self,
        section: ItemId,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        self.section_items_of(section, None, offset, size, sort).await
    }

    /// What the server calls what a library of `kind` lists when browsed
    /// by `of`; `None` for the artists, which are asked for elsewhere.
    fn listed(kind: ItemKind, of: Option<ItemKind>) -> Option<&'static str> {
        match (kind, of) {
            (ItemKind::Show, Some(ItemKind::Episode)) => Some("Episode"),
            (ItemKind::Show, _) => Some("Series"),
            (ItemKind::Artist, Some(ItemKind::Album)) => Some("MusicAlbum"),
            (ItemKind::Artist, Some(ItemKind::Track)) => Some("Audio"),
            (ItemKind::Artist, _) => None,
            _ => Some("Movie"),
        }
    }

    pub async fn section_items_of(
        &self,
        section: ItemId,
        of: Option<ItemKind>,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        let kind = self.section_kind(section).await?;
        let default = if of == Some(ItemKind::Episode) { "addedAt" } else { "titleSort" };
        let (by, direction) = order(sort, default);
        let (offset, size) = (offset.to_string(), size.to_string());
        let mut params = vec![
            ("parentId", section.as_str()),
            ("startIndex", offset.as_str()),
            ("limit", size.as_str()),
            ("sortBy", by),
            ("sortOrder", direction),
        ];
        match Self::listed(kind, of) {
            Some(types) => {
                params.extend([("includeItemTypes", types), ("recursive", "true")]);
                self.list("/Items", &params).await
            }
            None => self.list("/Artists/AlbumArtists", &params).await,
        }
    }

    pub async fn section_albums(&self, section: ItemId) -> Result<Vec<Item>> {
        self.items(
            "/Items",
            &[
                ("parentId", section.as_str()),
                ("includeItemTypes", "MusicAlbum"),
                ("recursive", "true"),
                ("sortBy", "SortName"),
            ],
        )
        .await
    }

    pub async fn section_sorts(
        &self,
        _section: ItemId,
        of: Option<ItemKind>,
    ) -> Result<Vec<SortOption>> {
        let option = |key: &str, title: &str, direction: &str| SortOption {
            key: key.to_owned(),
            title: title.to_owned(),
            default_direction: Some(direction.to_owned()),
        };
        let mut options = vec![
            option("titleSort", "Title", "asc"),
            option("originallyAvailableAt", "Release year", "desc"),
            option("addedAt", "Date added", "desc"),
        ];
        // The order they come in when none is asked for goes first.
        if of == Some(ItemKind::Episode) {
            options.rotate_right(1);
        }
        Ok(options)
    }

    /// What the user played last, played most and marked as a favourite
    /// of a library.
    pub async fn section_discover(&self, section: ItemId, size: u32) -> Result<Discover> {
        let kind = self.section_kind(section).await?;
        // Of a series it is the episodes that are played.
        let (played, kept) = match kind {
            ItemKind::Show => ("Episode", "Series"),
            ItemKind::Artist => ("Audio", "MusicAlbum"),
            _ => ("Movie", "Movie"),
        };
        let size = size.to_string();
        let row = |types: &'static str, by: &'static str, filter: &'static str| {
            let size = size.clone();
            async move {
                self.items(
                    "/Items",
                    &[
                        ("parentId", section.as_str()),
                        ("includeItemTypes", types),
                        ("recursive", "true"),
                        ("filters", filter),
                        ("sortBy", by),
                        ("sortOrder", "Descending"),
                        ("limit", size.as_str()),
                    ],
                )
                .await
            }
        };
        let recently_played = row(played, "DatePlayed", "IsPlayed").await?;
        let most_played = row(played, "PlayCount,DatePlayed", "IsPlayed").await?;
        let highest_rated = row(kept, "DatePlayed,SortName", "IsFavorite").await?;
        Ok(Discover {
            recently_played,
            most_played,
            highest_rated,
        })
    }

    /// The tracks of the artist `id` the user played most, played last
    /// and marked as a favourite, and the ones that came last, `size` of
    /// each, with the albums of others the artist is on. Nothing for
    /// anything that is no artist.
    pub async fn artist_discover(&self, id: ItemId, size: u32) -> Result<ArtistDiscover> {
        if self.kind_of(id).await? != ItemKind::Artist {
            return Ok(ArtistDiscover::default());
        }
        let size = size.to_string();
        let row = |by: &'static str, filter: Option<&'static str>| {
            let size = size.clone();
            async move {
                let mut params = vec![
                    ("artistIds", id.as_str()),
                    ("includeItemTypes", "Audio"),
                    ("recursive", "true"),
                    ("sortBy", by),
                    ("sortOrder", "Descending"),
                    ("limit", size.as_str()),
                ];
                if let Some(filter) = filter {
                    params.push(("filters", filter));
                }
                self.items("/Items", &params).await
            }
        };
        let most_played = row("PlayCount,DatePlayed", Some("IsPlayed")).await?;
        let recently_played = row("DatePlayed", Some("IsPlayed")).await?;
        let highest_rated = row("DatePlayed,SortName", Some("IsFavorite")).await?;
        let recently_added = row("DateCreated", None).await?;
        let appears_on = self
            .items(
                "/Items",
                &[
                    ("contributingArtistIds", id.as_str()),
                    ("includeItemTypes", "MusicAlbum"),
                    ("recursive", "true"),
                    ("sortBy", "DateCreated"),
                    ("sortOrder", "Descending"),
                ],
            )
            .await?;
        Ok(ArtistDiscover {
            most_played,
            recently_played,
            highest_rated,
            recently_added,
            appears_on,
            // An artist is not a person of a cast here.
            credits: Vec::new(),
            books: Vec::new(),
        })
    }

    // Items

    pub async fn item(&self, id: ItemId) -> Result<Item> {
        let user = self.inner.user.id.as_str();
        let path = format!("/Items/{id}");
        let answer: wire::BaseItem = self.get(&path, &[("userId", user)]).await.map_err(|err| {
            match err {
                Error::Status { status, .. } if status == StatusCode::NOT_FOUND => {
                    Error::NotFound(id)
                }
                err => err,
            }
        })?;
        let mut item = map::item(&answer, &locked(&self.inner.chosen));
        locked(&self.inner.kinds).insert(item.rating_key, item.kind);
        if matches!(item.kind, ItemKind::Movie | ItemKind::Episode) {
            item.segments = self.segments(id).await;
        }
        Ok(item)
    }

    /// The parts of `id` one may want to skip, when the server knows any.
    async fn segments(&self, id: ItemId) -> Vec<Segment> {
        let path = format!("/MediaSegments/{id}");
        let wanted = [("includeSegmentTypes", "Intro"), ("includeSegmentTypes", "Outro")];
        let Ok(answer) = self.get::<wire::Segments>(&path, &wanted).await else {
            return Vec::new();
        };
        answer
            .items
            .iter()
            .filter_map(|segment| {
                let kind = match segment.kind.as_str() {
                    "Intro" => SegmentKind::Intro,
                    "Outro" => SegmentKind::Outro,
                    _ => return None,
                };
                Some(Segment {
                    kind,
                    start: segment.start_ticks / TICKS_PER_MS,
                    end: segment.end_ticks / TICKS_PER_MS,
                })
            })
            .filter(|segment| segment.end > segment.start)
            .collect()
    }

    /// What is in `id`, all of it or a part of the list.
    async fn within(&self, id: ItemId, range: Option<(u32, u32)>) -> Result<Page<Item>> {
        let kind = self.kind_of(id).await?;
        let range = range.map(|(offset, size)| (offset.to_string(), size.to_string()));
        let mut params: Vec<(&str, &str)> = Vec::new();
        if let Some((offset, size)) = &range {
            params.extend([("startIndex", offset.as_str()), ("limit", size.as_str())]);
        }
        match kind {
            ItemKind::Playlist => {
                let path = format!("/Playlists/{id}/Items");
                self.list(&path, &params).await
            }
            ItemKind::Show => {
                let path = format!("/Shows/{id}/Seasons");
                self.list(&path, &params).await
            }
            ItemKind::Artist => {
                params.extend([
                    ("albumArtistIds", id.as_str()),
                    ("includeItemTypes", "MusicAlbum"),
                    ("recursive", "true"),
                    ("sortBy", "PremiereDate,ProductionYear,SortName"),
                ]);
                self.list("/Items", &params).await
            }
            _ => {
                params.extend([
                    ("parentId", id.as_str()),
                    ("sortBy", "ParentIndexNumber,IndexNumber,SortName"),
                ]);
                self.list("/Items", &params).await
            }
        }
    }

    pub async fn children(&self, id: ItemId) -> Result<Vec<Item>> {
        Ok(self.within(id, None).await?.items)
    }

    pub async fn children_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        self.within(id, Some((offset, size))).await
    }

    /// Everything in `id` that plays by itself.
    pub async fn all_leaves(&self, id: ItemId) -> Result<Vec<Item>> {
        match self.kind_of(id).await? {
            ItemKind::Show => self.items(&format!("/Shows/{id}/Episodes"), &[]).await,
            // Album by album: a file without tags is in an album of the
            // artist without naming the artist itself.
            ItemKind::Artist => {
                let mut tracks = Vec::new();
                for album in self.children(id).await? {
                    tracks.extend(self.children(album.rating_key).await?);
                }
                Ok(tracks)
            }
            ItemKind::Season | ItemKind::Album | ItemKind::Playlist => self.children(id).await,
            _ => {
                self.items(
                    "/Items",
                    &[
                        ("parentId", id.as_str()),
                        ("includeItemTypes", LEAVES),
                        ("recursive", "true"),
                        ("sortBy", "SortName"),
                    ],
                )
                .await
            }
        }
    }

    // Playlists

    pub async fn playlists(&self) -> Result<Vec<Item>> {
        self.items(
            "/Items",
            &[
                ("includeItemTypes", "Playlist"),
                ("recursive", "true"),
                ("sortBy", "SortName"),
            ],
        )
        .await
    }

    pub async fn playlist_items(&self, id: ItemId) -> Result<Vec<Item>> {
        self.items(&format!("/Playlists/{id}/Items"), &[]).await
    }

    pub async fn playlist_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        let (offset, size) = (offset.to_string(), size.to_string());
        let range = [("startIndex", offset.as_str()), ("limit", size.as_str())];
        self.list(&format!("/Playlists/{id}/Items"), &range).await
    }

    /// The ids of what plays by itself in `item`, to put in a playlist.
    async fn leaf_ids(&self, item: &Item) -> Result<String> {
        if item.kind.is_playable() {
            return Ok(item.rating_key.to_string());
        }
        let leaves = self.all_leaves(item.rating_key).await?;
        let ids: Vec<&str> = leaves.iter().map(|leaf| leaf.rating_key.as_str()).collect();
        Ok(ids.join(","))
    }

    pub async fn create_playlist(&self, name: &str, item: &Item) -> Result<ItemId> {
        let ids = self.leaf_ids(item).await?;
        let body = json!({
            "Name": name,
            "Ids": ids.split(',').filter(|id| !id.is_empty()).collect::<Vec<_>>(),
            "UserId": self.inner.user.id,
            "MediaType": if item.kind.is_audio() { "Audio" } else { "Video" },
        });
        let created: wire::Created = self.post("/Playlists", &[], Some(&body)).await?;
        let id = ItemId::new(&created.id);
        locked(&self.inner.kinds).insert(id, ItemKind::Playlist);
        Ok(id)
    }

    pub async fn delete_playlist(&self, playlist: ItemId) -> Result<()> {
        self.delete(&format!("/Items/{playlist}"), &[]).await
    }

    pub async fn rename_playlist(&self, playlist: ItemId, name: &str) -> Result<()> {
        let body = json!({ "Name": name });
        self.post::<IgnoredAny>(&format!("/Playlists/{playlist}"), &[], Some(&body))
            .await
            .map(drop)
    }

    /// Puts an entry of a playlist right after another, or first.
    pub async fn move_in_playlist(&self, playlist: ItemId, entry: ItemId, after: Option<ItemId>) -> Result<()> {
        let entries = self.playlist_items(playlist).await?;
        let place = |wanted: ItemId| {
            entries
                .iter()
                .position(|item| item.playlist_item_id == Some(wanted))
        };
        let from = place(entry).ok_or(Error::NotFound(entry))?;
        let to = match after.and_then(place) {
            // The place is counted without the entry that moves.
            Some(after) if after < from => after + 1,
            Some(after) => after,
            None => 0,
        };
        self.post::<IgnoredAny>(&format!("/Playlists/{playlist}/Items/{entry}/Move/{to}"), &[], None)
            .await
            .map(drop)
    }

    pub async fn remove_from_playlist(&self, playlist: ItemId, entry: ItemId) -> Result<()> {
        let path = format!("/Playlists/{playlist}/Items");
        self.delete(&path, &[("entryIds", entry.as_str())]).await
    }

    pub async fn add_to_playlist(&self, playlist: ItemId, item: &Item) -> Result<()> {
        let ids = self.leaf_ids(item).await?;
        let params = [("ids", ids.as_str()), ("userId", self.inner.user.id.as_str())];
        self.post::<IgnoredAny>(&format!("/Playlists/{playlist}/Items"), &params, None)
            .await
            .map(drop)
    }

    // Searching and what goes with an item

    pub async fn search(&self, query: &str, kind: ItemKind, limit: u32) -> Result<Vec<Item>> {
        let Some(types) = map::type_name(kind) else {
            return Ok(Vec::new());
        };
        self.found(query, types, None, limit).await
    }

    pub async fn search_all(
        &self,
        query: &str,
        section: Option<ItemId>,
        limit: u32,
    ) -> Result<Vec<Item>> {
        self.found(query, SEARCHED, section, limit).await
    }

    async fn found(
        &self,
        query: &str,
        types: &str,
        section: Option<ItemId>,
        limit: u32,
    ) -> Result<Vec<Item>> {
        let limit = limit.to_string();
        let mut params = vec![
            ("searchTerm", query),
            ("includeItemTypes", types),
            ("recursive", "true"),
            ("limit", limit.as_str()),
        ];
        if let Some(section) = section {
            params.push(("parentId", section.as_str()));
        }
        self.items("/Items", &params).await
    }

    pub async fn cast(&self, id: ItemId) -> Result<Vec<CastMember>> {
        let user = self.inner.user.id.as_str();
        let answer: wire::BaseItem = self.get(&format!("/Items/{id}"), &[("userId", user)]).await?;
        Ok(map::cast(&answer))
    }

    pub async fn person_credits(&self, id: &str) -> Result<Vec<Item>> {
        self.items(
            "/Items",
            &[
                ("personIds", id),
                ("includeItemTypes", "Movie,Series"),
                ("recursive", "true"),
                ("sortBy", "PremiereDate,ProductionYear,SortName"),
                ("sortOrder", "Descending"),
            ],
        )
        .await
    }

    pub async fn related(&self, id: ItemId, size: u32) -> Result<Vec<Item>> {
        let size = size.to_string();
        self.items(&format!("/Items/{id}/Similar"), &[("limit", size.as_str())]).await
    }

    // What the user did with an item

    pub async fn mark_watched(&self, id: ItemId) -> Result<()> {
        let user = self.inner.user.id.as_str();
        self.post::<IgnoredAny>(&format!("/UserPlayedItems/{id}"), &[("userId", user)], None)
            .await
            .map(drop)
    }

    pub async fn mark_unwatched(&self, id: ItemId) -> Result<()> {
        let user = self.inner.user.id.as_str();
        self.delete(&format!("/UserPlayedItems/{id}"), &[("userId", user)]).await
    }

    /// The server only has favourites: any rating makes the item one, none
    /// takes that away.
    pub async fn rate(&self, id: ItemId, rating: f32) -> Result<()> {
        let user = [("userId", self.inner.user.id.as_str())];
        let path = format!("/UserFavoriteItems/{id}");
        if rating > 0.0 {
            self.post::<IgnoredAny>(&path, &user, None).await.map(drop)
        } else {
            self.delete(&path, &user).await
        }
    }

    pub async fn select_audio_stream(&self, part: &Part, stream: ItemId) -> Result<()> {
        let index = map::stream_index(stream).ok_or(Error::NotFound(stream))?;
        locked(&self.inner.chosen).entry(part.id).or_default().0 = Some(index);
        Ok(())
    }

    /// `None` turns subtitles off.
    pub async fn select_subtitle_stream(&self, part: &Part, stream: Option<ItemId>) -> Result<()> {
        let index = match stream {
            Some(stream) => Some(map::stream_index(stream).ok_or(Error::NotFound(stream))?),
            None => None,
        };
        locked(&self.inner.chosen).entry(part.id).or_default().1 = Some(index);
        Ok(())
    }

    // Addresses

    /// `path` on the server, with the token for what cannot send a header.
    fn address(&self, path: &str) -> String {
        let separator = if path.contains('?') { '&' } else { '?' };
        format!("{}{path}{separator}api_key={}", self.base_url(), self.inner.token)
    }

    /// Where to get the image `thumb` of an item, made to fill `width` by
    /// `height`.
    pub fn image_url(&self, thumb: &str, width: u32, height: u32) -> String {
        let separator = if thumb.contains('?') { '&' } else { '?' };
        format!(
            "{}{thumb}{separator}fillWidth={width}&fillHeight={height}&quality=90",
            self.base_url()
        )
    }

    /// Where to get a file that belongs to an item: the `key` of a part,
    /// or of subtitles kept beside the video.
    pub fn download_url(&self, key: &str) -> String {
        self.address(key)
    }

    // Playing

    /// Makes `item` ready to play: the file as it is when `direct`, or
    /// else converted, at most as large as `resolution` (`1280x720`). Gives
    /// what the player opens, and for a converted stream what the server
    /// knows it by.
    ///
    /// `plays` is what the player says it plays. It gets the file as it is
    /// only when it plays that; else a stream that keeps of the file what
    /// it plays, and has only the rest converted. `at_least` is what has to
    /// be done in any case, as the player failed at less.
    ///
    /// Gives as well what the item is converted by.
    pub async fn open_stream(
        &self,
        item: &Item,
        direct: bool,
        resolution: Option<&str>,
        keep_surround: bool,
        plays: &Plays,
        at_least: Step,
    ) -> Result<(String, Option<String>, Step)> {
        let part = item.parts().next().ok_or(Error::NotFound(item.rating_key))?;
        let source = part.id.to_string();
        let mut step = if direct { plays.verdict(part).step().and(at_least) } else { Step::All };
        if step == Step::File && plays.fed && plays.tells_video() && !playback::handed_whole(part.container.as_deref()) {
            step = Step::Repack;
        }
        let whole = step == Step::File;
        // Asked for as it is, the picture stays as large as it is.
        let told = (direct && plays.tells_video()).then_some((plays, at_least));
        let resolution = if told.is_some() { None } else { resolution };
        if (direct && whole) || item.kind.is_audio() {
            locked(&self.inner.opened).insert(
                item.rating_key,
                Opened {
                    source,
                    session: None,
                    started: false,
                },
            );
            return Ok((self.address(&part.key), None, Step::File));
        }
        let size = playback::size(resolution);
        let body = playback::request(item, &source, size.as_ref(), keep_surround, told);
        let path = format!("/Items/{}/PlaybackInfo", item.rating_key);
        let user = [("userId", self.inner.user.id.as_str())];
        let answer: wire::PlaybackInfo = self.post(&path, &user, Some(&body)).await?;
        if let Some(code) = answer.error_code {
            return Err(Error::Server(format!("the server cannot play this: {code}")));
        }
        let stream = answer
            .media_sources
            .iter()
            .find_map(|source| source.transcoding_url.clone())
            .ok_or_else(|| Error::Server("the server gave no stream to play".into()))?;
        // The address carries the token already; the size is asked there.
        let mut url = format!("{}{stream}", self.base_url());
        if let Some(size) = &size {
            url.push_str(&format!("&MaxWidth={}&MaxHeight={}", size.width, size.height));
        }
        locked(&self.inner.opened).insert(
            item.rating_key,
            Opened {
                source,
                session: answer.play_session_id.clone(),
                started: false,
            },
        );
        Ok((url, answer.play_session_id, step))
    }

    /// Whether the server says that the file `part` of an item it knows is
    /// gone.
    pub async fn file_is_gone(&self, part: &Part) -> Result<bool> {
        let answer = self.request(Method::HEAD, &part.key).send().await?;
        Ok(answer.status() == StatusCode::NOT_FOUND)
    }

    /// Where to download the file of `item` from, as it is.
    pub fn download_source(&self, item: &Item) -> Result<String> {
        let part = item.parts().next().ok_or(Error::NotFound(item.rating_key))?;
        Ok(self.address(&part.key))
    }

    /// Where to download `item` from as one file the server converts, at
    /// most as large as `resolution` (`1280x720`): H.264 and AAC in MP4.
    /// `session` is what to end the conversion by afterwards. `None` for
    /// a resolution that says nothing.
    pub fn converted_source(&self, item: &Item, resolution: &str, session: &str) -> Result<Option<String>> {
        let part = item.parts().next().ok_or(Error::NotFound(item.rating_key))?;
        let Some(size) = playback::size(Some(resolution)) else {
            return Ok(None);
        };
        let mut url = url::Url::parse(&format!("{}/Videos/{}/stream.mp4", self.base_url(), item.rating_key))
            .map_err(|err| Error::Server(err.to_string()))?;
        url.query_pairs_mut()
            .append_pair("static", "false")
            .append_pair("mediaSourceId", &part.id.to_string())
            .append_pair("deviceId", &self.inner.client.identifier)
            .append_pair("playSessionId", session)
            .append_pair("videoCodec", "h264")
            .append_pair("audioCodec", "aac")
            .append_pair("maxAudioChannels", "2")
            .append_pair("audioBitRate", "192000")
            .append_pair("maxWidth", &size.width.to_string())
            .append_pair("maxHeight", &size.height.to_string())
            .append_pair("videoBitRate", &size.bitrate.to_string())
            .append_pair("api_key", &self.inner.token);
        Ok(Some(url.to_string()))
    }

    /// Tells the server that a converted stream is still wanted.
    pub async fn keep_stream(&self, session: &str) -> Result<()> {
        self.post::<IgnoredAny>("/Sessions/Playing/Ping", &[("playSessionId", session)], None)
            .await
            .map(drop)
    }

    /// Lets the server stop converting.
    pub async fn end_stream(&self, session: &str) -> Result<()> {
        let params = [
            ("deviceId", self.inner.client.identifier.as_str()),
            ("playSessionId", session),
        ];
        self.delete("/Videos/ActiveEncodings", &params).await
    }

    /// Reports where playback of `item` is, in milliseconds.
    pub async fn update_timeline(
        &self,
        item: &Item,
        position: u64,
        state: PlaybackState,
        session: Option<&str>,
        volume: Option<i32>,
    ) -> Result<()> {
        let key = item.rating_key;
        if let Some(entry) = item.play_queue_item_id {
            locked(&self.inner.queues).playing(entry);
        }
        let mut opened = locked(&self.inner.opened).get(&key).cloned();
        // What plays from a copy was not opened here.
        if let (Some(opened), Some(session)) = (opened.as_mut(), session) {
            opened.session = Some(session.to_owned());
        }
        let (path, body) = playback::report(item, position, state, opened.as_ref(), volume);
        self.post::<IgnoredAny>(path, &[], Some(&body)).await?;
        let mut all = locked(&self.inner.opened);
        match state {
            PlaybackState::Stopped => {
                all.remove(&key);
            }
            _ => {
                if let Some(opened) = all.get_mut(&key) {
                    opened.started = true;
                }
            }
        }
        Ok(())
    }

    // Play queues

    /// What plays for `item`, and where it starts: a film by itself, an
    /// episode within its series, a track within its album.
    async fn queue_items(&self, item: &Item, start: Option<&Item>) -> Result<(Vec<Item>, Option<ItemId>)> {
        let start = start.map(|start| start.rating_key);
        Ok(match item.kind {
            ItemKind::Episode => match item.grandparent_rating_key {
                Some(series) => (self.all_leaves(series).await?, Some(item.rating_key)),
                None => (vec![item.clone()], None),
            },
            ItemKind::Track => match item.parent_rating_key {
                Some(album) => (self.children(album).await?, Some(item.rating_key)),
                None => (vec![item.clone()], None),
            },
            ItemKind::Season => {
                let episodes = self.children(item.rating_key).await?;
                let first = start.or(episodes.first().map(|episode| episode.rating_key));
                match item.parent_rating_key {
                    Some(series) => (self.all_leaves(series).await?, first),
                    None => (episodes, first),
                }
            }
            ItemKind::Show => {
                let episodes = self.all_leaves(item.rating_key).await?;
                // Without a chosen episode a series goes on where the user
                // was.
                let next = start.or_else(|| {
                    episodes
                        .iter()
                        .find(|episode| !episode.is_watched())
                        .map(|episode| episode.rating_key)
                });
                (episodes, next)
            }
            ItemKind::Artist | ItemKind::Album | ItemKind::Playlist => {
                (self.all_leaves(item.rating_key).await?, start)
            }
            _ => (vec![item.clone()], None),
        })
    }

    pub async fn create_play_queue(
        &self,
        item: &Item,
        start_item: Option<&Item>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        let (items, start) = self.queue_items(item, start_item).await?;
        if items.is_empty() {
            return Err(Error::NotFound(item.rating_key));
        }
        Ok(locked(&self.inner.queues).create(items, start, shuffle))
    }

    /// Queue with what plays of a library, browsed by `of`.
    pub async fn create_section_play_queue(
        &self,
        section: &LibrarySection,
        _of: Option<ItemKind>,
        sort: Option<&str>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        let types = match section.kind {
            ItemKind::Show => "Episode",
            ItemKind::Artist => "Audio",
            _ => "Movie",
        };
        let (by, direction) = order(sort, "titleSort");
        let size = QUEUE_SIZE.to_string();
        let items = self
            .items(
                "/Items",
                &[
                    ("parentId", section.key.as_str()),
                    ("includeItemTypes", types),
                    ("recursive", "true"),
                    ("sortBy", if shuffle { "Random" } else { by }),
                    ("sortOrder", direction),
                    ("limit", size.as_str()),
                ],
            )
            .await?;
        if items.is_empty() {
            return Err(Error::NotFound(section.key));
        }
        // The server mixed them already.
        let mut queue = locked(&self.inner.queues).create(items, None, false);
        queue.shuffled = shuffle;
        Ok(queue)
    }

    pub async fn refresh_play_queue(&self, id: ItemId) -> Result<PlayQueue> {
        locked(&self.inner.queues).get(id)
    }

    pub async fn shuffle_play_queue(&self, id: ItemId, shuffle: bool) -> Result<PlayQueue> {
        locked(&self.inner.queues).shuffle(id, shuffle)
    }

    /// Adds `item`, or what plays in it, to a queue: after the entry
    /// `after`, or at the end.
    pub async fn add_to_play_queue(
        &self,
        id: ItemId,
        item: &Item,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        let items = if item.kind.is_playable() {
            vec![item.clone()]
        } else {
            self.all_leaves(item.rating_key).await?
        };
        locked(&self.inner.queues).add(id, items, after)
    }

    pub async fn remove_from_play_queue(&self, id: ItemId, entry: ItemId) -> Result<PlayQueue> {
        locked(&self.inner.queues).remove(id, entry)
    }

    pub async fn move_in_play_queue(
        &self,
        id: ItemId,
        entry: ItemId,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        locked(&self.inner.queues).move_entry(id, entry, after)
    }

    /// The queue the entry `entry` is of.
    pub fn queue_of(entry: ItemId) -> Option<ItemId> {
        queue::queue_of(entry)
    }
}
