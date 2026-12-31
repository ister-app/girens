//! The media server in use, whichever kind it is.
//!
//! Every kind offers the same operations under the same names; what one
//! cannot do is told by [`Server::supports`], so that the interface can
//! leave it out.

use girens_ister::IsterServer;
use girens_jellyfin::JellyfinServer;
use girens_model::model::{
    CastMember, Item, ItemKind, LibrarySection, Part, SmartPlaylist, SortOption,
};
use girens_model::subtitles::PictureSubtitles;
use girens_model::{ArtistDiscover, ArtistList, Discover, Error, ItemId, Page, PlayQueue, PlaybackState, Result};
use girens_model::plays::{Plays, Step};
use girens_plex::playback::TranscodeRequest;
use girens_plex::PlexServer;

/// Something not every kind of server can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// Keeping copies for watching offline.
    Downloads,
    /// Choosing the resolution to convert a video to.
    TranscodeResolution,
    /// Seeing what plays on other players, controlling them and playing
    /// along with them.
    Remote,
    /// Making playlists that hold whatever fits their rules.
    SmartPlaylists,
}

/// Puts the albums of an artist in order of when they came out, the newest
/// first and those without a date last, whatever order the server has them
/// in. Anything else stays as it is.
fn albums_newest_first(items: &mut [Item]) {
    if !items.iter().all(|item| item.kind == ItemKind::Album) {
        return;
    }
    items.sort_by_cached_key(|album| {
        let date = album.originally_available_at.clone();
        // The year is what the interface shows, so that goes first.
        let year = album
            .year
            .or_else(|| date.as_deref()?.get(..4)?.parse().ok());
        (std::cmp::Reverse((year, date)), album.title.to_lowercase())
    });
}

/// How to play an item.
#[derive(Debug, Clone)]
pub struct StreamOptions {
    /// Play the file as it is, rather than have the server convert it.
    pub direct: bool,
    /// What to convert to, as `<width>x<height>`.
    pub resolution: Option<String>,
    /// Have a converted stream keep Dolby and DTS sound as it is in the
    /// file, for a receiver to decode.
    pub keep_surround: bool,
    /// What the player says it plays: the rest is converted, as far as the
    /// server can do that apart from what does play.
    pub plays: Plays,
    /// What is converted in any case, as the player failed at less.
    pub at_least: Step,
    /// A receiver fetches and plays it, not this device: text it shows has
    /// to be in the stream, in a form it knows.
    pub receiver: bool,
}

/// Whether a receiver plays the video of `item` out of the stream of the
/// file as it is: H.264 is what every one of them does, in the form the
/// stream has it.
fn receiver_plays(item: &Item) -> bool {
    item.parts()
        .next()
        .and_then(girens_ister::video_codec)
        .is_none_or(|codec| codec == "h264")
}

/// A stream the server opened for an item.
#[derive(Debug, Clone)]
pub struct Opened {
    /// What mpv plays.
    pub url: String,
    /// Set when the server converts the item: the session to keep alive
    /// while playing and to end afterwards.
    pub session: Option<String>,
    /// Seconds to shift the subtitles that are loaded beside the stream.
    pub subtitle_delay: f64,
    /// Whether the stream comes as a list of many short files.
    pub segmented: bool,
    /// What is done to the file for this.
    pub step: Step,
}

/// Where a copy of an item comes from.
#[derive(Debug, Clone)]
pub struct Download {
    pub url: String,
    /// Set when the server converts the item: the session to end afterwards.
    pub session: Option<String>,
}

#[derive(Clone)]
pub enum Server {
    Plex(PlexServer),
    Ister(IsterServer),
    Jellyfin(JellyfinServer),
}

/// Calls the same method on whichever server this is.
/// What the id of the page of someone of a cast starts with, on a server
/// that has no item for such a person.
pub const PERSON: &str = "person-";

/// The people of a cast whose page was asked for, by the id of that page.
static PEOPLE: std::sync::Mutex<Option<std::collections::HashMap<ItemId, Item>>> = std::sync::Mutex::new(None);

macro_rules! each {
    ($self:ident, $server:ident => $call:expr) => {
        match $self {
            Server::Plex($server) => $call,
            Server::Ister($server) => $call,
            Server::Jellyfin($server) => $call,
        }
    };
}

impl From<PlexServer> for Server {
    fn from(server: PlexServer) -> Self {
        Server::Plex(server)
    }
}

impl From<IsterServer> for Server {
    fn from(server: IsterServer) -> Self {
        Server::Ister(server)
    }
}

impl From<JellyfinServer> for Server {
    fn from(server: JellyfinServer) -> Self {
        Server::Jellyfin(server)
    }
}

/// One change to a play queue, in the entries as the server names them.
#[derive(Debug, Clone)]
pub enum QueueEdit {
    /// Takes an entry out.
    Remove(ItemId),
    /// Puts an entry right after another, or in front of all.
    Move { entry: ItemId, after: Option<ItemId> },
    /// Puts back an item that was taken out, right after an entry or in
    /// front of all.
    Restore { item: Box<Item>, after: Option<ItemId> },
}

impl Server {
    /// Directory with everything cached for this server.
    pub fn cache_dir(&self) -> std::path::PathBuf {
        crate::host::cache_dir_of(self.machine_identifier())
    }

    /// The Plex server this is, if it is one.
    pub fn as_plex(&self) -> Option<&PlexServer> {
        match self {
            Server::Plex(server) => Some(server),
            _ => None,
        }
    }

    pub fn as_ister(&self) -> Option<&IsterServer> {
        match self {
            Server::Ister(server) => Some(server),
            _ => None,
        }
    }

    pub fn as_jellyfin(&self) -> Option<&JellyfinServer> {
        match self {
            Server::Jellyfin(server) => Some(server),
            _ => None,
        }
    }

    pub fn supports(&self, feature: Feature) -> bool {
        match (self, feature) {
            // Any player can ask a Plex server for commands.
            (Server::Plex(_), Feature::Remote) => true,
            (Server::Plex(_), Feature::SmartPlaylists) => false,
            (Server::Ister(_), Feature::SmartPlaylists) => true,
            (Server::Plex(_), _) => true,
            // Ister decides itself what it converts to.
            (Server::Ister(_), Feature::TranscodeResolution) => false,
            (Server::Ister(_), Feature::Downloads) => true,
            // Only a player the server can tell from others.
            (Server::Ister(server), Feature::Remote) => server.device_id().is_some(),
            // The file as it is, or converted to a size; the queue is kept
            // here, so there is nothing for another player to follow.
            (Server::Jellyfin(_), Feature::Downloads | Feature::TranscodeResolution) => true,
            (Server::Jellyfin(_), Feature::Remote | Feature::SmartPlaylists) => false,
        }
    }

    /// Whether the tracks mpv finds in a stream are those of the file in the
    /// same order, rather than numbered as in the file.
    pub fn streams_in_order(&self) -> bool {
        matches!(self, Server::Ister(_))
    }

    /// Whether the server forgets a player that does not report, also while
    /// it is paused.
    pub fn wants_reports_when_paused(&self) -> bool {
        matches!(self, Server::Ister(_))
    }

    /// Whether the user wants intros skipped without being asked.
    pub fn skips_intros(&self) -> bool {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => false,
            Server::Ister(server) => server.skips_intros(),
        }
    }

    /// What tells this server from others; also names its folder in the
    /// cache.
    pub fn machine_identifier(&self) -> &str {
        each!(self, server => server.machine_identifier())
    }

    pub fn friendly_name(&self) -> Option<&str> {
        each!(self, server => server.friendly_name())
    }

    /// The host the server is reached at, to tell the user.
    pub fn host(&self) -> String {
        match self {
            Server::Plex(server) => server.base_url().host_str().unwrap_or_default().to_owned(),
            Server::Ister(server) => girens_model::http::Url::parse(server.api_url())
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_default(),
            Server::Jellyfin(server) => girens_model::http::Url::parse(server.base_url())
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_default(),
        }
    }

    // Libraries

    pub async fn sections(&self) -> Result<Vec<LibrarySection>> {
        each!(self, server => server.sections().await)
    }

    pub async fn recently_added(&self) -> Result<Vec<Item>> {
        each!(self, server => server.recently_added().await)
    }

    pub async fn on_deck(&self) -> Result<Vec<Item>> {
        each!(self, server => server.on_deck().await)
    }

    pub async fn section_on_deck(&self, section: ItemId) -> Result<Vec<Item>> {
        each!(self, server => server.section_on_deck(section).await)
    }

    pub async fn section_items(
        &self,
        section: ItemId,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        each!(self, server => server.section_items(section, offset, size, sort).await)
    }

    /// Like [`Self::section_items`], of the items of the kind `of` in the
    /// library, one of its [`LibrarySection::browse_kinds`]; `None` is what
    /// the library holds itself.
    pub async fn section_items_of(
        &self,
        section: ItemId,
        of: Option<ItemKind>,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        each!(self, server => server.section_items_of(section, of, offset, size, sort).await)
    }

    /// The `size` newest of the library `section`, whose kind is `kind`.
    pub async fn section_newest(
        &self,
        section: ItemId,
        kind: ItemKind,
        size: u32,
    ) -> Result<Vec<Item>> {
        match self {
            Server::Plex(server) => {
                server
                    .section_newest(section, kind == ItemKind::Artist, size)
                    .await
            }
            Server::Ister(server) => server.section_newest(section, size).await,
            Server::Jellyfin(server) => server.section_newest(section, size).await,
        }
    }

    /// Who is in a film, a series or an episode.
    pub async fn cast(&self, id: ItemId) -> Result<Vec<CastMember>> {
        each!(self, server => server.cast(id).await)
    }

    /// Someone of a cast as an item to open the page of: the same page as
    /// that of an artist. On Ister a person is an artist. Elsewhere the
    /// server has no such item, and the page shows what the server does
    /// tell: the films and series the person is in.
    pub fn person_page(&self, member: &CastMember) -> Item {
        let key = match self {
            // Both name the person already by what the page goes by.
            Server::Ister(_) | Server::Plex(_) => member.id.clone(),
            Server::Jellyfin(_) => format!("{PERSON}{}", member.id),
        };
        let item = Item {
            rating_key: ItemId::new(&key),
            kind: ItemKind::Artist,
            title: member.name.clone(),
            thumb: member.thumb.clone(),
            // No albums: a page tells by this that there is nothing to play.
            child_count: Some(0),
            ..Item::default()
        };
        if self.person(item.rating_key).is_some() {
            // Kept, for the server cannot be asked for it again.
            let mut people = PEOPLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            people.get_or_insert_with(std::collections::HashMap::new).insert(item.rating_key, item.clone());
        }
        item
    }

    /// When `id` is the page of someone of a cast that the server has no
    /// item for: what [`Self::person_credits`] knows the person by.
    fn person(&self, id: ItemId) -> Option<String> {
        match self {
            Server::Ister(_) => None,
            Server::Plex(_) => id.as_str().starts_with(PERSON).then(|| id.to_string()),
            Server::Jellyfin(_) => id.as_str().strip_prefix(PERSON).map(str::to_owned),
        }
    }

    /// The films and series the person `id` of [`Self::cast`] is in.
    pub async fn person_credits(&self, id: &str) -> Result<Vec<Item>> {
        match self {
            Server::Plex(server) => server.person_credits(id).await,
            Server::Ister(server) => server.person_credits(ItemId::new(id)).await,
            Server::Jellyfin(server) => server.person_credits(id).await,
        }
    }

    /// At most `size` items that are like the item `id`.
    pub async fn related(&self, id: ItemId, size: u32) -> Result<Vec<Item>> {
        each!(self, server => server.related(id, size).await)
    }

    /// What the user played last, played most and rated highest of the
    /// library `section`, whose kind is `kind`: `size` of each.
    pub async fn section_discover(
        &self,
        section: ItemId,
        kind: ItemKind,
        size: u32,
    ) -> Result<Discover> {
        match self {
            Server::Plex(server) => {
                server
                    .section_discover(section, kind == ItemKind::Artist, size)
                    .await
            }
            Server::Ister(server) => server.section_discover(section, size).await,
            Server::Jellyfin(server) => server.section_discover(section, size).await,
        }
    }

    /// What the page of the artist `id` shows besides the artist's own
    /// albums: tracks the user played and rated, the ones that came
    /// last, and the albums of others the artist is on; `size` of each
    /// list of tracks.
    pub async fn artist_discover(&self, id: ItemId, size: u32) -> Result<ArtistDiscover> {
        if let Some(person) = self.person(id) {
            let credits = girens_model::Credit::plain(self.person_credits(&person).await?);
            return Ok(ArtistDiscover { credits, ..ArtistDiscover::default() });
        }
        let mut discover = each!(self, server => server.artist_discover(id, size).await)?;
        albums_newest_first(&mut discover.appears_on);
        Ok(discover)
    }

    /// What matches `query` in the library `section`, or on the whole
    /// server when `None`, of every kind and the best first as far as the
    /// server tells.
    pub async fn search_all(
        &self,
        query: &str,
        section: Option<ItemId>,
        limit: u32,
    ) -> Result<Vec<Item>> {
        match self {
            Server::Plex(server) => server.search_all(query, section, limit.div_ceil(4)).await,
            Server::Ister(server) => server.search_all(query, section, limit).await,
            Server::Jellyfin(server) => server.search_all(query, section, limit).await,
        }
    }

    pub async fn section_albums(&self, section: ItemId) -> Result<Vec<Item>> {
        each!(self, server => server.section_albums(section).await)
    }

    /// The ways a library can be sorted when it is browsed by the kind `of`.
    pub async fn section_sorts(
        &self,
        section: ItemId,
        of: Option<ItemKind>,
    ) -> Result<Vec<SortOption>> {
        each!(self, server => server.section_sorts(section, of).await)
    }

    // Items

    pub async fn item(&self, id: ItemId) -> Result<Item> {
        if self.person(id).is_some() {
            let people = PEOPLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let known = people.as_ref().and_then(|people| people.get(&id)).cloned();
            // Not handed out since the program started, as after a page of
            // the web is loaded again: the page still tells what they are in.
            return Ok(known.unwrap_or_else(|| Item { rating_key: id, kind: ItemKind::Artist, child_count: Some(0), ..Item::default() }));
        }
        each!(self, server => server.item(id).await)
    }

    pub async fn children(&self, id: ItemId) -> Result<Vec<Item>> {
        if self.person(id).is_some() {
            return Ok(Vec::new());
        }
        let mut children = each!(self, server => server.children(id).await)?;
        albums_newest_first(&mut children);
        Ok(children)
    }

    pub async fn children_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        if self.person(id).is_some() {
            return Ok(Page { items: Vec::new(), offset, total: 0 });
        }
        let mut page = each!(self, server => server.children_page(id, offset, size).await)?;
        // Part of a list stays in the order of the server: the pages of it
        // would not follow one another otherwise.
        if page.items.len() as u32 == page.total {
            albums_newest_first(&mut page.items);
        }
        Ok(page)
    }

    pub async fn all_leaves(&self, id: ItemId) -> Result<Vec<Item>> {
        each!(self, server => server.all_leaves(id).await)
    }

    pub async fn playlists(&self) -> Result<Vec<Item>> {
        each!(self, server => server.playlists().await)
    }

    pub async fn playlist_items(&self, id: ItemId) -> Result<Vec<Item>> {
        each!(self, server => server.playlist_items(id).await)
    }

    pub async fn playlist_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        each!(self, server => server.playlist_page(id, offset, size).await)
    }

    pub async fn search(&self, query: &str, kind: ItemKind, limit: u32) -> Result<Vec<Item>> {
        each!(self, server => server.search(query, kind, limit).await)
    }

    // What the user did with an item

    pub async fn mark_watched(&self, id: ItemId) -> Result<()> {
        each!(self, server => server.mark_watched(id).await)
    }

    pub async fn mark_unwatched(&self, id: ItemId) -> Result<()> {
        each!(self, server => server.mark_unwatched(id).await)
    }

    /// `rating` runs from 0 to 10.
    pub async fn rate(&self, id: ItemId, rating: f32) -> Result<()> {
        each!(self, server => server.rate(id, rating).await)
    }

    pub async fn select_audio_stream(&self, part: &Part, stream: ItemId) -> Result<()> {
        each!(self, server => server.select_audio_stream(part, stream).await)
    }

    /// `None` turns subtitles off.
    pub async fn select_subtitle_stream(&self, part: &Part, stream: Option<ItemId>) -> Result<()> {
        each!(self, server => server.select_subtitle_stream(part, stream).await)
    }

    // Addresses

    /// Where to get the image `thumb` of an item, scaled by the server.
    pub fn image_url(&self, thumb: &str, width: u32, height: u32) -> String {
        each!(self, server => server.image_url(thumb, width, height).to_string())
    }

    /// Where to get a file that belongs to an item, such as subtitles kept
    /// beside the video (the `key` of the stream).
    pub fn download_url(&self, key: &str) -> String {
        each!(self, server => server.download_url(key).to_string())
    }

    /// The pictures of a subtitle stream that is made of them.
    pub async fn picture_subtitles(&self, key: &str) -> Result<PictureSubtitles> {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => Err(girens_model::Error::Server(
                "this server has no subtitles as pictures".into(),
            )),
            Server::Ister(server) => server.picture_subtitles(key).await,
        }
    }

    // Playing

    /// What has to be done to `media` for a player that says it plays
    /// `plays`, when it is asked for as it is.
    pub fn step_for(&self, media: &girens_model::model::Media, plays: &Plays) -> Step {
        let Some(part) = media.parts.first() else {
            return Step::All;
        };
        let step = plays.verdict(part).step();
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => step,
            // Its stream does not carry every video as it is.
            Server::Ister(_) if girens_ister::carried_as_it_is(part) => step,
            Server::Ister(_) => step.and(Step::Video),
        }
    }

    /// Whether the server knows `item` (with its files, as [`Server::item`]
    /// gives it) but no longer has the file that plays. Not when it does not
    /// tell: playing it will.
    pub async fn file_is_gone(&self, item: &Item) -> bool {
        let Some(part) = item.parts().next() else {
            return false;
        };
        let told = match self {
            Server::Plex(server) => server.file_is_gone(item.rating_key, part.id).await,
            Server::Ister(server) => server.file_is_gone(part).await,
            Server::Jellyfin(server) => server.file_is_gone(part).await,
        };
        told.unwrap_or_else(|err| {
            log::warn!("Could not ask whether the file is there: {err}");
            false
        })
    }

    /// Has the server make `item` (with its files, as [`Server::item`]
    /// gives it) ready to play.
    pub async fn open_stream(&self, item: &Item, options: &StreamOptions) -> Result<Opened> {
        if self.file_is_gone(item).await {
            return Err(girens_model::Error::FileGone(item.rating_key));
        }
        match self {
            Server::Plex(server) => {
                let part = item.parts().next().ok_or(girens_model::Error::NotFound(item.rating_key))?;
                let step = if options.direct {
                    options.plays.verdict(part).step().and(options.at_least)
                } else {
                    Step::All
                };
                if step == Step::File {
                    return Ok(Opened {
                        url: server.part_url(part).to_string(),
                        session: None,
                        subtitle_delay: 0.0,
                        segmented: false,
                        step,
                    });
                }
                // Asked for as it is, the picture stays as large as it is.
                let plays = (options.direct && options.plays.tells_video()).then(|| options.plays.clone());
                let request = TranscodeRequest {
                    session: new_session(),
                    video_resolution: if plays.is_some() { None } else { options.resolution.clone() },
                    offset: 0,
                    keep_surround: options.keep_surround,
                    plays,
                    at_least: options.at_least,
                };
                if let Err(err) = server.transcode_decision(item, &request).await {
                    log::warn!("The server did not accept the transcode request: {err}");
                }
                Ok(Opened {
                    url: server.transcode_url(item, &request).to_string(),
                    session: Some(request.session),
                    subtitle_delay: 0.0,
                    segmented: true,
                    step,
                })
            }
            // The server converts by itself, without a session to look after.
            Server::Ister(server) => {
                // A receiver takes the stream as it is only with video it
                // plays out of it; a DVD's it leaves out, and only the sound
                // is heard. Sound it gets converted always.
                let direct = options.direct && (!options.receiver || receiver_plays(item));
                let keep_surround = options.keep_surround && !options.receiver;
                let (url, step) = server
                    .stream_url_to_play(item, direct, keep_surround, &options.plays, options.at_least)
                    .await?;
                Ok(Opened {
                    // mpv is given the subtitles apart, as SRT; a receiver
                    // takes them from the stream, as WebVTT.
                    url: if options.receiver {
                        url.replace("subtitleFormat=SRT", "subtitleFormat=WEBVTT")
                    } else {
                        url
                    },
                    session: None,
                    subtitle_delay: girens_ister::SUBTITLE_DELAY,
                    segmented: true,
                    step,
                })
            }
            Server::Jellyfin(server) => {
                let (url, session, step) = server
                    .open_stream(
                        item,
                        options.direct,
                        options.resolution.as_deref(),
                        options.keep_surround,
                        &options.plays,
                        options.at_least,
                    )
                    .await?;
                Ok(Opened {
                    url,
                    segmented: session.is_some(),
                    session,
                    subtitle_delay: 0.0,
                    step,
                })
            }
        }
    }

    /// Where to download `item` from, to keep a copy: the file as it is, or
    /// converted to `resolution`.
    pub fn download_source(&self, item: &Item, resolution: Option<&str>) -> Result<Download> {
        match self {
            Server::Plex(server) => match resolution {
                Some(resolution) => {
                    let request = TranscodeRequest {
                        session: new_session(),
                        video_resolution: Some(resolution.to_owned()),
                        offset: 0,
                        // A copy is also for where there is no receiver.
                        keep_surround: false,
                        ..TranscodeRequest::default()
                    };
                    Ok(Download {
                        url: server.transcode_download_url(item, &request).to_string(),
                        session: Some(request.session),
                    })
                }
                None => {
                    let part = item
                        .parts()
                        .next()
                        .ok_or(girens_model::Error::NotFound(item.rating_key))?;
                    Ok(Download {
                        url: server.download_url(&part.key).to_string(),
                        session: None,
                    })
                }
            },
            Server::Ister(_) => Err(girens_model::Error::Server(
                "this server has no files to download".into(),
            )),
            Server::Jellyfin(server) => {
                let session = new_session();
                let converted = match resolution {
                    Some(resolution) => server.converted_source(item, resolution, &session)?,
                    None => None,
                };
                Ok(match converted {
                    Some(url) => Download {
                        url,
                        session: Some(session),
                    },
                    None => Download {
                        url: server.download_source(item)?,
                        session: None,
                    },
                })
            }
        }
    }

    /// The list of a converted stream of `item`, to keep a copy of part by
    /// part where a player only opens a copy that is a stream.
    #[cfg(target_vendor = "apple")]
    pub fn download_list(&self, item: &Item, resolution: &str) -> Option<Download> {
        let Server::Plex(server) = self else {
            return None;
        };
        let request = TranscodeRequest {
            session: new_session(),
            video_resolution: Some(resolution.to_owned()),
            offset: 0,
            keep_surround: false,
            ..TranscodeRequest::default()
        };
        Some(Download {
            url: server.transcode_url(item, &request).to_string(),
            session: Some(request.session),
        })
    }

    /// Keeps the conversion of what is playing going.
    pub async fn keep_stream(&self, item: &Item, session: &str) -> Result<()> {
        match self {
            Server::Plex(server) => server.ping_transcode_session(item, session).await,
            Server::Ister(_) => Ok(()),
            Server::Jellyfin(server) => server.keep_stream(session).await,
        }
    }

    /// Lets the server stop converting.
    pub async fn end_stream(&self, item: &Item, session: &str) -> Result<()> {
        match self {
            Server::Plex(server) => server.stop_transcode_session(item, session).await,
            Server::Ister(_) => Ok(()),
            Server::Jellyfin(server) => server.end_stream(session).await,
        }
    }

    /// Reports where playback of `item`, an entry of a play queue, is.
    pub async fn update_timeline(
        &self,
        item: &Item,
        position: u64,
        state: PlaybackState,
        session: Option<&str>,
        report: &girens_ister::remote::Report,
    ) -> Result<()> {
        match self {
            Server::Plex(server) => server.update_timeline(item, position, state, session).await,
            Server::Ister(server) => {
                server
                    .update_timeline(item, position, state, session, report)
                    .await
            }
            Server::Jellyfin(server) => {
                server
                    .update_timeline(item, position, state, session, report.volume)
                    .await
            }
        }
    }

    // Play queues

    pub async fn create_play_queue(
        &self,
        item: &Item,
        start_item: Option<&Item>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        each!(self, server => server.create_play_queue(item, start_item, shuffle).await)
    }

    pub async fn create_section_play_queue(
        &self,
        section: &LibrarySection,
        of: Option<ItemKind>,
        sort: Option<&str>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        each!(self, server => server.create_section_play_queue(section, of, sort, shuffle).await)
    }

    /// A queue of the tracks of `artist` in the order of `list`, that
    /// starts at `track`. `None` from a server that makes no such queue:
    /// the track is played as any other then.
    pub async fn create_artist_list_play_queue(
        &self,
        artist: ItemId,
        list: ArtistList,
        track: ItemId,
    ) -> Result<Option<PlayQueue>> {
        match self {
            Server::Ister(server) => server
                .create_artist_list_play_queue(artist, list, track)
                .await
                .map(Some),
            Server::Plex(_) | Server::Jellyfin(_) => Ok(None),
        }
    }

    pub async fn refresh_play_queue(&self, id: ItemId) -> Result<PlayQueue> {
        each!(self, server => server.refresh_play_queue(id).await)
    }

    pub async fn shuffle_play_queue(&self, id: ItemId, shuffle: bool) -> Result<PlayQueue> {
        each!(self, server => server.shuffle_play_queue(id, shuffle).await)
    }

    /// The order (`<key>:<asc|desc>`) the server keeps for the library
    /// with this uuid, for every device of the user; none where the
    /// server keeps none or does not answer.
    pub async fn kept_section_sort(&self, uuid: &str) -> Option<String> {
        match self {
            Server::Ister(server) => server.library_sort(uuid).await.ok().flatten(),
            Server::Plex(_) | Server::Jellyfin(_) => None,
        }
    }

    /// Has the server keep the order of a library, where it can.
    pub async fn keep_section_sort(&self, uuid: &str, sort: &str) {
        if let Server::Ister(server) = self {
            if let Err(err) = server.set_library_sort(uuid, sort).await {
                log::warn!("The server did not keep the order of a library: {err}");
            }
        }
    }

    /// Adds `item` to a queue: after the entry `after`, which is the one
    /// that is playing, or at the end.
    pub async fn add_to_play_queue(
        &self,
        id: ItemId,
        item: &Item,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        match self {
            Server::Plex(server) => server.add_to_play_queue(id, item, after.is_some()).await,
            Server::Ister(server) => server.add_to_play_queue(id, item, after).await,
            Server::Jellyfin(server) => server.add_to_play_queue(id, item, after).await,
        }
    }

    /// Takes an entry out of a queue.
    pub async fn remove_from_play_queue(&self, id: ItemId, entry: ItemId) -> Result<PlayQueue> {
        each!(self, server => server.remove_from_play_queue(id, entry).await)
    }

    /// Puts an entry of a queue right after another, or in front of all.
    pub async fn move_in_play_queue(
        &self,
        id: ItemId,
        entry: ItemId,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        each!(self, server => server.move_in_play_queue(id, entry, after).await)
    }

    /// Makes one change to a queue and gives what the queue is then.
    pub async fn edit_play_queue(&self, id: ItemId, edit: QueueEdit) -> Result<PlayQueue> {
        match edit {
            QueueEdit::Remove(entry) => self.remove_from_play_queue(id, entry).await,
            QueueEdit::Move { entry, after } => self.move_in_play_queue(id, entry, after).await,
            QueueEdit::Restore { item, after } => {
                // Ister and Jellyfin add right after any entry.
                let plex = matches!(self, Server::Plex(_));
                if after.is_some() && !plex {
                    return self.add_to_play_queue(id, &item, after).await;
                }
                // Plex adds only right after what plays or at the end, and
                // nothing is added in front of all: from where it came, the
                // entry is put where it was. After what plays it is in the
                // part of a long queue that the server tells of.
                let added = match self {
                    Server::Plex(server) => server.add_to_play_queue(id, &item, true).await?,
                    _ => self.add_to_play_queue(id, &item, None).await?,
                };
                let same = |queued: &Item| queued.rating_key == item.rating_key;
                let next = added
                    .selected_item_id
                    .and_then(|playing| {
                        added.items.iter().position(|queued| queued.play_queue_item_id == Some(playing))
                    })
                    .map(|playing| playing + 1)
                    .filter(|next| plex && added.items.get(*next).is_some_and(same));
                let Some(at) = next.or_else(|| added.items.iter().rposition(same)) else {
                    return Ok(added);
                };
                let before = at.checked_sub(1).and_then(|before| added.items[before].play_queue_item_id);
                match added.items[at].play_queue_item_id {
                    Some(entry) if before != after => self.move_in_play_queue(id, entry, after).await,
                    _ => Ok(added),
                }
            }
        }
    }

    /// Makes a playlist with `item` as the first in it.
    pub async fn create_playlist(&self, name: &str, item: &Item) -> Result<ItemId> {
        each!(self, server => server.create_playlist(name, item).await)
    }

    /// Has the server fetch an item it does not have yet, see
    /// [`Item::pending`].
    pub async fn fetch_pending(&self, id: ItemId) -> Result<()> {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => Err(Error::NotFound(id)),
            Server::Ister(server) => server.fetch_podcast_episode(id).await,
        }
    }

    /// Makes a playlist that holds whatever fits its rules; see
    /// [`Feature::SmartPlaylists`].
    pub async fn create_smart_playlist(&self, wanted: &SmartPlaylist) -> Result<ItemId> {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => Err(Error::NotFound(wanted.section)),
            Server::Ister(server) => server.create_smart_playlist(wanted).await,
        }
    }

    /// What in a library fits rules, as a playlist by those rules would
    /// hold it.
    pub async fn filtered_items(&self, wanted: &SmartPlaylist) -> Result<Vec<Item>> {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => Err(Error::NotFound(wanted.section)),
            Server::Ister(server) => server.filtered_items(wanted).await,
        }
    }

    /// The rules of a playlist that fills itself, where they can be
    /// changed here.
    pub async fn smart_playlist(&self, playlist: ItemId) -> Result<Option<SmartPlaylist>> {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => Ok(None),
            Server::Ister(server) => server.smart_playlist(playlist).await,
        }
    }

    /// Gives a playlist that fills itself another name, other rules or
    /// another order.
    pub async fn update_smart_playlist(&self, playlist: ItemId, wanted: &SmartPlaylist) -> Result<()> {
        match self {
            Server::Plex(_) | Server::Jellyfin(_) => Err(Error::NotFound(playlist)),
            Server::Ister(server) => server.update_smart_playlist(playlist, wanted).await,
        }
    }

    pub async fn delete_playlist(&self, playlist: ItemId) -> Result<()> {
        each!(self, server => server.delete_playlist(playlist).await)
    }

    pub async fn rename_playlist(&self, playlist: ItemId, name: &str) -> Result<()> {
        each!(self, server => server.rename_playlist(playlist, name).await)
    }

    /// Puts an entry of a playlist right after another, or first.
    pub async fn move_in_playlist(&self, playlist: ItemId, entry: ItemId, after: Option<ItemId>) -> Result<()> {
        each!(self, server => server.move_in_playlist(playlist, entry, after).await)
    }

    /// Takes an entry (see [`Item::playlist_item_id`]) out of a playlist.
    pub async fn remove_from_playlist(&self, playlist: ItemId, entry: ItemId) -> Result<()> {
        each!(self, server => server.remove_from_playlist(playlist, entry).await)
    }

    /// Adds `item` to the end of a playlist.
    pub async fn add_to_playlist(&self, playlist: ItemId, item: &Item) -> Result<()> {
        each!(self, server => server.add_to_playlist(playlist, item).await)
    }
}

/// A name for a conversion session that no other player uses.
fn new_session() -> String {
    crate::util::random_uuid()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind, title: &str, year: Option<u32>, date: Option<&str>) -> Item {
        Item {
            kind,
            title: title.into(),
            year,
            originally_available_at: date.map(str::to_owned),
            ..Item::default()
        }
    }

    fn titles(items: &[Item]) -> Vec<&str> {
        items.iter().map(|item| item.title.as_str()).collect()
    }

    #[test]
    fn albums_of_an_artist_are_listed_newest_first() {
        let album = |title, year, date| item(ItemKind::Album, title, year, date);
        let mut albums = [
            album("undated", None, None),
            album("old", Some(1999), None),
            album("spring", Some(2020), Some("2020-03-01")),
            album("autumn", Some(2020), Some("2020-10-01")),
            album("only a date", None, Some("2024-01-01")),
            album("B", Some(2010), None),
            album("a", Some(2010), None),
        ];
        albums_newest_first(&mut albums);
        assert_eq!(
            titles(&albums),
            ["only a date", "autumn", "spring", "a", "B", "old", "undated"]
        );
    }

    #[test]
    fn what_is_no_album_stays_in_its_order() {
        let mut tracks = [
            item(ItemKind::Track, "one", Some(1999), None),
            item(ItemKind::Track, "two", Some(2020), None),
        ];
        albums_newest_first(&mut tracks);
        assert_eq!(titles(&tracks), ["one", "two"]);
    }
}
