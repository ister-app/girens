//! Items, libraries and the files behind them.
//!
//! The names and the JSON form are those of Plex, which is also how
//! downloads are described on disk; other servers are mapped onto them.

use serde::{Deserialize, Serialize};

use crate::{de, ItemId};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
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
    #[default]
    #[serde(other)]
    Other,
}

impl ItemKind {
    /// The numeric type Plex uses in search and filter queries.
    pub fn search_type(self) -> Option<u32> {
        Some(match self {
            ItemKind::Movie => 1,
            ItemKind::Show => 2,
            ItemKind::Season => 3,
            ItemKind::Episode => 4,
            ItemKind::Artist => 8,
            ItemKind::Album => 9,
            ItemKind::Track => 10,
            ItemKind::Clip => 12,
            ItemKind::Photo => 13,
            ItemKind::Playlist => 15,
            ItemKind::Other => return None,
        })
    }

    /// The name Plex uses for the type.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Movie => "movie",
            ItemKind::Show => "show",
            ItemKind::Season => "season",
            ItemKind::Episode => "episode",
            ItemKind::Artist => "artist",
            ItemKind::Album => "album",
            ItemKind::Track => "track",
            ItemKind::Playlist => "playlist",
            ItemKind::Clip => "clip",
            ItemKind::Photo => "photo",
            ItemKind::Other => "",
        }
    }

    /// Tracks and albums go through the audio transcoder, the rest is video.
    pub fn is_audio(self) -> bool {
        matches!(self, ItemKind::Track | ItemKind::Album | ItemKind::Artist)
    }

    /// Whether the item itself can be played (as opposed to opened).
    pub fn is_playable(self) -> bool {
        matches!(
            self,
            ItemKind::Movie | ItemKind::Episode | ItemKind::Track | ItemKind::Clip
        )
    }
}

/// A movie, show, season, episode, artist, album, track, playlist or clip.
///
/// Plex describes all of them with the same loosely filled record; `kind`
/// tells which fields are meaningful.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub rating_key: ItemId,
    pub key: String,
    #[serde(rename = "type")]
    pub kind: ItemKind,
    #[serde(default)]
    pub title: String,
    pub title_sort: Option<String>,
    pub summary: Option<String>,
    pub year: Option<u32>,
    pub index: Option<u32>,
    pub parent_index: Option<u32>,
    /// Milliseconds.
    pub duration: Option<u64>,
    /// Resume position in milliseconds.
    #[serde(default)]
    pub view_offset: u64,
    /// Whether what is in it is listed with the newest first, where the
    /// user chooses that on the server: the episodes of a podcast.
    #[serde(default)]
    pub newest_first: Option<bool>,
    /// Not on the server yet, which can be asked to fetch it: an episode
    /// of a podcast that is only known from the feed.
    #[serde(default)]
    pub pending: bool,
    /// How far the user is in all of it, from 0 to 1, where that is more
    /// than the place in the item itself: a chapter tells it of its book.
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub view_count: u32,
    /// 0–10; the UI shows half of it as stars.
    pub user_rating: Option<f32>,
    pub last_viewed_at: Option<i64>,
    pub originally_available_at: Option<String>,
    /// For whom it is fit, as the country of the server says it: `PG-13`.
    pub content_rating: Option<String>,
    /// What people at large think of it, from 0 to 10.
    pub audience_rating: Option<f32>,
    /// Who made it, or the network a show is on.
    pub studio: Option<String>,
    /// Whether a show still runs or a film is out, in the words of the
    /// server: `Ended`.
    #[serde(default)]
    pub status: Option<String>,

    pub thumb: Option<String>,
    pub art: Option<String>,
    pub composite: Option<String>,
    pub parent_thumb: Option<String>,
    pub grandparent_thumb: Option<String>,
    /// A few colours of `thumb` as a BlurHash, to paint until the image is
    /// there; when the server tells.
    pub thumb_blur_hash: Option<String>,
    pub art_blur_hash: Option<String>,
    pub grandparent_thumb_blur_hash: Option<String>,

    pub parent_title: Option<String>,
    pub grandparent_title: Option<String>,
    #[serde(default)]
    pub parent_rating_key: Option<ItemId>,
    #[serde(default)]
    pub grandparent_rating_key: Option<ItemId>,
    /// Who else is on a track besides its artist, in the order of the
    /// server; not who its title already names.
    #[serde(default)]
    pub guests: Vec<Guest>,
    #[serde(rename = "librarySectionID")]
    pub library_section_id: Option<ItemId>,

    /// Music video for a track or trailer for a movie.
    pub primary_extra_key: Option<String>,
    pub leaf_count: Option<u32>,
    pub viewed_leaf_count: Option<u32>,
    pub child_count: Option<u32>,
    pub playlist_type: Option<String>,
    #[serde(default, deserialize_with = "de::flag")]
    pub smart: bool,
    /// Only set for items that are part of a play queue.
    #[serde(rename = "playQueueItemID")]
    pub play_queue_item_id: Option<ItemId>,
    /// Only set for the items of a playlist: what the server knows this
    /// place in it by.
    #[serde(rename = "playlistItemID")]
    pub playlist_item_id: Option<ItemId>,

    /// Where the item begins in its file, in milliseconds: not at the
    /// start for an episode that shares its file with others.
    #[serde(default)]
    pub start_offset: u64,
    /// The parts of the file one may want to skip.
    #[serde(default)]
    pub segments: Vec<Segment>,
    /// Where the chapters begin, when the file has them.
    #[serde(default, rename = "Chapter")]
    pub chapters: Vec<Chapter>,

    #[serde(default, rename = "Genre")]
    pub genres: Vec<Tag>,
    #[serde(default, rename = "Media")]
    pub media: Vec<Media>,
}

/// An artist who is on a track of someone else.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Guest {
    /// The page of the artist.
    pub rating_key: ItemId,
    pub title: String,
}

impl Item {
    /// Everybody a track is by: `Mumford & Sons feat. Hozier`.
    pub fn performers(&self) -> Option<String> {
        let artist = self.grandparent_title.clone()?;
        if self.guests.is_empty() {
            return Some(artist);
        }
        let guests: Vec<&str> = self.guests.iter().map(|guest| guest.title.as_str()).collect();
        Some(format!("{artist} feat. {}", guests.join(", ")))
    }

    /// Played at least once, or for shows, seasons and albums: completely.
    pub fn is_watched(&self) -> bool {
        match (self.leaf_count, self.viewed_leaf_count) {
            (Some(total), Some(viewed)) => total > 0 && viewed >= total,
            _ => self.view_count > 0,
        }
    }

    /// The colours of the image [`Item::cover`] gives, as a BlurHash.
    pub fn cover_blur_hash(&self) -> Option<&str> {
        match self.kind {
            ItemKind::Playlist if self.composite.is_some() => None,
            ItemKind::Episode if self.grandparent_thumb.is_some() => {
                self.grandparent_thumb_blur_hash.as_deref()
            }
            _ => self.thumb_blur_hash.as_deref(),
        }
    }

    /// The image to show on a cover tile: playlists have a composite and
    /// episodes show the poster of their show.
    pub fn cover(&self) -> Option<&str> {
        match self.kind {
            ItemKind::Playlist => self.composite.as_deref().or(self.thumb.as_deref()),
            ItemKind::Episode => self.grandparent_thumb.as_deref().or(self.thumb.as_deref()),
            _ => self.thumb.as_deref(),
        }
    }

    /// `s01e02` for episodes.
    pub fn season_episode(&self) -> Option<String> {
        match (self.kind, self.parent_index, self.index) {
            (ItemKind::Episode, Some(season), Some(episode)) => {
                Some(format!("s{season:02}e{episode:02}"))
            }
            _ => None,
        }
    }

    /// Whether this is an album of a photo library rather than a photo:
    /// Plex calls both a photo, but only a picture has a file.
    pub fn is_photo_album(&self) -> bool {
        self.kind == ItemKind::Photo && self.media.is_empty()
    }

    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.media.iter().flat_map(|media| media.parts.iter())
    }

    pub fn streams(&self, kind: StreamKind) -> impl Iterator<Item = &Stream> {
        self.parts()
            .flat_map(|part| part.streams.iter())
            .filter(move |stream| stream.kind() == kind)
    }

    pub fn selected_stream(&self, kind: StreamKind) -> Option<&Stream> {
        self.streams(kind).find(|stream| stream.selected)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SegmentKind {
    Intro,
    /// The credits at the end.
    Outro,
}

/// A chapter of a file, in milliseconds from its start.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub start_time_offset: u64,
    #[serde(default)]
    pub end_time_offset: u64,
    /// The name, which not every file gives its chapters.
    pub tag: Option<String>,
}

/// A stretch of a file, in milliseconds from its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Segment {
    pub kind: SegmentKind,
    pub start: u64,
    pub end: u64,
}

/// Someone who is in a film, a series or an episode.
#[derive(Debug, Clone, PartialEq)]
pub struct CastMember {
    /// What the server knows the person by, to ask what else they are in.
    pub id: String,
    pub name: String,
    /// Who the person plays.
    pub role: Option<String>,
    /// The picture, to ask the server for like the cover of an item.
    pub thumb: Option<String>,
}

/// One thing a dynamic playlist asks of what is in it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SmartRule {
    /// What is looked at, as the server names it: `TITLE`, `GENRE`, …
    pub field: String,
    /// How it is compared: `CONTAINS`, `GREATER_THAN`, …
    pub operator: String,
    /// What it is compared with; not there for `IS_SET` and `IS_NOT_SET`.
    pub value: Option<String>,
}

/// A playlist that holds whatever fits its rules at the moment it is
/// looked at.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SmartPlaylist {
    pub name: String,
    /// The library it is of.
    pub section: ItemId,
    /// Whether one rule that fits is enough, rather than all of them.
    pub any: bool,
    pub rules: Vec<SmartRule>,
    /// How many items it holds at most.
    pub limit: Option<u32>,
    /// The order, as a library is sorted: `addedAt:desc`.
    pub sort: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Tag {
    pub tag: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub id: ItemId,
    pub container: Option<String>,
    pub video_resolution: Option<String>,
    #[serde(default, rename = "Part")]
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: ItemId,
    /// Path of the media file on the server, e.g. `/library/parts/1/2/file.mkv`.
    pub key: String,
    pub container: Option<String>,
    /// Bytes.
    pub size: Option<u64>,
    #[serde(default, rename = "Stream")]
    pub streams: Vec<Stream>,
}

/// What a picture kept inside a file is stored as: it counts as a video
/// there, but is not what plays.
pub(crate) const COVER_CODECS: [&str; 5] = ["mjpeg", "png", "bmp", "gif", "webp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    Other,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub id: ItemId,
    pub stream_type: u32,
    /// Position among the streams of the file; absent for external subtitles.
    pub index: Option<u32>,
    /// Set for external (sidecar) subtitles, which mpv has to load separately.
    pub key: Option<String>,
    pub codec: Option<String>,
    pub title: Option<String>,
    pub display_title: Option<String>,
    pub extended_display_title: Option<String>,
    pub language: Option<String>,
    pub language_code: Option<String>,
    #[serde(default)]
    pub selected: bool,
    /// Subtitles that are pictures rather than text; `key` then leads to
    /// the list of them.
    #[serde(default)]
    pub pictures: bool,
    /// Video in Dolby Vision that is no picture to a player without it
    /// (profile 5): such a player shows it in the wrong colours.
    #[serde(default)]
    pub dolby_only: bool,
    /// The profile of Dolby Vision, where a server names it: 5, 7 or 8.
    #[serde(default, rename = "DOVIProfile", skip_serializing_if = "Option::is_none")]
    pub dovi_profile: Option<u32>,
    /// Bits a colour of a video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u32>,
    /// How much colour a video has beside its light: `4:2:0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chroma_subsampling: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Channels of sound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
}

impl Stream {
    pub fn kind(&self) -> StreamKind {
        match self.stream_type {
            1 => StreamKind::Video,
            2 => StreamKind::Audio,
            3 => StreamKind::Subtitle,
            _ => StreamKind::Other,
        }
    }

    pub fn is_external(&self) -> bool {
        self.key.is_some()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySection {
    pub key: ItemId,
    pub uuid: String,
    pub title: String,
    /// `movie`, `show`, `artist` or `photo`.
    #[serde(rename = "type")]
    pub kind: ItemKind,
}

impl LibrarySection {
    /// What the library can be browsed by, what it holds itself first:
    /// music also by its albums and tracks, series also by their episodes.
    /// Of any other library there is only one thing to list.
    pub fn browse_kinds(&self) -> &'static [ItemKind] {
        // Books and podcasts come as music, but are one list of what
        // they are.
        let key = self.key.as_str();
        if key.starts_with("book-") || key.starts_with("podcast-") {
            return &[];
        }
        match self.kind {
            ItemKind::Artist => &[ItemKind::Artist, ItemKind::Album, ItemKind::Track],
            ItemKind::Show => &[ItemKind::Show, ItemKind::Episode],
            _ => &[],
        }
    }
}

/// One entry of a section's sort menu.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortOption {
    pub key: String,
    pub title: String,
    pub default_direction: Option<String>,
}
