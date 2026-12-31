//! What the bridge hands over: copies of what the core knows, in types
//! every language has.

use girens_model::model::{self, ItemKind};

/// What an item is.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Kind {
    Movie,
    Show,
    Season,
    Episode,
    Artist,
    Album,
    Track,
    Playlist,
    Clip,
    Photo,
    Other,
}

impl From<ItemKind> for Kind {
    fn from(kind: ItemKind) -> Self {
        match kind {
            ItemKind::Movie => Kind::Movie,
            ItemKind::Show => Kind::Show,
            ItemKind::Season => Kind::Season,
            ItemKind::Episode => Kind::Episode,
            ItemKind::Artist => Kind::Artist,
            ItemKind::Album => Kind::Album,
            ItemKind::Track => Kind::Track,
            ItemKind::Playlist => Kind::Playlist,
            ItemKind::Clip => Kind::Clip,
            ItemKind::Photo => Kind::Photo,
            ItemKind::Other => Kind::Other,
        }
    }
}

impl From<Kind> for ItemKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Movie => ItemKind::Movie,
            Kind::Show => ItemKind::Show,
            Kind::Season => ItemKind::Season,
            Kind::Episode => ItemKind::Episode,
            Kind::Artist => ItemKind::Artist,
            Kind::Album => ItemKind::Album,
            Kind::Track => ItemKind::Track,
            Kind::Playlist => ItemKind::Playlist,
            Kind::Clip => ItemKind::Clip,
            Kind::Photo => ItemKind::Photo,
            Kind::Other => ItemKind::Other,
        }
    }
}

/// An artist who is on a track of someone else.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Guest {
    /// The item of the artist, to open the page of.
    pub id: String,
    pub title: String,
}

/// A movie, show, season, episode, artist, album, track, playlist or clip.
/// `kind` tells which fields are meaningful.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Item {
    /// What the server calls the item; every call that is about an item
    /// takes this.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub summary: Option<String>,
    pub year: Option<u32>,
    /// The number of the episode, track or season.
    pub index: Option<u32>,
    /// The number of the season of an episode, or the disc of a track.
    pub parent_index: Option<u32>,
    pub duration_ms: Option<u64>,
    /// Where to resume.
    pub view_offset_ms: u64,
    /// Whether what is in it is listed with the newest first, where the
    /// user chooses that on the server: the episodes of a podcast.
    pub newest_first: Option<bool>,
    /// For whom it is fit, as the country of the server says it: `PG-13`.
    pub content_rating: Option<String>,
    /// What people at large think of it, from 0 to 10.
    pub audience_rating: Option<f32>,
    /// Who made it, or the network a show is on.
    pub studio: Option<String>,
    /// Whether a show still runs or a film is out, in the words of the
    /// server.
    pub status: Option<String>,
    /// Not on the server yet, which fetches it when asked: an episode of
    /// a podcast that is only known from the feed.
    pub pending: bool,
    /// How far the user is in all of it, 0–1, where the server tells
    /// more than the place in the item: a chapter tells it of its book.
    pub whole_progress: Option<f64>,
    /// Played at least once, or for shows, seasons and albums: completely.
    pub watched: bool,
    /// How often the user played it, as far as the server counts that.
    pub view_count: u32,
    /// 0–10; half of it are stars.
    pub user_rating: Option<f32>,
    /// `2020-01-02`.
    pub originally_available_at: Option<String>,
    /// The picture for a tile, to hand to `Bridge::cover`.
    pub cover: Option<String>,
    /// A few colours of `cover` as a BlurHash, to paint until the picture
    /// is there; when the server tells.
    pub cover_blur: Option<String>,
    /// For an episode: a picture of the episode itself, a wide one as a
    /// rule. Its `cover` is the poster of its show.
    pub still: Option<String>,
    pub still_blur: Option<String>,
    /// The picture for a background.
    pub art: Option<String>,
    pub art_blur: Option<String>,
    /// For a playlist: `audio` or `video`, what it holds.
    pub playlist_kind: Option<String>,
    /// For an item of a playlist: its place in it, to hand to
    /// `Bridge::remove_from_playlist`.
    pub playlist_entry: Option<String>,
    /// Whether a playlist fills itself by a rule: such a one cannot be
    /// renamed or put in another order here.
    pub smart: bool,
    pub parent_id: Option<String>,
    pub parent_title: Option<String>,
    pub grandparent_id: Option<String>,
    pub grandparent_title: Option<String>,
    /// Everybody a track is by, to write under its title: its artist, and
    /// the guests on it: `Mumford & Sons feat. Hozier`.
    pub performers: Option<String>,
    /// The guests by themselves, for where each name leads to its page.
    pub guests: Vec<Guest>,
    /// How many playable items a show, season or album holds, and how many
    /// of them were played.
    pub leaf_count: Option<u32>,
    pub viewed_leaf_count: Option<u32>,
    pub child_count: Option<u32>,
    /// `s01e02` for episodes.
    pub season_episode: Option<String>,
    pub genres: Vec<String>,
    /// Whether the item itself can be played (as opposed to opened).
    pub playable: bool,
    /// Whether this is an album of a library of photos rather than a
    /// photo: a Plex server calls both a photo.
    pub photo_album: bool,
}

impl From<&model::Item> for Item {
    fn from(item: &model::Item) -> Self {
        let episode = item.kind == model::ItemKind::Episode;
        Self {
            id: item.rating_key.to_string(),
            kind: item.kind.into(),
            title: item.title.clone(),
            summary: item.summary.clone(),
            year: item.year,
            index: item.index,
            parent_index: item.parent_index,
            duration_ms: item.duration,
            view_offset_ms: item.view_offset,
            newest_first: item.newest_first,
            content_rating: item.content_rating.clone(),
            audience_rating: item.audience_rating,
            studio: item.studio.clone(),
            status: item.status.clone(),
            pending: item.pending,
            whole_progress: item.progress,
            watched: item.is_watched(),
            view_count: item.view_count,
            user_rating: item.user_rating,
            originally_available_at: item.originally_available_at.clone(),
            cover: item.cover().map(str::to_owned),
            cover_blur: item.cover_blur_hash().map(str::to_owned),
            still: item.thumb.clone().filter(|_| episode),
            still_blur: item.thumb_blur_hash.clone().filter(|_| episode),
            art: item.art.clone(),
            art_blur: item.art_blur_hash.clone(),
            playlist_kind: item.playlist_type.clone(),
            playlist_entry: item.playlist_item_id.map(|id| id.to_string()),
            smart: item.smart,
            parent_id: item.parent_rating_key.map(|id| id.to_string()),
            parent_title: item.parent_title.clone(),
            grandparent_id: item.grandparent_rating_key.map(|id| id.to_string()),
            grandparent_title: item.grandparent_title.clone(),
            performers: item.performers().filter(|_| item.kind == model::ItemKind::Track),
            guests: item
                .guests
                .iter()
                .map(|guest| Guest { id: guest.rating_key.to_string(), title: guest.title.clone() })
                .collect(),
            leaf_count: item.leaf_count,
            viewed_leaf_count: item.viewed_leaf_count,
            child_count: item.child_count,
            season_episode: item.season_episode(),
            genres: item.genres.iter().map(|genre| genre.tag.clone()).collect(),
            playable: item.kind.is_playable(),
            photo_album: item.is_photo_album(),
        }
    }
}

pub(crate) fn items(items: &[model::Item]) -> Vec<Item> {
    items.iter().map(Item::from).collect()
}

/// A part of a long list.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ItemPage {
    pub items: Vec<Item>,
    /// Position of the first item in the whole list.
    pub offset: u32,
    /// Size of the whole list.
    pub total: u32,
}

impl From<girens_model::Page<model::Item>> for ItemPage {
    fn from(page: girens_model::Page<model::Item>) -> Self {
        Self {
            items: items(&page.items),
            offset: page.offset,
            total: page.total,
        }
    }
}

/// A library of the server.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Section {
    pub id: String,
    /// What the library is known by wherever something is kept for it.
    pub uuid: String,
    pub title: String,
    /// What it holds: movies, shows, artists or photos.
    pub kind: Kind,
    /// What it can be browsed by, `kind` first: `Bridge::section_items` and
    /// what goes with it take one of the others as `of`. Empty when there
    /// is nothing to choose.
    pub kinds: Vec<Kind>,
}

/// Someone who is in a film, a series or an episode.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct CastMember {
    /// What the person is known by, for `person_credits` and, as the item,
    /// for `cover` with `thumb`.
    pub id: String,
    pub name: String,
    /// Who the person plays.
    pub role: Option<String>,
    pub thumb: Option<String>,
    /// The person as an item, to open the page of: that of an artist,
    /// which shows of the person what the server has.
    pub page: Item,
}

impl CastMember {
    pub(crate) fn of(server: &girens_core::backend::Server, member: model::CastMember) -> Self {
        Self {
            page: Item::from(&server.person_page(&member)),
            id: member.id,
            name: member.name,
            role: member.role,
            thumb: member.thumb,
        }
    }
}

/// What the user played and rated of a library: what its page suggests.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Discover {
    pub recently_played: Vec<Item>,
    pub most_played: Vec<Item>,
    pub highest_rated: Vec<Item>,
}

impl From<girens_model::Discover> for Discover {
    fn from(discover: girens_model::Discover) -> Self {
        Self {
            recently_played: items(&discover.recently_played),
            most_played: items(&discover.most_played),
            highest_rated: items(&discover.highest_rated),
        }
    }
}

/// One of the lists of tracks on the page of an artist.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ArtistList {
    MostPlayed,
    RecentlyPlayed,
    HighestRated,
    RecentlyAdded,
}

impl From<ArtistList> for girens_model::ArtistList {
    fn from(list: ArtistList) -> Self {
        match list {
            ArtistList::MostPlayed => Self::MostPlayed,
            ArtistList::RecentlyPlayed => Self::RecentlyPlayed,
            ArtistList::HighestRated => Self::HighestRated,
            ArtistList::RecentlyAdded => Self::RecentlyAdded,
        }
    }
}

/// What an artist's page shows besides the artist's own albums: four
/// lists of tracks, the albums of others the artist is on, and the films
/// and series the artist is in.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ArtistDiscover {
    pub most_played: Vec<Item>,
    pub recently_played: Vec<Item>,
    pub highest_rated: Vec<Item>,
    pub recently_added: Vec<Item>,
    pub appears_on: Vec<Item>,
    /// The films and series the artist is in, as a person of their cast:
    /// each once, the newest first.
    pub credits: Vec<Credit>,
    /// The books the artist wrote, the newest first.
    pub books: Vec<Item>,
}

/// A film or a series someone is in.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Credit {
    pub item: Item,
    /// Who the person plays in it.
    pub role: Option<String>,
    /// In how many episodes of a series the person is; `0` when the
    /// server does not tell.
    pub episodes: u32,
}

impl From<girens_model::ArtistDiscover> for ArtistDiscover {
    fn from(discover: girens_model::ArtistDiscover) -> Self {
        Self {
            most_played: items(&discover.most_played),
            recently_played: items(&discover.recently_played),
            highest_rated: items(&discover.highest_rated),
            recently_added: items(&discover.recently_added),
            appears_on: items(&discover.appears_on),
            credits: discover
                .credits
                .iter()
                .map(|credit| Credit { item: Item::from(&credit.item), role: credit.role.clone(), episodes: credit.episodes })
                .collect(),
            books: items(&discover.books),
        }
    }
}

impl From<&model::LibrarySection> for Section {
    fn from(section: &model::LibrarySection) -> Self {
        Self {
            id: section.key.to_string(),
            uuid: section.uuid.clone(),
            title: section.title.clone(),
            kind: section.kind.into(),
            kinds: section.browse_kinds().iter().map(|kind| (*kind).into()).collect(),
        }
    }
}

/// One way to sort a library.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Sort {
    /// What to hand to `Bridge::section_items`, with `:desc` after it for
    /// the other direction.
    pub key: String,
    pub title: String,
    pub descending_by_default: bool,
}

impl From<&model::SortOption> for Sort {
    fn from(sort: &model::SortOption) -> Self {
        Self {
            key: sort.key.clone(),
            title: sort.title.clone(),
            descending_by_default: sort.default_direction.as_deref() == Some("desc"),
        }
    }
}

/// How someone is signed in.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AccountKind {
    /// At plex.tv.
    Plex,
    /// At a Plex server, by its address and a token.
    Server,
    /// At an Ister server.
    Ister,
    /// At a Jellyfin server.
    Jellyfin,
}

/// A Jellyfin server that was found at an address.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct JellyfinFound {
    /// The address with its scheme.
    pub url: String,
    pub name: String,
    /// Whether the server lets people sign in with a code that is approved
    /// on a device that is signed in already (Quick Connect).
    pub quick_connect: bool,
}

/// A profile of a Plex Home.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Profile {
    pub id: String,
    pub title: String,
    /// Address of the avatar.
    pub thumb: Option<String>,
    /// Whether switching to it takes a PIN.
    pub protected: bool,
}

impl From<&girens_core::store::Profile> for Profile {
    fn from(profile: &girens_core::store::Profile) -> Self {
        Self {
            id: profile.uuid.clone(),
            title: profile.title.clone(),
            thumb: profile.thumb.clone(),
            protected: profile.protected,
        }
    }
}

/// An account that is signed in on this device.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Account {
    pub id: String,
    pub kind: AccountKind,
    pub name: String,
    /// Address of the avatar.
    pub thumb: Option<String>,
    /// The profile in use, when the account has profiles.
    pub profile_id: Option<String>,
    /// Address of the server that was used last.
    pub server_url: Option<String>,
    /// What that server is known by, the same on every device.
    pub server_id: Option<String>,
    /// Whether this is the account in use.
    pub active: bool,
}

/// A server the account can use.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerChoice {
    /// What to hand to `Bridge::connect_server`.
    pub id: String,
    pub name: String,
    /// Whether it is the user's own, rather than shared by someone.
    pub owned: bool,
}

/// The server that is connected.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerInfo {
    /// The same for every user of the server, on every device.
    pub id: String,
    pub name: Option<String>,
    /// Where it is, without what identifies the user.
    pub host: String,
    pub can_download: bool,
    /// Whether there is a place for what plays elsewhere: what the server
    /// tells of it, and the Chromecasts on the network.
    pub can_remote: bool,
    /// Whether the resolution to convert a video to can be chosen.
    pub can_choose_resolution: bool,
    /// Whether playlists can be made that hold whatever fits their rules.
    pub can_smart_playlists: bool,
    /// Whether the server keeps settings with the account: the languages
    /// to hear and read, and who sees and controls what plays.
    pub has_account_settings: bool,
    /// Whether the server lists the devices the user is signed in on.
    pub has_devices: bool,
}

/// A size to convert video to.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Resolution {
    /// What it is called: `1080p`.
    pub name: String,
    /// What the setting `transcode-media-to-resolution` holds for it.
    pub value: String,
}

/// One thing a dynamic playlist asks of what is in it.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SmartRule {
    /// What is looked at, as the server names it: `TITLE`, `GENRE`, …
    pub field: String,
    /// How it is compared: `CONTAINS`, `GREATER_THAN`, …
    pub operator: String,
    /// What it is compared with.
    pub value: Option<String>,
}

/// A playlist that holds whatever fits its rules when it is looked at.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SmartPlaylist {
    pub name: String,
    /// The id of the library it is of: one of films, shows or music.
    pub section: String,
    /// Whether one rule that fits is enough, rather than all of them.
    pub any: bool,
    pub rules: Vec<SmartRule>,
    /// How many items it holds at most.
    pub limit: Option<u32>,
    /// The order: `titleSort:asc`, `addedAt:desc`, `addedAt:asc`,
    /// `year:desc` or `year:asc`.
    pub sort: Option<String>,
}

impl From<SmartPlaylist> for girens_model::model::SmartPlaylist {
    fn from(wanted: SmartPlaylist) -> Self {
        Self {
            name: wanted.name,
            section: girens_model::ItemId::new(&wanted.section),
            any: wanted.any,
            rules: wanted
                .rules
                .into_iter()
                .map(|rule| girens_model::model::SmartRule {
                    field: rule.field,
                    operator: rule.operator,
                    value: rule.value,
                })
                .collect(),
            limit: wanted.limit,
            sort: wanted.sort,
        }
    }
}

impl From<girens_model::model::SmartPlaylist> for SmartPlaylist {
    fn from(known: girens_model::model::SmartPlaylist) -> Self {
        Self {
            name: known.name,
            section: known.section.to_string(),
            any: known.any,
            rules: known
                .rules
                .into_iter()
                .map(|rule| SmartRule {
                    field: rule.field,
                    operator: rule.operator,
                    value: rule.value,
                })
                .collect(),
            limit: known.limit,
            sort: known.sort,
        }
    }
}

/// A sign-in that waits for the user in the browser.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct BrowserLogin {
    /// The page to open.
    pub url: String,
    /// For plex.tv: the code to type at `link_page` on another device, when
    /// the browser is not on this one.
    pub link_code: Option<String>,
    pub link_page: Option<String>,
}
