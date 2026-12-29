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

impl Item {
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
const COVER_CODECS: [&str; 5] = ["mjpeg", "png", "bmp", "gif", "webp"];

/// A format by the one name players tell it by: servers name DTS two ways.
fn format_name(codec: &str) -> String {
    match codec.to_ascii_lowercase().as_str() {
        "dca" => "dts".to_owned(),
        "h265" => "hevc".to_owned(),
        other => other.to_owned(),
    }
}

impl Part {
    /// Whether a player that says it plays the formats `video` and `sound`
    /// plays this file as it is: its video, and of its sound the track
    /// that is chosen.
    pub fn played_by(&self, video: &[String], sound: &[String]) -> bool {
        let codec = |stream: &Stream| format_name(stream.codec.as_deref().unwrap_or_default());
        let seen = self
            .streams
            .iter()
            .filter(|stream| stream.kind() == StreamKind::Video)
            .map(codec)
            .find(|codec| !COVER_CODECS.contains(&codec.as_str()));
        let shown = !self.dolby_only() || video.iter().any(|kind| kind == "dovi");
        seen.is_none_or(|codec| video.contains(&codec)) && shown && self.heard_by(sound)
    }

    /// Whether the video is Dolby Vision that only a player with Dolby
    /// Vision shows as it is meant.
    pub fn dolby_only(&self) -> bool {
        self.streams.iter().any(|stream| stream.kind() == StreamKind::Video && stream.dolby_only)
    }

    /// Chooses, where the player does not play the sound that is chosen, a
    /// track in the same language that it does play: the Dolby Digital that
    /// a disc carries beside its TrueHD, which sounds from every speaker
    /// where converting leaves two. Tells whether it chose another.
    pub fn prefer_heard(&mut self, sound: &[String]) -> bool {
        if self.heard_by(sound) {
            return false;
        }
        let heard = |stream: &Stream| sound.contains(&format_name(stream.codec.as_deref().unwrap_or_default()));
        let tracks = || {
            self.streams
                .iter()
                .enumerate()
                .filter(|(_, stream)| stream.kind() == StreamKind::Audio && !stream.is_external())
        };
        let Some((_, chosen)) = tracks().find(|(_, stream)| stream.selected).or_else(|| tracks().next()) else {
            return false;
        };
        let language = chosen.language_code.as_deref().or(chosen.language.as_deref());
        let better = tracks()
            .find(|(_, stream)| {
                heard(stream) && stream.language_code.as_deref().or(stream.language.as_deref()) == language
            })
            .map(|(place, _)| place);
        let Some(better) = better else {
            return false;
        };
        for (place, stream) in self.streams.iter_mut().enumerate() {
            if stream.kind() == StreamKind::Audio {
                stream.selected = place == better;
            }
        }
        true
    }

    /// Whether a player that says it plays the formats `sound` plays the
    /// sound of this file as it is: the track that is chosen.
    pub fn heard_by(&self, sound: &[String]) -> bool {
        let mut tracks = self
            .streams
            .iter()
            .filter(|stream| stream.kind() == StreamKind::Audio && !stream.is_external());
        let chosen = tracks.clone().find(|stream| stream.selected).or_else(|| tracks.next());
        chosen.is_none_or(|stream| sound.contains(&format_name(stream.codec.as_deref().unwrap_or_default())))
    }
}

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

#[cfg(test)]
mod played_tests {
    use super::*;

    fn part(streams: &[(u32, &str, bool)]) -> Part {
        Part {
            streams: streams
                .iter()
                .map(|(stream_type, codec, selected)| Stream {
                    stream_type: *stream_type,
                    codec: Some((*codec).to_owned()),
                    selected: *selected,
                    ..Stream::default()
                })
                .collect(),
            ..Part::default()
        }
    }

    #[test]
    fn a_file_plays_where_its_video_and_its_chosen_sound_do() {
        let told = |formats: &[&str]| formats.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        let video = told(&["h264", "hevc"]);
        let sound = told(&["aac", "eac3", "dts"]);
        // The cover in the file does not count, nor the sound that is not chosen.
        let film = part(&[(1, "mjpeg", false), (1, "HEVC", false), (2, "truehd", false), (2, "eac3", true)]);
        assert!(film.played_by(&video, &sound));
        // Without a choice it is the first that sounds.
        let first = part(&[(1, "hevc", false), (2, "truehd", false), (2, "eac3", false)]);
        assert!(!first.played_by(&video, &sound));
        assert!(!first.heard_by(&sound));
        // DTS goes by two names.
        assert!(part(&[(1, "h264", false), (2, "dca", true)]).played_by(&video, &sound));
        assert!(!part(&[(1, "av1", false), (2, "aac", true)]).played_by(&video, &sound));
        // A track in the same language that is heard is chosen over one
        // that is not, and none in another language.
        let lang = |part: &mut Part, languages: &[&str]| {
            for (stream, language) in part.streams.iter_mut().filter(|stream| stream.stream_type == 2).zip(languages) {
                stream.language_code = Some((*language).to_owned());
            }
        };
        let mut disc = part(&[(1, "hevc", false), (2, "truehd", true), (2, "ac3", false), (2, "eac3", false)]);
        lang(&mut disc, &["eng", "fre", "eng"]);
        assert!(disc.prefer_heard(&sound));
        assert_eq!(disc.streams.iter().map(|stream| stream.selected).collect::<Vec<_>>(), [false, false, false, true]);
        assert!(!disc.prefer_heard(&sound));
        let mut other = part(&[(1, "hevc", false), (2, "truehd", true), (2, "eac3", false)]);
        lang(&mut other, &["eng", "fre"]);
        assert!(!other.prefer_heard(&sound));
        assert!(other.streams[1].selected);
        // Sound alone plays where it is heard.
        assert!(part(&[(2, "aac", true)]).played_by(&video, &sound));
    }
}
