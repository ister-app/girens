//! A connection to an Ister server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use girens_model::time::{Duration, Instant};

use girens_model::plays::{Plays, Step};
use girens_model::model::{
    CastMember, Item, ItemKind, LibrarySection, Part, SmartPlaylist, SortOption,
};
use girens_model::subtitles::PictureSubtitles;
use girens_model::{ArtistDiscover, ArtistList, Credit, Discover, Error, ItemId, Page, PlayQueue, PlaybackState, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{self, Provider, Tokens, WellKnown};
use crate::map::{self, Context, Kind, Labels, Selection};
use crate::{queries, wire};

/// A token for media and images lasts a day; it is replaced well before.
/// The formats of video the stream carries as they are, of any server;
/// anything else has to be converted to be seen at all, but for
/// [`WRAPPED_CODECS`]. MPEG-4 arrives without what a player needs to start decoding it.
#[cfg(not(target_vendor = "apple"))]
const COPIED_CODECS: [&str; 4] = ["h264", "hevc", "mpeg2video", "mpeg1video"];

/// The player of an Apple device decodes less of what the stream carries:
/// it refuses MPEG-2, the video of a DVD ("cannot decode").
#[cfg(target_vendor = "apple")]
const COPIED_CODECS: [&str; 2] = ["h264", "hevc"];

/// Asked with the stream of a file as it is: the video in fragmented MP4.
/// The player of an Apple device takes HEVC in no other form, and it is
/// where Dolby Vision has its place. A server from before it could be asked
/// ignores it, as does one that cannot give the file that way.
#[cfg(target_vendor = "apple")]
pub(crate) const VIDEO_FORM: &str = FRAGMENTED;

/// Asks for the video in fragmented MP4. So does a player that tells which
/// video it plays, like the page on a television, for HEVC: fed in short
/// files, that is the form it takes HEVC in, with its HDR and Dolby Vision.
const FRAGMENTED: &str = "&fmp4=true";

/// The formats of video the stream carries as they are in fragmented MP4
/// only, whoever plays it. A server from before it could give them that way
/// answers with a stream nothing plays, and so does any server for a file
/// that cannot be entered halfway: see [`IsterServer::gives_wrapped`].
const WRAPPED_CODECS: [&str; 2] = ["av1", "vp9"];

/// The list of the video in fragmented MP4, as a server that gives it names it.
const WRAPPED_LIST: &str = "stream_video_fmp4.m3u8";

/// The formats of video a player that is fed fragmented MP4 can be given
/// as they are, of those it says it plays.
const FED_CODECS: [&str; 4] = ["h264", "hevc", "av1", "vp9"];

/// mpv and the player of Android read the video as the stream always had it.
#[cfg(not(target_vendor = "apple"))]
pub(crate) const VIDEO_FORM: &str = "";

/// What a picture kept inside a file is stored as.
const COVER_CODECS: [&str; 5] = ["mjpeg", "png", "bmp", "gif", "webp"];

/// Whether the stream carries the video of `part` as it is, without
/// converting it, as far as can be told without asking the server.
pub fn carried_as_it_is(part: &Part) -> bool {
    (video_carried(part) || video_wrapped(part)) && sound_plays_here(part)
}

/// The codec of the video of `part`, in small letters; none when it only
/// sounds.
pub fn video_codec(part: &Part) -> Option<String> {
    part.streams
        .iter()
        .filter(|stream| stream.stream_type == 1)
        .map(|stream| stream.codec.as_deref().unwrap_or_default().to_ascii_lowercase())
        // A cover kept in the file counts as a video there, but is not
        // what plays.
        .find(|codec| !COVER_CODECS.contains(&codec.as_str()))
}

/// Whether the stream carries the video of `part` as it is.
fn video_carried(part: &Part) -> bool {
    video_codec(part).is_none_or(|codec| COPIED_CODECS.contains(&codec.as_str()))
}

/// Whether the stream carries the video of `part` in fragmented MP4 only.
fn video_wrapped(part: &Part) -> bool {
    video_codec(part).is_some_and(|codec| WRAPPED_CODECS.contains(&codec.as_str()))
}

/// The formats of sound a player that is fed the stream reads out of it:
/// the stream carries its sound in MPEG-TS, and what feeds a page does
/// not read DTS or TrueHD out of that. Dolby Digital Plus it reads out of
/// fragmented MP4, see [`FRAGMENTED_SOUND`].
const FED_SOUND: [&str; 4] = ["aac", "mp3", "ac3", "eac3"];

/// Asks for Dolby Digital Plus in fragmented MP4. A server from before it
/// could be asked ignores it, which the list it answers with tells.
const FRAGMENTED_SOUND: &str = "&fmp4Audio=true";

/// Asks for converted sound with its channels, as Dolby Digital. A server
/// from before it could be asked ignores it and makes two channels of it.
const SURROUND: &str = "&convertAudioTo=ac3";

/// Asks for converted video as large as 1080 lines, where the server would
/// otherwise stop at 720.
const SHARP: &str = "&maxHeight=1080";

/// Whether the player gains by more than 720 lines: the file has them and
/// it plays them.
fn sharper(part: &Part, plays: &Plays) -> bool {
    let taller = part.video().is_some_and(|video| video.height.unwrap_or(0) > 720 || video.width.unwrap_or(0) > 1280);
    let shown = plays.video("h264").is_none_or(|format| format.size.is_none_or(|(width, height)| width >= 1920 && height >= 1080));
    taller && shown
}

/// Whether a player that is fed the stream reads the sound `format` out of
/// it as it is.
pub fn fed_sound(format: &str) -> bool {
    FED_SOUND.contains(&format)
}

/// Whether a player can be given the video of `part` as it is. One that is
/// fed only takes what fits in short files.
fn video_plays(part: &Part, plays: &Plays) -> bool {
    !plays.tells_video()
        || (plays.video_misses(part).is_none()
            && (!plays.fed || video_codec(part).is_none_or(|codec| FED_CODECS.contains(&codec.as_str()))))
}

/// Whether a player plays every sound track of `part` as it is, not only
/// the one that is chosen.
fn every_sound_plays(part: &Part, plays: &Plays) -> bool {
    part.streams.iter().filter(|stream| stream.stream_type == 2).all(|stream| plays.sound_misses(stream).is_none())
}

/// The formats of sound the player of an Apple device plays out of the
/// stream. The stream of a file as it is carries its sound untouched, and
/// that player waits forever on what it cannot decode, like DTS.
#[cfg(target_vendor = "apple")]
const PLAYED_SOUND: [&str; 4] = ["aac", "ac3", "eac3", "mp3"];

/// Whether the player can play the sound of `part` as it is: of a player
/// that tells what it plays the track that is chosen; else the player is
/// the one the application was built with.
fn sound_plays(part: &Part, plays: &Plays) -> bool {
    if !plays.tells_sound() {
        return sound_plays_here(part);
    }
    part.chosen_sound().is_none_or(|stream| plays.sound_misses(stream).is_none())
}

/// Whether the player of an Apple device can play every sound track of
/// `part` as it is. It picks a track by itself, so one it cannot play is
/// enough to convert.
#[cfg(target_vendor = "apple")]
fn sound_plays_here(part: &Part) -> bool {
    part.streams
        .iter()
        .filter(|stream| stream.stream_type == 2)
        .all(|stream| {
            let codec = stream.codec.as_deref().unwrap_or_default().to_ascii_lowercase();
            PLAYED_SOUND.contains(&codec.as_str())
        })
}

/// mpv plays any sound, and a browser is left to what it did before.
#[cfg(not(target_vendor = "apple"))]
fn sound_plays_here(_part: &Part) -> bool {
    true
}

const STREAM_TOKEN_AGE: Duration = Duration::from_secs(12 * 3600);
/// The id the server knows an entry of a queue by: here it is named
/// `<queue>:<entry>`.
fn entry_of(entry: ItemId) -> String {
    let name = entry.as_str();
    name.split_once(':')
        .map_or(name, |(_, entry)| entry)
        .to_owned()
}

/// How long the results of a search are kept, for the next kind asked for.
const SEARCH_AGE: Duration = Duration::from_secs(30);

/// How long a playlist is kept for the pages of it that are asked for
/// after the first: the server only gives it whole.
const PLAYLIST_AGE: Duration = Duration::from_secs(10 * 60);
/// The widths the server keeps images in.
const IMAGE_WIDTHS: [u32; 7] = [160, 240, 320, 480, 640, 960, 1280];
/// How far the subtitle files of the server are shifted, in seconds.
pub const SUBTITLE_DELAY: f64 = -1.48;

/// Called with the new refresh token whenever the provider replaces it.
pub type TokenKeeper = Arc<dyn Fn(&str) + Send + Sync>;

/// What the server and its answers are fitted to.
#[derive(Debug, Clone, Default)]
pub struct Player {
    /// The languages to show titles in, most wanted first.
    pub languages: Vec<String>,
    /// The words for what has no title.
    pub labels: Labels,
    /// Names this player to the server; a UUID.
    pub device: String,
}

/// Who is signed in.
#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

/// What a play queue was made of, to make it again in another order.
#[derive(Clone)]
struct QueueSource {
    input: Value,
}

/// The settings a stream was opened with, which the server wants to hear
/// with every report.
#[derive(Clone, Copy)]
struct Opened {
    direct: bool,
    file: ItemId,
}

struct Inner {
    http: girens_model::http::Client,
    well_known: WellKnown,
    machine: String,
    provider: Provider,
    tokens: tokio::sync::Mutex<Tokens>,
    keeper: TokenKeeper,
    user: User,
    /// Only told to the server when it is a UUID, as the server wants.
    device: Option<String>,
    stream_token: RwLock<(String, Instant)>,
    stream_token_refresh: tokio::sync::Mutex<()>,
    context: RwLock<Context>,
    queues: Mutex<HashMap<ItemId, QueueSource>>,
    /// Held while the server is told where playback is, so that it hears
    /// of one position at a time.
    reporting: tokio::sync::Mutex<()>,
    opened: Mutex<HashMap<ItemId, Opened>>,
    search: Mutex<Option<(String, Instant, Vec<Item>)>>,
    /// The playlist a page was asked of last. Held while it is fetched, so
    /// that pages asked for at once fetch it once.
    playlist: tokio::sync::Mutex<Option<(ItemId, Instant, Vec<Item>)>>,
    /// The queue entries made for items that play outside a queue.
    own_entries: Mutex<HashMap<ItemId, ItemId>>,
    /// Where the answers of the server are written, to make test data.
    record: Mutex<Option<std::path::PathBuf>>,
    /// What is kept for devices and for playing along.
    remote: crate::remote::State,
    /// Whether the server has its diagnostics, once it was asked.
    diagnostics: tokio::sync::OnceCell<bool>,
}

/// A server that is not kept in use by whoever holds this.
pub(crate) struct WeakServer(std::sync::Weak<Inner>);

impl WeakServer {
    pub(crate) fn upgrade(&self) -> Option<IsterServer> {
        self.0.upgrade().map(|inner| IsterServer { inner })
    }
}

#[derive(Clone)]
pub struct IsterServer {
    inner: Arc<Inner>,
}

#[derive(Deserialize)]
struct GraphQlError {
    message: String,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphQlError>,
}

/// A name for the server that can also name a folder: it has no id of its
/// own, so its address stands in.
pub fn machine_identifier(api_url: &str) -> String {
    let address = api_url
        .split_once("://")
        .map_or(api_url, |(_, address)| address);
    let safe: String = address
        .trim_end_matches('/')
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '.' || c == '-' => c.to_ascii_lowercase(),
            _ => '_',
        })
        .collect();
    format!("ister_{safe}")
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl IsterServer {
    /// Connects with tokens from a sign-in or from an earlier session
    /// (see [`auth::refresh`]).
    pub async fn connect(
        http: girens_model::http::Client,
        well_known: WellKnown,
        provider: Provider,
        tokens: Tokens,
        player: Player,
        keeper: TokenKeeper,
    ) -> Result<Self> {
        let Player {
            languages,
            labels,
            device,
        } = player;
        let mut server = Self {
            inner: Arc::new(Inner {
                http,
                machine: machine_identifier(&well_known.api_url),
                well_known,
                provider,
                tokens: tokio::sync::Mutex::new(tokens),
                keeper,
                user: User {
                    id: String::new(),
                    name: String::new(),
                    email: None,
                },
                device: Some(device).filter(|device| is_uuid(device)),
                stream_token: RwLock::new((String::new(), Instant::now())),
                stream_token_refresh: tokio::sync::Mutex::new(()),
                context: RwLock::new(Context {
                    languages,
                    labels,
                    ..Context::default()
                }),
                queues: Mutex::new(HashMap::new()),
                reporting: tokio::sync::Mutex::new(()),
                opened: Mutex::new(HashMap::new()),
                search: Mutex::new(None),
                playlist: tokio::sync::Mutex::new(None),
                own_entries: Mutex::new(HashMap::new()),
                record: Mutex::new(None),
                remote: Default::default(),
                diagnostics: Default::default(),
            }),
        };

        #[derive(Deserialize)]
        struct MeAnswer {
            me: wire::Me,
        }
        let me: MeAnswer = server.query(queries::ME, json!({})).await?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SettingsAnswer {
            user_settings: wire::UserSettings,
        }
        let settings: SettingsAnswer = server.query(queries::USER_SETTINGS, json!({})).await?;
        let token = server.fetch_stream_token().await?;

        // Nothing else holds the connection yet.
        let inner = Arc::get_mut(&mut server.inner).expect("a new connection is not shared");
        inner.user = User {
            name: me
                .me
                .name
                .filter(|name| !name.is_empty())
                .or_else(|| me.me.email.clone())
                .unwrap_or_default(),
            id: me.me.id,
            email: me.me.email,
        };
        inner
            .context
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .settings = settings.user_settings;
        *inner
            .stream_token
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = (token, Instant::now());
        Ok(server)
    }

    /// Writes every answer of the server into `dir` from now on, named
    /// after the operation; this is how the test data is made.
    #[doc(hidden)]
    pub fn record_into(&self, dir: &std::path::Path) {
        *locked(&self.inner.record) = Some(dir.to_owned());
    }

    pub fn machine_identifier(&self) -> &str {
        &self.inner.machine
    }

    pub fn friendly_name(&self) -> Option<&str> {
        Some(self.inner.well_known.name.as_str()).filter(|name| !name.is_empty())
    }

    /// Where the API of the server is.
    pub fn api_url(&self) -> &str {
        &self.inner.well_known.api_url
    }

    pub fn well_known(&self) -> &WellKnown {
        &self.inner.well_known
    }

    pub fn user(&self) -> &User {
        &self.inner.user
    }

    /// Whether the user set the server to skip intros by itself.
    pub fn skips_intros(&self) -> bool {
        self.inner
            .context
            .read()
            .is_ok_and(|context| context.settings.auto_skip_intro)
    }

    /// The refresh token as it is now, to keep for the next session.
    pub async fn refresh_token(&self) -> String {
        self.inner.tokens.lock().await.refresh.clone()
    }

    /// Makes the provider forget this session.
    pub async fn sign_out(&self) -> Result<()> {
        let refresh = self.refresh_token().await;
        auth::revoke(&self.inner.http, &self.inner.provider, &refresh).await
    }

    pub(crate) fn weak(&self) -> WeakServer {
        WeakServer(Arc::downgrade(&self.inner))
    }

    pub(crate) fn remote(&self) -> &crate::remote::State {
        &self.inner.remote
    }

    /// Whether this is the same connection as `other`, rather than
    /// another one to the same server.
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// What names this player to the server, when it has such a name.
    pub fn device_id(&self) -> Option<&str> {
        self.inner.device.as_deref()
    }

    // Requests

    /// The token to ask with. `rejected` is one the server just refused:
    /// unless someone else renewed it meanwhile, it is replaced whatever
    /// its age.
    pub(crate) async fn access_token(&self, rejected: Option<&str>) -> Result<String> {
        let mut tokens = self.inner.tokens.lock().await;
        if !tokens.is_fresh() || rejected == Some(tokens.access.as_str()) {
            // One at a time: the provider may accept a refresh token once.
            let renewed =
                auth::refresh(&self.inner.http, &self.inner.provider, &tokens.refresh).await?;
            if renewed.refresh != tokens.refresh {
                (self.inner.keeper)(&renewed.refresh);
            }
            *tokens = renewed;
        }
        Ok(tokens.access.clone())
    }

    async fn request<T: DeserializeOwned>(&self, document: &str, variables: Value) -> Result<T> {
        let url = format!("{}/graphql", self.inner.well_known.api_url);
        let body = json!({ "query": document, "variables": variables });
        let mut token = self.access_token(None).await?;
        let mut renewed = false;
        let response = loop {
            let response = self
                .inner
                .http
                .post(&url)
                .bearer_auth(&token)
                .json(&body)
                .send()
                .await?;
            if response.status() != girens_model::http::StatusCode::UNAUTHORIZED {
                break response;
            }
            // A token can be withdrawn before its time, and the clocks of
            // the server and this computer need not agree. Once with a new
            // one; a session that has really ended fails at the provider.
            if renewed {
                return Err(Error::Unauthorized);
            }
            token = self.access_token(Some(&token)).await?;
            renewed = true;
        };
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status { status, url });
        }
        let text = response.text().await?;
        if let Some(dir) = locked(&self.inner.record).as_ref() {
            // Named after the operation, the second word of the document.
            let name = document
                .split(|c: char| !c.is_ascii_alphanumeric())
                .nth(1)
                .unwrap_or_default();
            let _ = std::fs::write(dir.join(format!("{name}.json")), &text);
        }
        let answer: Answer<T> = serde_json::from_str(&text).map_err(|source| Error::Decode {
            url: url.clone(),
            source,
        })?;
        if let Some(error) = answer.errors.first() {
            return Err(match error.message.as_str() {
                "Unauthorized" | "Forbidden" => Error::Unauthorized,
                message => Error::Server(message.to_owned()),
            });
        }
        answer
            .data
            .ok_or_else(|| Error::Server("the server gave no answer".into()))
    }

    /// Sends a document, with a fresh token for media when it is due.
    pub(crate) async fn query<T: DeserializeOwned>(&self, document: &str, variables: Value) -> Result<T> {
        let answer = self.request(document, variables).await?;
        self.renew_stream_token().await;
        Ok(answer)
    }

    async fn fetch_stream_token(&self) -> Result<String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct TokenAnswer {
            create_stream_token: wire::StreamToken,
        }
        let answer: TokenAnswer = self
            .request(queries::CREATE_STREAM_TOKEN, json!({}))
            .await?;
        Ok(answer.create_stream_token.token)
    }

    async fn renew_stream_token(&self) {
        let age = |server: &Self| {
            server
                .inner
                .stream_token
                .read()
                .map_or(Duration::ZERO, |token| token.1.elapsed())
        };
        if age(self) < STREAM_TOKEN_AGE {
            return;
        }
        let _one_at_a_time = self.inner.stream_token_refresh.lock().await;
        if age(self) < STREAM_TOKEN_AGE {
            return;
        }
        match self.fetch_stream_token().await {
            Ok(token) => {
                if let Ok(mut current) = self.inner.stream_token.write() {
                    *current = (token, Instant::now());
                }
            }
            Err(err) => log::warn!("Could not renew the token for media: {err}"),
        }
    }

    pub(crate) fn stream_token(&self) -> String {
        self.inner
            .stream_token
            .read()
            .map(|token| token.0.clone())
            .unwrap_or_default()
    }

    /// Takes over what the user changed for the account, for what is
    /// played and shown from now on.
    pub(crate) fn settings_changed(&self, saved: &crate::account::Settings) {
        let mut context = self
            .inner
            .context
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        context.settings.preferred_audio_languages = saved.preferred_audio_languages.clone();
        context.settings.preferred_subtitle_languages = saved.preferred_subtitle_languages.clone();
        context.settings.hide_subtitles_matching_audio = saved.hide_subtitles_matching_audio;
        context.settings.auto_skip_intro = saved.auto_skip_intro;
    }

    pub(crate) fn context(&self) -> Context {
        self.inner
            .context
            .read()
            .map(|context| context.clone())
            .unwrap_or_default()
    }

    // Libraries

    pub async fn sections(&self) -> Result<Vec<LibrarySection>> {
        #[derive(Deserialize)]
        struct Libraries {
            #[serde(default)]
            libraries: Vec<wire::Library>,
        }
        let answer: Libraries = self.query(queries::LIBRARIES, json!({})).await?;
        Ok(answer.libraries.iter().filter_map(map::section).collect())
    }

    /// The newest of every library, a row's worth of each.
    pub async fn recently_added(&self) -> Result<Vec<Item>> {
        let mut items = Vec::new();
        for section in self.sections().await? {
            items.extend(self.section_newest(section.key, 20).await?);
        }
        Ok(items)
    }

    /// The `size` newest of a library; of music its albums, which are
    /// what is added to it.
    pub async fn section_newest(&self, section: ItemId, size: u32) -> Result<Vec<Item>> {
        let newest = match map::split(section) {
            Some((Kind::Artist, _)) => {
                self.albums(Some(section), None, 0, size, Some("addedAt:desc"))
                    .await?
            }
            _ => self.section_items(section, 0, size, Some("addedAt:desc")).await?,
        };
        Ok(newest.items)
    }

    pub async fn on_deck(&self) -> Result<Vec<Item>> {
        self.recently_watched(None).await
    }

    pub async fn section_on_deck(&self, section: ItemId) -> Result<Vec<Item>> {
        self.recently_watched(Some(section)).await
    }

    async fn recently_watched(&self, section: Option<ItemId>) -> Result<Vec<Item>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            recently_watched: Option<Vec<wire::Entry>>,
        }
        let library = section.and_then(map::split).map(|(_, uuid)| uuid);
        let answer: Answer = self
            .query(queries::RECENTLY_WATCHED, json!({ "library": library }))
            .await?;
        let context = self.context();
        let mut items: Vec<Item> = answer
            .recently_watched
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| {
                context.entry(entry).or_else(|| {
                    // A book that is being read rather than listened to:
                    // for an app that has a reader.
                    entry
                        .book
                        .as_ref()
                        .filter(|_| crate::books::shows_books_to_read())
                        .map(|book| context.book(book))
                })
            })
            .collect();
        // A book shows how far the user is in all of it, not in the
        // chapter that plays.
        let books = items
            .iter()
            .any(|item| matches!(map::split(item.rating_key), Some((Kind::Chapter | Kind::Book, _))));
        if books {
            let known = self.book_progress(library).await;
            for item in &mut items {
                let book = match map::split(item.rating_key) {
                    Some((Kind::Chapter, _)) => item.parent_rating_key,
                    Some((Kind::Book, _)) => Some(item.rating_key),
                    _ => None,
                };
                item.progress = book
                    .and_then(|book| known.get(&book))
                    // One that was finished has no bar, like an episode.
                    .and_then(|(progress, finished)| (!finished).then_some(*progress));
            }
        }
        Ok(items)
    }

    /// How far the user is in each book of "continue", and whether it is
    /// finished; nothing of a server that does not tell.
    async fn book_progress(&self, library: Option<&str>) -> HashMap<ItemId, (f64, bool)> {
        #[derive(Deserialize)]
        struct Progress {
            progress: f64,
            finished: bool,
        }
        #[derive(Deserialize)]
        struct Book {
            id: String,
            progress: Option<Progress>,
        }
        #[derive(Deserialize)]
        struct Chapter {
            book: Book,
        }
        #[derive(Deserialize)]
        struct Entry {
            chapter: Option<Chapter>,
            book: Option<Book>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            recently_watched: Option<Vec<Entry>>,
        }
        let variables = json!({ "library": library });
        let first: std::sync::Mutex<Option<Option<Answer>>> = std::sync::Mutex::new(None);
        let asked = self
            .remote()
            .book_progress
            .get_or_try_init(|| async {
                match self.query::<Answer>(queries::BOOK_PROGRESS, variables.clone()).await {
                    Ok(answer) => Ok((true, Some(answer))),
                    Err(Error::Server(message)) if message.contains("progress") => Ok((false, None)),
                    // Not known yet; asked again next time.
                    Err(err) => Err(err),
                }
                .map(|(knows, answer)| {
                    first.lock().unwrap().replace(answer);
                    knows
                })
            })
            .await;
        if !asked.is_ok_and(|knows| *knows) {
            return HashMap::new();
        }
        // The answer that told the server knows it serves as well.
        let kept = first.lock().unwrap().take().flatten();
        let answer = match kept {
            Some(answer) => answer,
            None => match self.query::<Answer>(queries::BOOK_PROGRESS, variables).await {
                Ok(answer) => answer,
                Err(_) => return HashMap::new(),
            },
        };
        answer
            .recently_watched
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| entry.book.or(entry.chapter.map(|chapter| chapter.book)))
            .filter_map(|book| {
                let progress = book.progress?;
                Some((map::id(Kind::Book, &book.id), (progress.progress, progress.finished)))
            })
            .collect()
    }

    /// The movies, shows or artists of a library.
    pub async fn section_items(
        &self,
        section: ItemId,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        let (kind, library) = map::split(section).ok_or(Error::NotFound(section))?;
        let variables = paging(Some(library), offset, size, sort);
        let context = self.context();
        match kind {
            Kind::Movie => {
                #[derive(Deserialize)]
                struct Answer {
                    movies: Option<wire::Page<wire::Movie>>,
                }
                let answer: Answer = self.query(queries::MOVIES, variables).await?;
                Ok(page(answer.movies, offset, |movie| context.movie(movie)))
            }
            Kind::Show => {
                #[derive(Deserialize)]
                struct Answer {
                    shows: Option<wire::Page<wire::Show>>,
                }
                let answer: Answer = self.query(queries::SHOWS, variables).await?;
                Ok(page(answer.shows, offset, |show| context.show(show)))
            }
            Kind::Artist => {
                #[derive(Deserialize)]
                struct Answer {
                    persons: Option<wire::Page<wire::Person>>,
                }
                let answer: Answer = self.query(queries::ARTISTS, variables).await?;
                Ok(page(answer.persons, offset, |person| context.artist(person)))
            }
            Kind::Book => {
                #[derive(Deserialize)]
                struct Answer {
                    books: Option<wire::Page<wire::Book>>,
                }
                let answer: Answer = self.query(queries::BOOKS, variables).await?;
                let mut books = page(answer.books, offset, |book| context.book(book));
                // Only what can be listened to, unless the app has a reader
                // for the others.
                if !crate::books::shows_books_to_read() {
                    books.items.retain(|book| book.leaf_count.unwrap_or(0) > 0);
                }
                Ok(books)
            }
            Kind::Podcast => {
                #[derive(Deserialize)]
                struct Answer {
                    podcasts: Option<wire::Page<wire::Podcast>>,
                }
                let answer: Answer = self.query(queries::PODCASTS, variables).await?;
                Ok(page(answer.podcasts, offset, |podcast| {
                    context.podcast(podcast, None)
                }))
            }
            _ => Err(Error::NotFound(section)),
        }
    }

    /// Like [`Self::section_items`], of the items of the kind `of` in the
    /// library: the albums or tracks of one with music, the episodes of one
    /// with series.
    pub async fn section_items_of(
        &self,
        section: ItemId,
        of: Option<ItemKind>,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        let (kind, library) = map::split(section).ok_or(Error::NotFound(section))?;
        let context = self.context();
        match (kind, of) {
            (Kind::Artist, Some(ItemKind::Album)) => {
                self.albums(Some(section), None, offset, size, sort).await
            }
            (Kind::Artist, Some(ItemKind::Track)) => {
                #[derive(Deserialize)]
                struct Answer {
                    tracks: Option<wire::Page<wire::Track>>,
                }
                let variables = paging(Some(library), offset, size, sort);
                let answer: Answer = self.query(queries::TRACKS, variables).await?;
                Ok(page(answer.tracks, offset, |track| context.track(track)))
            }
            (Kind::Show, Some(ItemKind::Episode)) => {
                #[derive(Deserialize)]
                struct Answer {
                    episodes: Option<wire::Page<wire::Episode>>,
                }
                // By name they are all over the place: the newest first,
                // unless the user wants otherwise.
                let sort = sort.or(Some("addedAt:desc"));
                let variables = paging(Some(library), offset, size, sort);
                let answer: Answer = self.query(queries::EPISODES, variables).await?;
                Ok(page(answer.episodes, offset, |episode| {
                    context.episode(episode)
                }))
            }
            _ => self.section_items(section, offset, size, sort).await,
        }
    }

    async fn albums(
        &self,
        section: Option<ItemId>,
        artist: Option<&str>,
        offset: u32,
        size: u32,
        sort: Option<&str>,
    ) -> Result<Page<Item>> {
        #[derive(Deserialize)]
        struct Answer {
            albums: Option<wire::Page<wire::Album>>,
        }
        let library = section.and_then(map::split).map(|(_, uuid)| uuid);
        let mut variables = paging(library, offset, size, sort);
        variables["artist"] = json!(artist);
        let answer: Answer = self.query(queries::ALBUMS, variables).await?;
        let context = self.context();
        Ok(page(answer.albums, offset, |album| context.album(album)))
    }

    /// Every album of a music library.
    pub async fn section_albums(&self, section: ItemId) -> Result<Vec<Item>> {
        let mut albums = Vec::new();
        // The books and podcasts of a library are its albums.
        if matches!(map::split(section), Some((Kind::Book | Kind::Podcast, _))) {
            loop {
                let more = self
                    .section_items(section, albums.len() as u32, 200, None)
                    .await?;
                let (fetched, total) = (more.items.len(), more.total);
                albums.extend(more.items);
                if fetched == 0 || (albums.len() as u32) >= total || fetched < 200 {
                    return Ok(albums);
                }
            }
        }
        loop {
            let more = self
                .albums(Some(section), None, albums.len() as u32, 200, None)
                .await?;
            let done = more.items.is_empty();
            albums.extend(more.items);
            if done || albums.len() as u32 >= more.total {
                return Ok(albums);
            }
        }
    }

    /// The order the user last chose for the library with this uuid, on
    /// whatever device: `<key>:<asc|desc>` with the keys of
    /// [`Self::section_sorts`].
    pub async fn library_sort(&self, uuid: &str) -> Result<Option<String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Library {
            id: String,
            sorting: Option<String>,
            sorting_order: Option<String>,
        }
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            libraries: Vec<Library>,
        }
        let answer: Answer = self.query(queries::LIBRARY_SORTINGS, json!({})).await?;
        Ok(answer.libraries.into_iter().find(|library| library.id == uuid).map(|library| {
            sort_of(library.sorting.as_deref(), library.sorting_order.as_deref())
        }))
    }

    /// Has the server remember the order of a library for every device of
    /// the user.
    pub async fn set_library_sort(&self, uuid: &str, sort: &str) -> Result<()> {
        let sorted = paging(None, 0, 1, Some(sort));
        let variables = json!({ "library": uuid, "sorting": sorted["sorting"], "order": sorted["order"] });
        let _: Value = self.query(queries::SET_LIBRARY_SORTING, variables).await?;
        Ok(())
    }

    /// The orders a library can be shown in, named as Plex names them so
    /// that the interface knows what to call them.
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

    // Items

    pub async fn item(&self, id: ItemId) -> Result<Item> {
        let (kind, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let variables = json!({ "id": uuid });
        let context = self.context();
        let missing = || Error::NotFound(id);
        match kind {
            Kind::Movie => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    movie_by_id: Option<wire::Movie>,
                }
                let answer: Answer = self.query(queries::MOVIE, variables).await?;
                Ok(context.movie(&answer.movie_by_id.ok_or_else(missing)?))
            }
            Kind::Show => Ok(context.show(&self.show(id).await?)),
            Kind::Season => Ok(context.season(&self.season(id).await?)),
            Kind::Episode => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    episode_by_id: Option<wire::Episode>,
                }
                let answer: Answer = self.query(queries::EPISODE, variables).await?;
                Ok(context.episode(&answer.episode_by_id.ok_or_else(missing)?))
            }
            Kind::Artist => Ok(context.artist(&self.artist(id).await?)),
            Kind::Album => Ok(context.album(&self.album(id).await?)),
            Kind::Track => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    track_by_id: Option<wire::Track>,
                }
                let answer: Answer = self.query(queries::TRACK, variables).await?;
                Ok(context.track(&answer.track_by_id.ok_or_else(missing)?))
            }
            Kind::Playlist => Ok(context.playlist(&self.playlist(id).await?)),
            Kind::Book => {
                let mut book = context.book(&self.book(id).await?.0);
                // How far the user is in all of it, where the server tells.
                if let Some((progress, _)) = self.book_progress(None).await.get(&id) {
                    book.progress = Some(*progress);
                }
                Ok(book)
            }
            Kind::Chapter => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    chapter_by_id: Option<wire::Chapter>,
                }
                let answer: Answer = self.query(queries::CHAPTER, variables).await?;
                Ok(context.chapter(&answer.chapter_by_id.ok_or_else(missing)?))
            }
            Kind::Podcast => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    podcast_by_id: Option<wire::Podcast>,
                }
                let answer: Answer = self.query(queries::PODCAST, variables).await?;
                let episodes = self.podcast_episodes(id).await?.len() as u32;
                Ok(context.podcast(
                    &answer.podcast_by_id.ok_or_else(missing)?,
                    Some(episodes),
                ))
            }
            Kind::PodcastEpisode => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    podcast_episode_by_id: Option<wire::PodcastEpisode>,
                }
                let answer: Answer = self.query(queries::PODCAST_EPISODE, variables).await?;
                Ok(context.podcast_episode(
                    &answer.podcast_episode_by_id.ok_or_else(missing)?,
                    0,
                ))
            }
        }
    }

    async fn show(&self, id: ItemId) -> Result<wire::Show> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            show_by_id: Option<wire::Show>,
        }
        let answer: Answer = self.query(queries::SHOW, by_id(id)?).await?;
        answer.show_by_id.ok_or(Error::NotFound(id))
    }

    async fn season(&self, id: ItemId) -> Result<wire::Season> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            season_by_id: Option<wire::Season>,
        }
        let answer: Answer = self.query(queries::SEASON, by_id(id)?).await?;
        answer.season_by_id.ok_or(Error::NotFound(id))
    }

    async fn artist(&self, id: ItemId) -> Result<wire::Person> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            person_by_id: Option<wire::Person>,
        }
        let answer: Answer = self.query(queries::ARTIST, by_id(id)?).await?;
        answer.person_by_id.ok_or(Error::NotFound(id))
    }

    async fn album(&self, id: ItemId) -> Result<wire::Album> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            album_by_id: Option<wire::Album>,
        }
        let answer: Answer = self.query(queries::ALBUM, by_id(id)?).await?;
        answer.album_by_id.ok_or(Error::NotFound(id))
    }

    /// A book with its chapters, in order.
    async fn book(&self, id: ItemId) -> Result<(wire::Book, Vec<wire::Chapter>)> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            book_by_id: Option<Value>,
        }
        let answer: Answer = self.query(queries::BOOK, by_id(id)?).await?;
        let book = answer.book_by_id.ok_or(Error::NotFound(id))?;
        let decode = |source| Error::Decode {
            url: "book".into(),
            source,
        };
        let mut chapters: Vec<wire::Chapter> =
            serde_json::from_value(book["chapters"].clone()).map_err(decode)?;
        chapters.sort_by_key(|chapter| chapter.number);
        Ok((serde_json::from_value(book).map_err(decode)?, chapters))
    }

    /// Every episode of a podcast.
    async fn podcast_episodes(&self, id: ItemId) -> Result<Vec<Item>> {
        let mut episodes = Vec::new();
        loop {
            let page = self.podcast_page(id, episodes.len() as u32, 200).await?;
            let done = page.items.is_empty();
            episodes.extend(page.items);
            if done || episodes.len() as u32 >= page.total {
                return Ok(episodes);
            }
        }
    }

    /// `size` episodes of a podcast from position `offset`, a multiple of
    /// `size`. Also what the server has not fetched yet: it does when asked.
    async fn podcast_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            podcast_episodes: wire::Page<wire::PodcastEpisode>,
        }
        let (_, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let context = self.context();
        let variables = json!({ "podcast": uuid, "page": offset / size, "size": size });
        let answer: Answer = self.query(queries::PODCAST_EPISODES, variables).await?;
        let page = answer.podcast_episodes;
        Ok(Page {
            items: (offset + 1..)
                .zip(&page.content)
                .map(|(position, episode)| context.podcast_episode(episode, position))
                .collect(),
            offset,
            total: page.total_elements,
        })
    }

    /// Lists the episodes of a podcast with the newest or the oldest
    /// first from now on, on every player of the user.
    pub async fn set_podcast_order(&self, id: ItemId, newest_first: bool) -> Result<()> {
        let Some((Kind::Podcast, uuid)) = map::split(id) else {
            return Err(Error::NotFound(id));
        };
        let order = if newest_first { "DESCENDING" } else { "ASCENDING" };
        let _: Value = self
            .query(queries::SET_PODCAST_ORDER, json!({ "id": uuid, "order": order }))
            .await?;
        Ok(())
    }

    /// Asks the server to fetch the sound of an episode of a podcast it
    /// only knows from the feed; it can be played once that is done.
    pub async fn fetch_podcast_episode(&self, id: ItemId) -> Result<()> {
        let Some((Kind::PodcastEpisode, uuid)) = map::split(id) else {
            return Err(Error::NotFound(id));
        };
        let _: Value = self
            .query(queries::DOWNLOAD_PODCAST_EPISODE, json!({ "id": uuid }))
            .await?;
        Ok(())
    }

    async fn playlist(&self, id: ItemId) -> Result<wire::Playlist> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            playlist_by_id: Option<wire::Playlist>,
        }
        let answer: Answer = self.query(queries::PLAYLIST, by_id(id)?).await?;
        answer.playlist_by_id.ok_or(Error::NotFound(id))
    }

    /// The seasons of a show, the episodes of a season, the albums of an
    /// artist or the tracks of an album.
    pub async fn children(&self, id: ItemId) -> Result<Vec<Item>> {
        let (kind, _) = map::split(id).ok_or(Error::NotFound(id))?;
        let context = self.context();
        match kind {
            Kind::Show => Ok(context.seasons(&self.show(id).await?)),
            Kind::Season => {
                let season = self.season(id).await?;
                let mut episodes: Vec<Item> = season
                    .episodes
                    .iter()
                    .map(|episode| context.episode(episode))
                    .collect();
                episodes.sort_by_key(|episode| episode.index);
                Ok(episodes)
            }
            Kind::Artist => {
                let artist = self.artist(id).await?;
                Ok(artist
                    .albums
                    .iter()
                    .flatten()
                    .map(|album| context.album(album))
                    .collect())
            }
            Kind::Album => {
                let album = self.album(id).await?;
                let mut tracks: Vec<Item> = album
                    .tracks
                    .iter()
                    .flatten()
                    .map(|track| context.track(track))
                    .collect();
                tracks.sort_by_key(|track| (track.parent_index, track.index));
                Ok(tracks)
            }
            Kind::Book => {
                let (_, chapters) = self.book(id).await?;
                Ok(chapters
                    .iter()
                    .map(|chapter| context.chapter(chapter))
                    .collect())
            }
            Kind::Podcast => self.podcast_episodes(id).await,
            _ => Err(Error::NotFound(id)),
        }
    }

    pub async fn children_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        // The episodes of a podcast the server gives in pages itself, where
        // the page that is asked for is one of its own.
        if let Some((Kind::Podcast, _)) = map::split(id) {
            if (1..=200).contains(&size) && offset.is_multiple_of(size) {
                return self.podcast_page(id, offset, size).await;
            }
        }
        Ok(slice(&self.children(id).await?, offset, size))
    }

    /// Every episode of a show or every track of an artist.
    pub async fn all_leaves(&self, id: ItemId) -> Result<Vec<Item>> {
        let (kind, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let context = self.context();
        match kind {
            Kind::Show => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Answer {
                    show_by_id: Option<wire::ShowEpisodes>,
                }
                let answer: Answer = self.query(queries::SHOW_EPISODES, by_id(id)?).await?;
                let show = answer.show_by_id.ok_or(Error::NotFound(id))?;
                let mut episodes: Vec<Item> = show
                    .episodes
                    .iter()
                    .map(|episode| context.episode(episode))
                    .collect();
                episodes.sort_by_key(|episode| (episode.parent_index, episode.index));
                Ok(episodes)
            }
            Kind::Artist => {
                #[derive(Deserialize)]
                struct Answer {
                    tracks: Option<wire::Page<wire::Track>>,
                }
                let mut tracks = Vec::new();
                loop {
                    let variables =
                        json!({ "artist": uuid, "page": tracks.len() / 200, "size": 200 });
                    let answer: Answer = self.query(queries::TRACKS, variables).await?;
                    let more = page(answer.tracks, tracks.len() as u32, |track| {
                        context.track(track)
                    });
                    let done = more.items.is_empty();
                    tracks.extend(more.items);
                    if done || tracks.len() as u32 >= more.total {
                        return Ok(tracks);
                    }
                }
            }
            Kind::Season | Kind::Album | Kind::Book | Kind::Podcast => self.children(id).await,
            _ => Err(Error::NotFound(id)),
        }
    }

    pub async fn playlists(&self) -> Result<Vec<Item>> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            playlists: Vec<wire::Playlist>,
        }
        let answer: Answer = self.query(queries::PLAYLISTS, json!({})).await?;
        let context = self.context();
        Ok(answer
            .playlists
            .iter()
            // Playlists of books and podcasts hold nothing Girens plays.
            .filter(|playlist| matches!(playlist.library_type.as_str(), "MOVIE" | "SHOW" | "MUSIC"))
            .map(|playlist| context.playlist(playlist))
            .collect())
    }

    pub async fn playlist_items(&self, id: ItemId) -> Result<Vec<Item>> {
        let playlist = self.playlist(id).await?;
        if playlist.kind == "SMART" {
            return self.smart_items(&playlist).await;
        }
        let context = self.context();
        Ok(playlist
            .items
            .iter()
            .flatten()
            .filter_map(|entry| {
                let mut item = context.entry(entry)?;
                item.playlist_item_id = entry.id.as_deref().map(ItemId::new);
                Some(item)
            })
            .collect())
    }

    /// What fits the rules of a playlist that is made by them, as it is
    /// now, in its order and no more than it may hold.
    async fn smart_items(&self, playlist: &wire::Playlist) -> Result<Vec<Item>> {
        self.filtered(
            playlist.filter_kind.as_deref().unwrap_or_default(),
            playlist.library_id.as_deref(),
            playlist.filter.clone(),
            playlist.sorting.as_deref(),
            playlist.sorting_order.as_deref(),
        )
        .await
    }

    /// What of the kind `holds` fits `filter`, in a library or in all of
    /// them: in the order asked for and no more than the filter allows.
    pub(crate) async fn filtered(
        &self,
        holds: &str,
        library: Option<&str>,
        filter: Option<Value>,
        sorting: Option<&str>,
        order: Option<&str>,
    ) -> Result<Vec<Item>> {
        /// As many as are fetched at a time, and at most in all.
        const PAGE: u32 = 200;
        const MOST: u32 = 1000;
        #[derive(Deserialize)]
        struct Answer {
            tracks: Option<wire::Page<wire::Track>>,
            movies: Option<wire::Page<wire::Movie>>,
            episodes: Option<wire::Page<wire::Episode>>,
            persons: Option<wire::Page<wire::Person>>,
            albums: Option<wire::Page<wire::Album>>,
            shows: Option<wire::Page<wire::Show>>,
        }
        let query = match holds {
            "TRACK" => queries::FILTERED_TRACKS,
            "MOVIE" => queries::FILTERED_MOVIES,
            "EPISODE" => queries::FILTERED_EPISODES,
            "ARTIST" => queries::FILTERED_ARTISTS,
            "ALBUM" => queries::FILTERED_ALBUMS,
            "SHOW" => queries::FILTERED_SHOWS,
            _ => return Ok(Vec::new()),
        };
        let filter = filter.map(filter_input);
        let most = filter
            .as_ref()
            .and_then(|filter| filter["limit"].as_u64())
            .map_or(MOST, |limit| (limit as u32).min(MOST));
        let context = self.context();
        let mut items: Vec<Item> = Vec::new();
        for page in 0..MOST.div_ceil(PAGE) {
            let variables = json!({
                "library": library,
                "page": page,
                "size": PAGE,
                "sorting": sorting,
                "order": order,
                "filter": filter,
            });
            let answer: Answer = self.query(query, variables).await?;
            let before = items.len();
            let mut total = 0;
            if let Some(found) = answer.tracks {
                total = found.total_elements;
                items.extend(found.content.iter().map(|track| context.track(track)));
            }
            if let Some(found) = answer.movies {
                total = found.total_elements;
                items.extend(found.content.iter().map(|movie| context.movie(movie)));
            }
            if let Some(found) = answer.episodes {
                total = found.total_elements;
                items.extend(found.content.iter().map(|episode| context.episode(episode)));
            }
            if let Some(found) = answer.persons {
                total = found.total_elements;
                items.extend(found.content.iter().map(|person| context.artist(person)));
            }
            if let Some(found) = answer.albums {
                total = found.total_elements;
                items.extend(found.content.iter().map(|album| context.album(album)));
            }
            if let Some(found) = answer.shows {
                total = found.total_elements;
                items.extend(found.content.iter().map(|show| context.show(show)));
            }
            let enough = items.len() as u32 >= most.min(total);
            if enough || items.len() == before {
                break;
            }
        }
        items.truncate(most as usize);
        Ok(items)
    }

    /// Makes a playlist that holds whatever fits the rules of `wanted`.
    pub async fn create_smart_playlist(&self, wanted: &SmartPlaylist) -> Result<ItemId> {
        #[derive(Deserialize)]
        struct Made {
            id: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            create_playlist: Made,
        }
        let input = json!({ "input": smart_input(wanted)? });
        let made: Answer = self.query(queries::CREATE_PLAYLIST, input).await?;
        Ok(map::id(Kind::Playlist, &made.create_playlist.id))
    }

    /// What in a library fits the rules of `wanted`, in its order, without
    /// a playlist being made of it.
    pub async fn filtered_items(&self, wanted: &SmartPlaylist) -> Result<Vec<Item>> {
        let input = smart_input(wanted)?;
        let text = |name: &str| input[name].as_str().map(str::to_owned);
        let playlist = wire::Playlist {
            id: String::new(),
            name: String::new(),
            kind: "SMART".to_owned(),
            library_type: String::new(),
            item_count: None,
            cover_images: Vec::new(),
            items: None,
            library_id: text("libraryId"),
            filter_kind: text("filterKind"),
            filter: Some(input["filter"].clone()),
            sorting: text("sorting"),
            sorting_order: text("sortingOrder"),
        };
        self.smart_items(&playlist).await
    }

    /// The rules of the playlist `id`, to change them; `None` for a
    /// playlist the user fills, and for one with rules within rules,
    /// which only the server's own page can change.
    pub async fn smart_playlist(&self, id: ItemId) -> Result<Option<SmartPlaylist>> {
        let playlist = self.playlist(id).await?;
        Ok(smart_of(&playlist))
    }

    /// Gives the playlist `id` the name, rules and order of `wanted`. The
    /// library it is of stays what it was.
    pub async fn update_smart_playlist(&self, id: ItemId, wanted: &SmartPlaylist) -> Result<()> {
        let (_, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let _: Value = self
            .query(
                queries::UPDATE_PLAYLIST,
                json!({ "id": uuid, "input": smart_input(wanted)? }),
            )
            .await?;
        self.playlist_changed().await;
        Ok(())
    }

    /// `size` items of a playlist from position `offset`. The first page is
    /// always as the server has it now; the others are of the same list.
    pub async fn playlist_page(&self, id: ItemId, offset: u32, size: u32) -> Result<Page<Item>> {
        let mut kept = self.inner.playlist.lock().await;
        let known = kept
            .as_ref()
            .is_some_and(|(of, at, _)| offset > 0 && *of == id && at.elapsed() < PLAYLIST_AGE);
        if !known {
            *kept = None;
            *kept = Some((id, Instant::now(), self.playlist_items(id).await?));
        }
        let items = kept.as_ref().map_or(&[][..], |(_, _, items)| items);
        Ok(slice(items, offset, size))
    }

    /// Forgets the playlist that is kept, after a change to one.
    async fn playlist_changed(&self) {
        self.inner.playlist.lock().await.take();
    }

    /// The server searches everything at once; the results are kept for a
    /// moment, for when the next kind is asked for.
    pub async fn search(&self, query: &str, kind: ItemKind, limit: u32) -> Result<Vec<Item>> {
        Ok(self
            .found(query, None)
            .await?
            .into_iter()
            .filter(|item| item.kind == kind)
            .take(limit as usize)
            .collect())
    }

    /// What matches `query` in the library `section`, or on the whole
    /// server, the best matches first whatever their kind.
    pub async fn search_all(
        &self,
        query: &str,
        section: Option<ItemId>,
        limit: u32,
    ) -> Result<Vec<Item>> {
        let mut items = self.found(query, section).await?;
        items.truncate(limit as usize);
        Ok(items)
    }

    async fn found(&self, query: &str, section: Option<ItemId>) -> Result<Vec<Item>> {
        let library = section.and_then(map::split).map(|(_, uuid)| uuid);
        // Under what the results are kept: the same words in another
        // library find something else.
        let asked = format!("{}\n{query}", library.unwrap_or_default());
        let kept = locked(&self.inner.search)
            .as_ref()
            .filter(|(kept, at, _)| *kept == asked && at.elapsed() < SEARCH_AGE)
            .map(|(_, _, items)| items.clone());
        if let Some(items) = kept {
            return Ok(items);
        }
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            search: Vec<wire::SearchResult>,
        }
        let answer: Answer = match library {
            Some(library) => {
                let variables = json!({ "term": query, "size": 50, "library": library });
                self.query(queries::SEARCH_IN, variables).await?
            }
            None => {
                let variables = json!({ "term": query, "size": 50 });
                self.query(queries::SEARCH, variables).await?
            }
        };
        let context = self.context();
        let items: Vec<Item> = answer
            .search
            .iter()
            .filter_map(|result| context.search_result(result))
            .collect();
        *locked(&self.inner.search) = Some((asked, Instant::now(), items.clone()));
        Ok(items)
    }

    /// Who is in a film, a series or an episode; nobody for anything else.
    pub async fn cast(&self, id: ItemId) -> Result<Vec<CastMember>> {
        let Some((kind, uuid)) = map::split(id) else {
            return Ok(Vec::new());
        };
        let of = match kind {
            Kind::Show => "show",
            Kind::Movie => "movie",
            Kind::Episode => "episode",
            _ => return Ok(Vec::new()),
        };
        #[derive(Deserialize)]
        struct Credit {
            #[serde(rename = "characterName")]
            character: Option<String>,
            person: wire::Person,
        }
        #[derive(Deserialize)]
        struct Credits {
            #[serde(default)]
            content: Vec<Credit>,
        }
        #[derive(Deserialize)]
        struct Answer {
            cast: Option<Credits>,
        }
        let mut variables = json!({ "size": 40 });
        variables[of] = json!(uuid);
        let answer: Answer = self.query(queries::CAST, variables).await?;
        let context = self.context();
        let credits = answer.cast.map(|cast| cast.content).unwrap_or_default();
        Ok(credits
            .into_iter()
            .map(|credit| {
                let person = context.artist(&credit.person);
                CastMember {
                    id: person.rating_key.to_string(),
                    name: person.title,
                    role: credit.character.filter(|character| !character.trim().is_empty()),
                    thumb: person.thumb,
                }
            })
            .collect())
    }

    /// The films and series the person `id` (an artist, as the server has
    /// people) is in, each once.
    pub async fn person_credits(&self, id: ItemId) -> Result<Vec<Item>> {
        let credits = self.person_filmography(id).await?;
        Ok(credits.into_iter().map(|credit| credit.item).collect())
    }

    /// The films and series the person `id` is in, each once and the
    /// newest first: who they play in it, and in how many episodes of a
    /// series. The server has a credit for the series and one for every
    /// episode.
    pub async fn person_filmography(&self, id: ItemId) -> Result<Vec<Credit>> {
        let Some((Kind::Artist, uuid)) = map::split(id) else {
            return Ok(Vec::new());
        };
        #[derive(Deserialize)]
        struct Episode {
            id: String,
            show: Option<wire::Show>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Told {
            character_name: Option<String>,
            movie: Option<wire::Movie>,
            show: Option<wire::Show>,
            episode: Option<Episode>,
        }
        #[derive(Deserialize)]
        struct Person {
            credits: Option<Vec<Told>>,
        }
        #[derive(Deserialize)]
        struct Answer {
            #[serde(rename = "personById")]
            person: Option<Person>,
        }
        let answer: Answer = self
            .query(queries::PERSON_CREDITS, json!({ "id": uuid }))
            .await?;
        let context = self.context();
        let mut credits: Vec<Credit> = Vec::new();
        // The episodes that were counted, by the series they are of.
        let mut counted: Vec<(ItemId, String)> = Vec::new();
        for told in answer.person.and_then(|person| person.credits).unwrap_or_default() {
            let role = told.character_name.filter(|role| !role.trim().is_empty());
            let (item, episode, of_series) = match (told.movie, told.show, told.episode) {
                (Some(movie), _, _) => (context.movie(&movie), None, false),
                (None, Some(show), _) => (context.show(&show), None, true),
                (None, None, Some(Episode { id, show: Some(show) })) => (context.show(&show), Some(id), false),
                _ => continue,
            };
            let at = match credits.iter().position(|known| known.item.rating_key == item.rating_key) {
                Some(at) => at,
                None => {
                    credits.push(Credit { item, role: None, episodes: 0 });
                    credits.len() - 1
                }
            };
            let credit = &mut credits[at];
            // The role in the series itself goes before that in an episode.
            if of_series || credit.role.is_none() {
                credit.role = role.or(credit.role.take());
            }
            if let Some(episode) = episode {
                let one = (credit.item.rating_key, episode);
                if !counted.contains(&one) {
                    counted.push(one);
                    credit.episodes += 1;
                }
            }
        }
        // Without a year: last.
        credits.sort_by_key(|credit| std::cmp::Reverse(credit.item.year));
        Ok(credits)
    }

    /// At most `size` series that are like the series `id`; nothing for
    /// anything else.
    pub async fn related(&self, id: ItemId, size: u32) -> Result<Vec<Item>> {
        let Some((Kind::Show, uuid)) = map::split(id) else {
            return Ok(Vec::new());
        };
        #[derive(Deserialize)]
        struct Show {
            #[serde(default)]
            related: Vec<wire::Show>,
        }
        #[derive(Deserialize)]
        struct Answer {
            #[serde(rename = "showById")]
            show: Option<Show>,
        }
        let variables = json!({ "id": uuid, "limit": size });
        let answer: Answer = self.query(queries::RELATED_SHOWS, variables).await?;
        let context = self.context();
        let related = answer.show.map(|show| show.related).unwrap_or_default();
        Ok(related.iter().map(|show| context.show(show)).collect())
    }

    /// The tracks of the artist `id` the user played most, played last
    /// and rated highest, and the ones that came last, `size` of each,
    /// with the albums of others the artist is on. Nothing for anything
    /// that is no artist.
    pub async fn artist_discover(&self, id: ItemId, size: u32) -> Result<ArtistDiscover> {
        let Some((Kind::Artist, uuid)) = map::split(id) else {
            return Ok(ArtistDiscover::default());
        };
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Person {
            #[serde(default)]
            top_played_tracks: Vec<wire::Track>,
            #[serde(default)]
            recently_played_tracks: Vec<wire::Track>,
            #[serde(default)]
            top_rated_tracks: Vec<wire::Track>,
            #[serde(default)]
            recently_added_tracks: Vec<wire::Track>,
        }
        #[derive(Deserialize)]
        struct Answer {
            #[serde(rename = "personById")]
            person: Option<Person>,
            albums: Option<wire::Page<wire::Album>>,
            books: Option<wire::Page<wire::Book>>,
        }
        let variables = json!({ "id": uuid, "limit": size });
        // An artist is a person, who can be in films and series as well.
        let (answer, credits) = tokio::try_join!(
            self.query::<Answer>(queries::ARTIST_DISCOVER, variables),
            self.person_filmography(id),
        )?;
        let Some(person) = answer.person else {
            return Ok(ArtistDiscover::default());
        };
        let context = self.context();
        let tracks =
            |list: &[wire::Track]| list.iter().map(|track| context.track(track)).collect::<Vec<Item>>();
        Ok(ArtistDiscover {
            most_played: tracks(&person.top_played_tracks),
            recently_played: tracks(&person.recently_played_tracks),
            highest_rated: tracks(&person.top_rated_tracks),
            recently_added: tracks(&person.recently_added_tracks),
            appears_on: answer
                .albums
                .map(|albums| albums.content.iter().map(|album| context.album(album)).collect())
                .unwrap_or_default(),
            credits,
            books: answer
                .books
                .map(|books| books.content.iter().map(|book| context.book(book)).collect())
                .unwrap_or_default(),
        })
    }

    /// What the user played last, played most and rated highest of a
    /// library, `size` of each. Nothing for the kinds of library that
    /// have no such lists.
    pub async fn section_discover(&self, section: ItemId, size: u32) -> Result<Discover> {
        let (kind, library) = map::split(section).ok_or(Error::NotFound(section))?;
        let variables = json!({ "library": library, "limit": size });
        let context = self.context();
        /// Asks the three lists of one kind of library.
        macro_rules! lists {
            ($query:expr, $wire:ty, $recent:literal, $most:literal, $rated:literal, $item:expr) => {{
                #[derive(Deserialize)]
                struct Lists {
                    #[serde(default, rename = $recent)]
                    recent: Vec<$wire>,
                    #[serde(default, rename = $most)]
                    most: Vec<$wire>,
                    #[serde(default, rename = $rated)]
                    rated: Vec<$wire>,
                }
                #[derive(Deserialize)]
                struct Answer {
                    #[serde(rename = "libraryById")]
                    library: Option<Lists>,
                }
                let answer: Answer = self.query($query, variables).await?;
                let Some(lists) = answer.library else {
                    return Ok(Discover::default());
                };
                let items = |list: &[$wire]| list.iter().map($item).collect::<Vec<Item>>();
                Discover {
                    recently_played: items(&lists.recent),
                    most_played: items(&lists.most),
                    highest_rated: items(&lists.rated),
                }
            }};
        }
        Ok(match kind {
            Kind::Movie => lists!(
                queries::DISCOVER_MOVIES,
                wire::Movie,
                "recentlyPlayedMovies",
                "mostPlayedMovies",
                "highestRatedMovies",
                |movie| context.movie(movie)
            ),
            Kind::Show => lists!(
                queries::DISCOVER_SHOWS,
                wire::Show,
                "recentlyPlayedShows",
                "mostPlayedShows",
                "highestRatedShows",
                |show| context.show(show)
            ),
            Kind::Artist => lists!(
                queries::DISCOVER_ALBUMS,
                wire::Album,
                "recentlyPlayedAlbums",
                "mostPlayedAlbums",
                "highestRatedAlbums",
                |album| context.album(album)
            ),
            Kind::Podcast => lists!(
                queries::DISCOVER_PODCASTS,
                wire::Podcast,
                "recentlyPlayedPodcasts",
                "mostPlayedPodcasts",
                "highestRatedPodcasts",
                |podcast| context.podcast(podcast, None)
            ),
            _ => Discover::default(),
        })
    }

    // What the user did with an item

    pub async fn mark_watched(&self, id: ItemId) -> Result<()> {
        let items = self.playable(id).await?;
        self.for_each(items, |server, (media_type, uuid)| async move {
            let variables = json!({ "type": media_type, "id": uuid });
            let _: Value = server.query(queries::MARK_PLAYED, variables).await?;
            Ok(())
        })
        .await
    }

    /// Does `work` for every one of `items`, one after the other. Several
    /// at a time would be quicker for a show of hundreds of episodes, but
    /// the server trips over its own "continue watching" entry of a show
    /// when two of its episodes change at once.
    async fn for_each<T, F, Fut>(&self, items: Vec<T>, work: F) -> Result<()>
    where
        F: Fn(Self, T) -> Fut,
        Fut: std::future::Future<Output = Result<()>>,
    {
        for item in items {
            work(self.clone(), item).await?;
        }
        Ok(())
    }

    /// Forgets every play of the item: the server keeps a history rather
    /// than a mark.
    pub async fn mark_unwatched(&self, id: ItemId) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct History {
            #[serde(default)]
            playback_history: Vec<wire::Id>,
        }
        let items = self.playable(id).await?;
        self.for_each(items, |server, (media_type, uuid)| async move {
            let variables = json!({ "type": media_type, "id": uuid });
            let history: History = server.query(queries::PLAYBACK_HISTORY, variables).await?;
            for entry in history.playback_history {
                let _: Value = server
                    .query(queries::DELETE_WATCH_STATUS, json!({ "id": entry.id }))
                    .await?;
            }
            Ok(())
        })
        .await
    }

    /// The movies, episodes and tracks that `id` stands for, as the server
    /// names their type.
    async fn playable(&self, id: ItemId) -> Result<Vec<(&'static str, String)>> {
        let (kind, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let uuid_of = |item: &Item| {
            map::split(item.rating_key)
                .map(|(_, uuid)| uuid.to_owned())
                .unwrap_or_default()
        };
        Ok(match kind {
            Kind::Movie => vec![("MOVIE", uuid.to_owned())],
            Kind::Episode => vec![("EPISODE", uuid.to_owned())],
            Kind::Track => vec![("TRACK", uuid.to_owned())],
            Kind::Chapter => vec![("CHAPTER", uuid.to_owned())],
            Kind::PodcastEpisode => vec![("PODCAST_EPISODE", uuid.to_owned())],
            Kind::Book => self
                .children(id)
                .await?
                .iter()
                .map(|chapter| ("CHAPTER", uuid_of(chapter)))
                .collect(),
            Kind::Podcast => self
                .children(id)
                .await?
                .iter()
                .map(|episode| ("PODCAST_EPISODE", uuid_of(episode)))
                .collect(),
            Kind::Show | Kind::Season => self
                .all_leaves(id)
                .await?
                .iter()
                .map(|episode| ("EPISODE", uuid_of(episode)))
                .collect(),
            Kind::Album => self
                .children(id)
                .await?
                .iter()
                .map(|track| ("TRACK", uuid_of(track)))
                .collect(),
            _ => return Err(Error::NotFound(id)),
        })
    }

    /// `rating` runs from 0 to 10; 0 takes the rating away.
    pub async fn rate(&self, id: ItemId, rating: f32) -> Result<()> {
        let (kind, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let media_type = match kind {
            Kind::Movie => "MOVIE",
            Kind::Show => "SHOW",
            Kind::Episode => "EPISODE",
            Kind::Album => "ALBUM",
            Kind::Track => "TRACK",
            Kind::Book => "BOOK",
            Kind::Podcast => "PODCAST",
            _ => return Err(Error::NotFound(id)),
        };
        let rating = rating.round().clamp(0.0, 10.0) as u32;
        let rating = (rating > 0).then_some(rating);
        let variables = json!({ "type": media_type, "id": uuid, "rating": rating });
        let _: Value = self.query(queries::SET_RATING, variables).await?;
        Ok(())
    }

    /// Remembers the choice for as long as this program runs; the server
    /// has every stream ready and does not need to hear.
    pub async fn select_audio_stream(&self, part: &Part, stream: ItemId) -> Result<()> {
        self.select(part, |selection| selection.audio = Some(stream));
        Ok(())
    }

    /// `None` turns subtitles off.
    pub async fn select_subtitle_stream(&self, part: &Part, stream: Option<ItemId>) -> Result<()> {
        self.select(part, |selection| selection.subtitle = Some(stream));
        Ok(())
    }

    fn select(&self, part: &Part, change: impl FnOnce(&mut Selection)) {
        if let Ok(mut context) = self.inner.context.write() {
            change(context.selections.entry(part.id).or_default());
        }
    }

    // Addresses

    /// Where to get the image `thumb` of an item, about `width` wide.
    pub fn image_url(&self, thumb: &str, width: u32, _height: u32) -> String {
        let token = self.stream_token();
        match IMAGE_WIDTHS.iter().find(|bucket| **bucket >= width) {
            Some(bucket) => format!("{thumb}?width={bucket}&token={token}"),
            // Wider than the server keeps: the original.
            None => format!("{thumb}?token={token}"),
        }
    }

    /// Where to get a file of an item, such as subtitles (the `key` of the
    /// stream).
    pub fn download_url(&self, key: &str) -> String {
        format!("{key}?token={}", self.stream_token())
    }

    /// The pictures of a subtitle stream that has them (the `key` of the
    /// stream). The server may have to make them first, which takes a while.
    pub async fn picture_subtitles(&self, key: &str) -> Result<PictureSubtitles> {
        #[derive(Deserialize)]
        struct Cue {
            s: f64,
            e: f64,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            sheet: usize,
            sx: f32,
            sy: f32,
        }
        #[derive(Deserialize)]
        struct Index {
            width: f32,
            height: f32,
            #[serde(default)]
            sheets: Vec<String>,
            #[serde(default)]
            cues: Vec<Cue>,
        }
        let response = self
            .inner
            .http
            .get(self.download_url(key))
            .timeout(Duration::from_secs(300))
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status {
                status,
                url: key.to_owned(),
            });
        }
        let text = response.text().await?;
        let index: Index = serde_json::from_str(&text).map_err(|source| Error::Decode {
            url: key.to_owned(),
            source,
        })?;
        // The sheets are beside the index.
        let folder = key.rsplit_once('/').map_or("", |(folder, _)| folder);
        let sheets = index
            .sheets
            .iter()
            .map(|sheet| format!("{folder}/{sheet}"))
            .collect();
        let cues = index
            .cues
            .iter()
            .map(|cue| girens_model::subtitles::Cue {
                start: cue.s.max(0.0) as u64,
                end: cue.e.max(0.0) as u64,
                x: cue.x,
                y: cue.y,
                width: cue.w,
                height: cue.h,
                sheet: cue.sheet,
                sheet_x: cue.sx,
                sheet_y: cue.sy,
            })
            .collect();
        Ok(PictureSubtitles::new(index.width, index.height, sheets, cues))
    }

    // Playing

    /// What mpv plays for `item`: the server's stream of the file as it is
    /// (`direct`) or converted. With `keep_surround` a converted stream
    /// still has the sound as it is in the file, for a receiver to decode.
    pub fn stream_url(&self, item: &Item, direct: bool, keep_surround: bool) -> Result<String> {
        let address = self.stream_address(item, direct, keep_surround)?;
        self.note_opened(item, &address);
        Ok(address)
    }

    /// As [`Self::stream_url`], but for a player that tells what it plays:
    /// what it does not play is converted, and nothing else. A server from
    /// before it could be asked for the video untouched with the sound
    /// converted ignores that and answers with the sound of the file; then
    /// all of it is converted, as before.
    ///
    /// `at_least` is what has to be converted in any case, as the player
    /// failed at less. Gives what the stream is converted by as well.
    pub async fn stream_url_to_play(
        &self,
        item: &Item,
        direct: bool,
        keep_surround: bool,
        plays: &Plays,
        at_least: Step,
    ) -> Result<(String, Step)> {
        let part = item.parts().next().ok_or(Error::NotFound(item.rating_key))?;
        // What is fed takes HEVC in fragmented MP4 only. H.264 it reads out
        // of the stream as it always was; of the server's fragments of it a
        // television shows the pictures out of their order.
        let fed = plays.fed && plays.tells_video();
        // One that is fed but does not tell what it plays is not given what
        // few of them play.
        let wrapped = video_wrapped(part) && (fed || !plays.fed);
        let form = match video_codec(part).as_deref() {
            _ if wrapped => FRAGMENTED,
            Some("hevc") if fed => FRAGMENTED,
            _ if fed => "",
            _ => VIDEO_FORM,
        };
        let mut carried =
            (video_carried(part) || wrapped) && !at_least.converts_video() && video_plays(part, plays);
        if direct && carried && wrapped {
            carried = self.gives_wrapped(&self.address_of(part, true, keep_surround, form)).await;
        }
        let mut sounds = !at_least.converts_sound() && sound_plays(part, plays);
        // What is fed starts with the track the list starts with, and is
        // refused for a format named there that it does not play.
        let chosen = part.chosen_sound().filter(|_| fed);
        let start = chosen.map(|stream| format!("&defaultAudio={}", stream.id.as_str())).unwrap_or_default();
        let mut form = format!("{form}{start}");
        if let Some(stream) = chosen.filter(|stream| {
            direct && carried && sounds && stream.codec.as_deref().is_some_and(|codec| codec.eq_ignore_ascii_case("eac3"))
        }) {
            let fragmented = format!("{form}{FRAGMENTED_SOUND}");
            let address = self.address_of(part, true, keep_surround, &fragmented);
            let named = format!("stream_audio_{}_fmp4.m3u8", stream.index.unwrap_or_default());
            if self.list_of(&address).await.is_some_and(|list| list.contains(&named)) {
                form = fragmented;
            } else {
                sounds = false;
            }
        }
        // Converted to Dolby Digital, the tracks a player reads as they are
        // stay that way. Dolby Digital Plus is one of them only for who
        // takes it in fragmented MP4; what is fed was asked above.
        // After a failure all of the sound is converted, to be sure.
        let surrounds = plays.tells_video() && plays.hears("ac3") && !at_least.converts_sound();
        let surround = match (surrounds, !fed && plays.hears("eac3")) {
            (true, true) => format!("{SURROUND}{FRAGMENTED_SOUND}"),
            (true, false) => SURROUND.to_owned(),
            _ => String::new(),
        };
        // Who is given Dolby Digital for what it does not play is asked
        // that for a file with any such track, also when the one chosen
        // plays: the tracks that play stay as they are, and the others can
        // then be changed to. As they are in the file, changing to one of
        // them ended the film. The player of an Apple device waits forever
        // on such a track.
        let picks = fed || cfg!(target_vendor = "apple");
        let any_other = picks && !surround.is_empty() && !every_sound_plays(part, plays);
        if direct && carried && (!sounds || any_other) {
            let address = format!(
                "{}/master.m3u8?direct=true&transcode=false&subtitleFormat=SRT&convertAudio=true{surround}{form}&token={}",
                part.key,
                self.stream_token()
            );
            if self.converts_sound(&address).await {
                self.note_opened(item, &address);
                return Ok((address, if sounds { Step::Repack } else { Step::Sound }));
            }
        }
        // What this player does not play is not handed to it to try.
        let (address, step) = if direct && carried && sounds {
            (self.address_of(part, true, keep_surround, &form), Step::Repack)
        } else if direct {
            // The user asked for as much of the file as plays: a picture as
            // large as it can be, and the sound untouched where that plays.
            // A server from before either could be asked ignores it.
            let sharp = if sharper(part, plays) { SHARP } else { "" };
            let sound = if keep_surround || surround.is_empty() {
                String::new()
            } else {
                format!("&convertAudio=true{surround}")
            };
            let address = self
                .address_of(part, false, keep_surround, "")
                .replace("&token=", &format!("{sharp}{sound}{start}&token="));
            (address, if sounds { Step::Video } else { Step::All })
        } else {
            let address =
                self.address_of(part, false, keep_surround, "").replace("&token=", &format!("{start}&token="));
            (address, Step::All)
        };
        self.note_opened(item, &address);
        Ok((address, step))
    }

    /// Whether the server answered `address`, which asks for converted
    /// sound, with that: no sound as it is in the file is left in the list.
    async fn converts_sound(&self, address: &str) -> bool {
        self.list_of(address)
            .await
            .is_some_and(|list| list.contains("#EXT-X-STREAM-INF") && !list.contains("audio-copy"))
    }

    /// Whether the server answers `address`, which asks for the video in
    /// fragmented MP4, with that.
    async fn gives_wrapped(&self, address: &str) -> bool {
        let gives = self.list_of(address).await.is_some_and(|list| list.contains(WRAPPED_LIST));
        if !gives {
            log::info!("The server does not give this video as it is: it is converted");
        }
        gives
    }

    /// The address of the stream a copy of `item` is made of: the file as it
    /// is, or converted with `converted` or when it does not go otherwise.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn copy_address(&self, item: &Item, converted: bool) -> Result<String> {
        let part = item.parts().next().ok_or(Error::NotFound(item.rating_key))?;
        // mpv plays such a copy. Of an Apple device it is not known here
        // whether it decodes this video, and a copy cannot be converted yet
        // when it turns out not to.
        if !converted && video_wrapped(part) && !cfg!(target_vendor = "apple") {
            let address = self.address_of(part, true, false, FRAGMENTED);
            if self.gives_wrapped(&address).await {
                return Ok(address);
            }
        }
        self.stream_address(item, !converted, false)
    }

    /// The list of a stream, to see whether the server gives what it was
    /// asked for; none when it refuses.
    async fn list_of(&self, address: &str) -> Option<String> {
        match self.inner.http.get(address).send().await {
            Ok(answer) if answer.status().is_success() => answer.text().await.ok(),
            Ok(answer) => {
                log::warn!("The server refused the stream: {}", answer.status());
                None
            }
            Err(err) => {
                log::warn!("Could not ask for the stream: {err}");
                None
            }
        }
    }

    /// Keeps what `item` was opened with: it is told to the server with the
    /// reports.
    fn note_opened(&self, item: &Item, address: &str) {
        let direct = address.contains("direct=true");
        if let Some(part) = item.parts().next() {
            locked(&self.inner.opened).insert(
                item.rating_key,
                Opened {
                    direct,
                    file: part.id,
                },
            );
        }
    }

    pub(crate) fn diagnostics_known(&self) -> &tokio::sync::OnceCell<bool> {
        &self.inner.diagnostics
    }

    pub(crate) fn http(&self) -> &girens_model::http::Client {
        &self.inner.http
    }

    /// The address of the stream of `item`, as it is or converted.
    pub(crate) fn stream_address(
        &self,
        item: &Item,
        direct: bool,
        keep_surround: bool,
    ) -> Result<String> {
        let part = item
            .parts()
            .next()
            .ok_or(Error::NotFound(item.rating_key))?;
        let direct = direct && video_carried(part) && sound_plays_here(part);
        let form = if direct { VIDEO_FORM } else { "" };
        Ok(self.address_of(part, direct, keep_surround, form))
    }

    /// The address of the stream of `part`: as it is in the form `form`, or
    /// converted.
    fn address_of(
        &self,
        part: &Part,
        direct: bool,
        keep_surround: bool,
        form: &str,
    ) -> String {
        // The stream of the file as it is has its sound untouched anyway. A
        // server from before this could be asked ignores it.
        let sound = if keep_surround && !direct {
            "&copyAudio=true"
        } else {
            ""
        };
        let form = if direct { form } else { "" };
        format!(
            "{}/master.m3u8?direct={direct}&transcode={}&subtitleFormat=SRT{sound}{form}&token={}",
            part.key,
            !direct,
            self.stream_token()
        )
    }

    /// Reports where playback of `item`, an entry of a play queue, is. This
    /// is also what tells the server that the player is still there.
    pub async fn update_timeline(
        &self,
        item: &Item,
        position: u64,
        state: PlaybackState,
        _session: Option<&str>,
        report: &crate::remote::Report,
    ) -> Result<()> {
        // What plays from a copy, or was watched without the server, is in
        // no queue of the server: one is made for it to report to.
        let entry = match item.play_queue_item_id {
            Some(entry) => entry,
            None => self.queue_entry_for(item).await?,
        };
        let Some((queue, entry)) = entry.as_str().split_once(':') else {
            return Ok(());
        };
        let opened = locked(&self.inner.opened).get(&item.rating_key).copied();
        let settings = opened.map(|opened| {
            json!({
                "direct": opened.direct,
                "transcode": !opened.direct,
                "subtitleFormat": "SRT",
                "mediaFileId": opened.file.as_str(),
            })
        });
        // Stopped with nothing after it: the server is told that the
        // session is over, after this last report and never before it, as a
        // report that came later would bring the session back.
        let over = report.ended && state == PlaybackState::Stopped;
        let state = match state {
            PlaybackState::Playing => "PLAYING",
            // The report itself has no word for stopped.
            PlaybackState::Paused | PlaybackState::Stopped => "PAUSED",
        };
        // For who plays along: the moment, on the clock of the server, at
        // which the position was this.
        let position = position.min(i32::MAX as u64);
        let anchor = report
            .sampled
            .and_then(|sampled| self.server_time(sampled.elapsed()));
        let mut variables = json!({
            "id": queue,
            "item": entry,
            "progress": position,
            "settings": settings,
            "state": state,
            "device": self.inner.device,
            "anchorPosition": anchor.map(|_| position),
            "anchorTime": anchor,
            "repeat": report.repeat.map(|repeat| match repeat {
                crate::remote::Repeat::None => "NONE",
                crate::remote::Repeat::All => "ALL",
                crate::remote::Repeat::One => "ONE",
            }),
        });
        let document = match report.volume {
            Some(volume) if self.knows_volume().await => {
                variables["volume"] = json!(volume.clamp(0, 100));
                queries::UPDATE_PLAY_QUEUE
            }
            _ => queries::UPDATE_PLAY_QUEUE_PLAIN,
        };
        // One at a time: the server keeps what was watched in a row it
        // makes at the first report, and two reports that come together
        // each make one, after which it refuses every report for the item.
        let told = {
            let _one = self.inner.reporting.lock().await;
            self.query::<Value>(document, variables).await
        };
        told?;
        if over {
            self.end_playback(queue).await;
        }
        Ok(())
    }

    /// Tells the server that this player is done with `queue`, so that it
    /// does not wait a minute for the reports to stay away and stops
    /// converting for it. A server from before it could be told, or one
    /// that cannot be reached, lets the session run out as it always did.
    async fn end_playback(&self, queue: &str) {
        let told = self
            .query::<Value>(queries::END_PLAYBACK, json!({ "queue": queue }))
            .await;
        if let Err(err) = told {
            log::debug!("The server was not told that playback ended: {err}");
        }
    }

    /// The entry of a queue of the server that stands for `item`, made
    /// once for as long as this program runs.
    async fn queue_entry_for(&self, item: &Item) -> Result<ItemId> {
        if let Some(entry) = locked(&self.inner.own_entries).get(&item.rating_key) {
            return Ok(*entry);
        }
        let queue = self.create_play_queue(item, None, false).await?;
        let entry = queue
            .items
            .iter()
            .find(|entry| entry.rating_key == item.rating_key)
            .and_then(|entry| entry.play_queue_item_id)
            .ok_or(Error::NotFound(item.rating_key))?;
        locked(&self.inner.own_entries).insert(item.rating_key, entry);
        Ok(entry)
    }

    // Play queues

    /// Queue for `item`. A show continues with the next episodes.
    pub async fn create_play_queue(
        &self,
        item: &Item,
        start_item: Option<&Item>,
        shuffle: bool,
    ) -> Result<PlayQueue> {
        let input = self.queue_input(item, start_item, shuffle).await?;
        self.new_play_queue(input).await
    }

    /// What the server makes the queue for `item` of.
    pub(crate) async fn queue_input(
        &self,
        item: &Item,
        start_item: Option<&Item>,
        shuffle: bool,
    ) -> Result<Value> {
        let uuid = |id: ItemId| map::split(id).map(|(_, uuid)| uuid);
        let source = uuid(item.rating_key).ok_or(Error::NotFound(item.rating_key))?;
        let start = start_item.and_then(|start| uuid(start.rating_key));
        let of = map::split(item.rating_key).map(|(kind, _)| kind);
        let mut input = match of {
            Some(Kind::Movie) => json!({ "sourceType": "MOVIE", "sourceId": source }),
            Some(Kind::Show) => json!({ "sourceType": "SHOW", "sourceId": source, "startId": start }),
            // A season or an episode plays within its show.
            Some(Kind::Season) => {
                let show = item.parent_rating_key.and_then(uuid);
                let first = match start {
                    Some(start) => Some(start.to_owned()),
                    None => self
                        .children(item.rating_key)
                        .await?
                        .first()
                        .and_then(|episode| uuid(episode.rating_key))
                        .map(str::to_owned),
                };
                json!({ "sourceType": "SHOW", "sourceId": show, "startId": first })
            }
            Some(Kind::Episode) => {
                let show = item.grandparent_rating_key.and_then(uuid);
                json!({ "sourceType": "SHOW", "sourceId": show, "startId": source })
            }
            Some(Kind::Album) => json!({ "sourceType": "ALBUM", "sourceId": source, "startId": start }),
            Some(Kind::Track) => {
                let album = item.parent_rating_key.and_then(uuid);
                json!({ "sourceType": "ALBUM", "sourceId": album, "startId": source })
            }
            Some(Kind::Artist) if shuffle => json!({ "sourceType": "ARTIST", "sourceId": source }),
            Some(Kind::Artist) => {
                json!({ "sourceType": "ARTIST", "sourceId": source, "rankKind": "MOST_PLAYED" })
            }
            // A book or a podcast plays from the chosen chapter or episode
            // on; a chapter or an episode plays within it.
            Some(Kind::Book) => {
                // Without a chosen chapter the book goes on where the
                // user was; the server would start at the first.
                let start = match start {
                    Some(start) => Some(start.to_owned()),
                    None => self.resume_chapter(source).await,
                };
                json!({ "sourceType": "BOOK", "sourceId": source, "startId": start })
            }
            Some(Kind::Chapter) => {
                let book = item.parent_rating_key.and_then(uuid);
                json!({ "sourceType": "BOOK", "sourceId": book, "startId": source })
            }
            Some(Kind::Podcast) => {
                json!({ "sourceType": "PODCAST", "sourceId": source, "startId": start })
            }
            Some(Kind::PodcastEpisode) => {
                let podcast = item.parent_rating_key.and_then(uuid);
                json!({ "sourceType": "PODCAST", "sourceId": podcast, "startId": source })
            }
            Some(Kind::Playlist) => {
                json!({ "sourceType": "PLAYLIST", "sourceId": source, "startId": start })
            }
            _ => return Err(Error::NotFound(item.rating_key)),
        };
        input["shuffle"] = json!(shuffle);
        Ok(input)
    }

    /// The chapter of the book `uuid` the user was in; `None` for a book
    /// that was not begun or was heard to the end, or when the server
    /// does not tell.
    async fn resume_chapter(&self, uuid: &str) -> Option<String> {
        let answer: Value = self
            .query(queries::BOOK_RESUME, json!({ "id": uuid }))
            .await
            .ok()?;
        answer["bookById"]["resumeChapter"]["id"]
            .as_str()
            .map(str::to_owned)
    }

    /// Queue with everything in a library, which the server only plays in
    /// a random order.
    pub async fn create_section_play_queue(
        &self,
        section: &LibrarySection,
        _of: Option<ItemKind>,
        _sort: Option<&str>,
        _shuffle: bool,
    ) -> Result<PlayQueue> {
        let input = json!({ "sourceType": "LIBRARY", "sourceId": section.uuid, "shuffle": true });
        self.new_play_queue(input).await
    }

    /// A queue of the tracks of the artist `artist` in the order of
    /// `list`, the same as [`Self::artist_discover`] shows and going on
    /// past it, that starts at `track`.
    pub async fn create_artist_list_play_queue(
        &self,
        artist: ItemId,
        list: ArtistList,
        track: ItemId,
    ) -> Result<PlayQueue> {
        let (Some((Kind::Artist, artist)), Some((Kind::Track, start))) = (map::split(artist), map::split(track))
        else {
            return Err(Error::NotFound(track));
        };
        let rank = match list {
            ArtistList::MostPlayed => "MOST_PLAYED",
            ArtistList::RecentlyPlayed => "RECENTLY_PLAYED",
            ArtistList::HighestRated => "HIGHEST_RATED",
            ArtistList::RecentlyAdded => "RECENTLY_ADDED",
        };
        let input = json!({ "sourceType": "ARTIST", "sourceId": artist, "rankKind": rank, "startId": start });
        self.new_play_queue(input).await
    }

    pub(crate) async fn new_play_queue(&self, input: Value) -> Result<PlayQueue> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            create_play_queue: wire::PlayQueue,
        }
        let variables = json!({ "input": input });
        let answer: Answer = self.query(queries::CREATE_PLAY_QUEUE, variables).await?;
        let queue = self.play_queue(&answer.create_play_queue);
        locked(&self.inner.queues).insert(queue.id, QueueSource { input });
        Ok(queue)
    }

    pub(crate) fn play_queue(&self, queue: &wire::PlayQueue) -> PlayQueue {
        let context = self.context();
        // The entry of a queue is told to the server together with the
        // queue, so both go in its id.
        let entry_id = |entry: &str| ItemId::new(&format!("{}:{entry}", queue.id));
        let items = queue
            .play_queue_items
            .iter()
            .filter_map(|entry| {
                let mut item = context.entry(entry)?;
                item.play_queue_item_id = entry.id.as_deref().map(entry_id);
                Some(item)
            })
            .collect();
        PlayQueue {
            id: ItemId::new(&queue.id),
            selected_item_id: queue.current_item_id.as_deref().map(entry_id),
            shuffled: queue.shuffle,
            items,
        }
    }

    /// Fetches the current state of a queue, which grows while it plays.
    pub async fn refresh_play_queue(&self, id: ItemId) -> Result<PlayQueue> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            get_play_queue: Option<wire::PlayQueue>,
        }
        let variables = json!({ "id": id.as_str() });
        let answer: Answer = self.query(queries::GET_PLAY_QUEUE, variables).await?;
        Ok(self.play_queue(&answer.get_play_queue.ok_or(Error::NotFound(id))?))
    }

    /// Where the player of a queue last told it was in the entry it played,
    /// in milliseconds.
    pub async fn play_queue_progress(&self, id: ItemId) -> Result<u64> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Queue {
            progress_in_milliseconds: u64,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            get_play_queue: Option<Queue>,
        }
        let variables = json!({ "id": id.as_str() });
        let answer: Answer = self.query(queries::PLAY_QUEUE_PROGRESS, variables).await?;
        Ok(answer.get_play_queue.ok_or(Error::NotFound(id))?.progress_in_milliseconds)
    }

    /// Adds `item` to a queue: after the entry `after`, or at the end.
    /// What holds several, an album or a show, is added whole and in its
    /// order.
    pub async fn add_to_play_queue(
        &self,
        id: ItemId,
        item: &Item,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            add_play_queue_item: wire::PlayQueue,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Album {
            add_play_queue_album: wire::PlayQueue,
        }
        // An entry is named `<queue>:<entry>`.
        let after = after.and_then(|entry| {
            entry
                .as_str()
                .split_once(':')
                .map(|(_, entry)| entry.to_owned())
        });
        if let (Some((Kind::Album, album)), None) = (map::split(item.rating_key), &after) {
            let variables = json!({ "queue": id.as_str(), "album": album });
            let answer: Album = self.query(queries::ADD_PLAY_QUEUE_ALBUM, variables).await?;
            return Ok(self.play_queue(&answer.add_play_queue_album));
        }
        let mut playable = self.playable(item.rating_key).await?;
        // Each goes right after the same entry, so the last is added first.
        if after.is_some() {
            playable.reverse();
        }
        let mut queue = None;
        for (media_type, uuid) in playable {
            let variables = json!({
                "queue": id.as_str(),
                "type": media_type,
                "id": uuid,
                "after": after,
            });
            let answer: Answer = self.query(queries::ADD_PLAY_QUEUE_ITEM, variables).await?;
            queue = Some(answer.add_play_queue_item);
        }
        let queue = queue.ok_or(Error::NotFound(item.rating_key))?;
        Ok(self.play_queue(&queue))
    }

    /// Puts the entry `entry` of a queue right after the entry `after`, or
    /// in front of all without one.
    pub async fn move_in_play_queue(
        &self,
        id: ItemId,
        entry: ItemId,
        after: Option<ItemId>,
    ) -> Result<PlayQueue> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            move_play_queue_item: wire::PlayQueue,
        }
        let variables = json!({
            "queue": id.as_str(),
            "entry": entry_of(entry),
            "after": after.map(entry_of),
        });
        let answer: Answer = self.query(queries::MOVE_PLAY_QUEUE_ITEM, variables).await?;
        Ok(self.play_queue(&answer.move_play_queue_item))
    }

    /// Makes a playlist called `name` with `item` as the first in it. A
    /// playlist is of one library: the one the item is in.
    pub async fn create_playlist(&self, name: &str, item: &Item) -> Result<ItemId> {
        #[derive(Deserialize)]
        struct Libraries {
            #[serde(default)]
            libraries: Vec<wire::Library>,
        }
        #[derive(Deserialize)]
        struct Made {
            id: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            create_playlist: Made,
        }
        let wanted = match item.kind {
            ItemKind::Movie => "MOVIE",
            ItemKind::Episode => "SHOW",
            ItemKind::Track => "MUSIC",
            _ => return Err(Error::NotFound(item.rating_key)),
        };
        let answer: Libraries = self.query(queries::LIBRARIES, json!({})).await?;
        let mut failed = Error::NotFound(item.rating_key);
        // The item does not tell its library; the server refuses it for a
        // playlist of another one.
        for library in answer.libraries.iter().filter(|library| library.kind == wanted) {
            let input = json!({ "input": { "name": name, "libraryId": library.id, "type": "MANUAL" } });
            let made: Answer = self.query(queries::CREATE_PLAYLIST, input).await?;
            let playlist = map::id(Kind::Playlist, &made.create_playlist.id);
            match self.add_to_playlist(playlist, item).await {
                Ok(()) => return Ok(playlist),
                Err(err) => {
                    failed = err;
                    self.delete_playlist(playlist).await?;
                }
            }
        }
        Err(failed)
    }

    pub async fn delete_playlist(&self, playlist: ItemId) -> Result<()> {
        let _: Value = self.query(queries::DELETE_PLAYLIST, by_id(playlist)?).await?;
        self.playlist_changed().await;
        Ok(())
    }

    /// Gives a playlist another name. Only one the user fills by hand: the
    /// rule of one that fills itself is not ours to send back.
    pub async fn rename_playlist(&self, playlist: ItemId, name: &str) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Brief {
            #[serde(rename = "type")]
            kind: String,
            library_id: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            playlist_by_id: Option<Brief>,
        }
        let (_, uuid) = map::split(playlist).ok_or(Error::NotFound(playlist))?;
        let answer: Answer = self.query(queries::PLAYLIST_BRIEF, json!({ "id": uuid })).await?;
        let brief = answer.playlist_by_id.ok_or(Error::NotFound(playlist))?;
        let mut input = json!({ "name": name, "libraryId": brief.library_id, "type": brief.kind });
        if brief.kind != "MANUAL" {
            // One that fills itself keeps its rules and its order.
            let kept = self.playlist(playlist).await?;
            input["filterKind"] = json!(kept.filter_kind);
            input["filter"] = kept.filter.map(filter_input).unwrap_or(Value::Null);
            input["sorting"] = json!(kept.sorting);
            input["sortingOrder"] = json!(kept.sorting_order);
        }
        let _: Value = self
            .query(queries::UPDATE_PLAYLIST, json!({ "id": uuid, "input": input }))
            .await?;
        self.playlist_changed().await;
        Ok(())
    }

    /// Puts the entry `entry` of a playlist right after the entry `after`,
    /// or first when there is none.
    pub async fn move_in_playlist(&self, playlist: ItemId, entry: ItemId, after: Option<ItemId>) -> Result<()> {
        let (_, uuid) = map::split(playlist).ok_or(Error::NotFound(playlist))?;
        let variables = json!({
            "playlist": uuid,
            "entry": entry.as_str(),
            "after": after.map(|after| after.as_str().to_owned()),
        });
        let _: Value = self.query(queries::MOVE_PLAYLIST_ITEM, variables).await?;
        self.playlist_changed().await;
        Ok(())
    }

    /// Takes the entry `entry` (see [`Item::playlist_item_id`]) out of a
    /// playlist.
    pub async fn remove_from_playlist(&self, playlist: ItemId, entry: ItemId) -> Result<()> {
        let (_, uuid) = map::split(playlist).ok_or(Error::NotFound(playlist))?;
        let variables = json!({ "playlist": uuid, "entry": entry.as_str() });
        let _: Value = self.query(queries::REMOVE_PLAYLIST_ITEM, variables).await?;
        self.playlist_changed().await;
        Ok(())
    }

    /// Adds `item` to the end of a playlist.
    pub async fn add_to_playlist(&self, playlist: ItemId, item: &Item) -> Result<()> {
        let uuid = |id: ItemId| {
            map::split(id)
                .map(|(_, uuid)| uuid.to_owned())
                .ok_or(Error::NotFound(id))
        };
        let variables = json!({ "playlist": uuid(playlist)?, "id": uuid(item.rating_key)? });
        let _: Value = self.query(queries::ADD_PLAYLIST_ITEM, variables).await?;
        self.playlist_changed().await;
        Ok(())
    }

    /// The server cannot reorder a queue, so this makes a new one of the
    /// same source, starting at what is playing.
    pub async fn shuffle_play_queue(&self, id: ItemId, shuffle: bool) -> Result<PlayQueue> {
        let source = locked(&self.inner.queues).get(&id).cloned();
        let Some(source) = source else {
            return Err(Error::NotFound(id));
        };
        let current = self.refresh_play_queue(id).await?;
        let playing = current
            .selected_index()
            .and_then(|index| current.items.get(index))
            .and_then(|item| map::split(item.rating_key))
            .map(|(_, uuid)| uuid);
        let mut input = source.input;
        input["shuffle"] = json!(shuffle);
        // A movie is its own queue, and a library only plays shuffled.
        match input["sourceType"].as_str() {
            Some("MOVIE") => {}
            Some("LIBRARY") => input["shuffle"] = json!(true),
            _ => input["startId"] = json!(playing),
        }
        self.new_play_queue(input).await
    }
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn by_id(id: ItemId) -> Result<Value> {
    let (_, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
    Ok(json!({ "id": uuid }))
}

/// The variables of a paged, sorted list. `sort` is `<key>:<asc|desc>` with
/// the keys of [`IsterServer::section_sorts`].
/// The rules of a playlist as the server gave them, as it takes them: the
/// same, less what it adds to tell what kind of thing each part is.
/// What the server is told to make or change a playlist by rules.
fn smart_input(wanted: &SmartPlaylist) -> Result<Value> {
    let (kind, library) = map::split(wanted.section).ok_or(Error::NotFound(wanted.section))?;
    let holds = match kind {
        Kind::Movie => "MOVIE",
        Kind::Show => "EPISODE",
        Kind::Artist => "TRACK",
        _ => return Err(Error::NotFound(wanted.section)),
    };
    let conditions: Vec<Value> = wanted
        .rules
        .iter()
        .map(|rule| json!({ "field": rule.field, "operator": rule.operator, "value": rule.value }))
        .collect();
    let sorted = paging(None, 0, 1, wanted.sort.as_deref());
    Ok(json!({
        "name": wanted.name,
        "libraryId": library,
        "type": "SMART",
        "filterKind": holds,
        "filter": {
            "match": if wanted.any { "ANY" } else { "ALL" },
            "conditions": conditions,
            "limit": wanted.limit,
        },
        "sorting": sorted["sorting"],
        "sortingOrder": sorted["order"],
    }))
}

/// The rules of a playlist as the server tells them, where they are a
/// plain list.
fn smart_of(playlist: &wire::Playlist) -> Option<SmartPlaylist> {
    let filter = playlist.filter.as_ref()?;
    let kind = match playlist.filter_kind.as_deref()? {
        "MOVIE" => Kind::Movie,
        "EPISODE" => Kind::Show,
        "TRACK" => Kind::Artist,
        _ => return None,
    };
    if filter["groups"].as_array().is_some_and(|groups| !groups.is_empty()) {
        return None;
    }
    let rules = filter["conditions"]
        .as_array()?
        .iter()
        .map(|condition| {
            Some(girens_model::model::SmartRule {
                field: condition["field"].as_str()?.to_owned(),
                operator: condition["operator"].as_str()?.to_owned(),
                value: condition["value"].as_str().map(str::to_owned),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let key = match playlist.sorting.as_deref() {
        Some("DATE_CREATED") => "addedAt",
        Some("RELEASE_YEAR") => "year",
        _ => "titleSort",
    };
    let direction = if playlist.sorting_order.as_deref() == Some("DESCENDING") {
        "desc"
    } else {
        "asc"
    };
    Some(SmartPlaylist {
        name: playlist.name.clone(),
        section: map::id(kind, playlist.library_id.as_deref()?),
        any: filter["match"].as_str() == Some("ANY"),
        rules,
        limit: filter["limit"].as_u64().map(|limit| limit as u32),
        sort: Some(format!("{key}:{direction}")),
    })
}

#[cfg(test)]
mod smart {
    use super::*;

    fn playlist(filter: Value) -> wire::Playlist {
        serde_json::from_value(json!({
            "id": "p", "name": "Fresh", "type": "SMART", "libraryType": "MOVIE",
            "libraryId": "lib", "filterKind": "MOVIE", "filter": filter,
            "sorting": "DATE_CREATED", "sortingOrder": "DESCENDING",
        }))
        .unwrap()
    }

    #[test]
    fn plain_rules_come_back_as_they_were_given() {
        let read = smart_of(&playlist(json!({
            "match": "ANY", "limit": 25,
            "conditions": [{ "field": "GENRE", "operator": "CONTAINS", "value": "Drama" }],
        })))
        .unwrap();
        assert!(read.any);
        assert_eq!(read.limit, Some(25));
        assert_eq!(read.sort.as_deref(), Some("addedAt:desc"));
        assert_eq!(read.rules[0].field, "GENRE");
        // And go to the server the same way.
        let input = smart_input(&read).unwrap();
        assert_eq!(input["filter"]["match"], "ANY");
        assert_eq!(input["sorting"], "DATE_CREATED");
        assert_eq!(input["sortingOrder"], "DESCENDING");
    }

    #[test]
    fn rules_within_rules_are_left_to_the_server() {
        let nested = json!({ "match": "ALL", "conditions": [], "groups": [{ "match": "ANY" }] });
        assert!(smart_of(&playlist(nested)).is_none());
    }
}

/// An order of the server as Girens writes one: `<key>:<asc|desc>`.
pub(crate) fn sort_of(sorting: Option<&str>, order: Option<&str>) -> String {
    let key = match sorting {
        Some("DATE_CREATED") => "addedAt",
        Some("RELEASE_YEAR") => "originallyAvailableAt",
        _ => "titleSort",
    };
    let direction = if order == Some("DESCENDING") { "desc" } else { "asc" };
    format!("{key}:{direction}")
}

/// The sorting and its direction as the server names them, of an order
/// as Girens writes one.
pub(crate) fn sorting_of(sort: Option<&str>) -> (Value, Value) {
    let sorted = paging(None, 0, 1, sort);
    (sorted["sorting"].clone(), sorted["order"].clone())
}

fn filter_input(mut filter: Value) -> Value {
    fn clean(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                fields.remove("__typename");
                fields.values_mut().for_each(clean);
            }
            Value::Array(values) => values.iter_mut().for_each(clean),
            _ => {}
        }
    }
    clean(&mut filter);
    filter
}

fn paging(library: Option<&str>, offset: u32, size: u32, sort: Option<&str>) -> Value {
    let size = size.clamp(1, 200);
    let (key, direction) = sort
        .and_then(|sort| sort.split_once(':'))
        .unwrap_or(("titleSort", "asc"));
    let sorting = match key {
        "addedAt" => "DATE_CREATED",
        "originallyAvailableAt" | "year" => "RELEASE_YEAR",
        _ => "NAME",
    };
    let order = if direction == "desc" {
        "DESCENDING"
    } else {
        "ASCENDING"
    };
    json!({
        "library": library,
        "page": offset / size,
        "size": size,
        "sorting": sorting,
        "order": order,
    })
}

fn page<T>(answer: Option<wire::Page<T>>, offset: u32, item: impl Fn(&T) -> Item) -> Page<Item> {
    match answer {
        Some(answer) => Page {
            items: answer.content.iter().map(item).collect(),
            offset,
            total: answer.total_elements,
        },
        None => Page {
            items: Vec::new(),
            offset,
            total: 0,
        },
    }
}

/// A page of a list the server only gives whole.
fn slice(items: &[Item], offset: u32, size: u32) -> Page<Item> {
    let total = items.len() as u32;
    Page {
        items: items
            .iter()
            .skip(offset as usize)
            .take(size as usize)
            .cloned()
            .collect(),
        offset,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_names_the_server() {
        assert_eq!(
            machine_identifier("https://Media.Example.org/api/"),
            "ister_media.example.org_api"
        );
        assert_eq!(machine_identifier("http://localhost:8080"), "ister_localhost_8080");
    }

    #[test]
    fn sorting_is_told_as_the_server_names_it() {
        let variables = paging(Some("lib"), 100, 50, Some("addedAt:desc"));
        assert_eq!(variables["page"], 2);
        assert_eq!(variables["sorting"], "DATE_CREATED");
        assert_eq!(variables["order"], "DESCENDING");
        let variables = paging(None, 0, 500, None);
        assert_eq!(variables["size"], 200);
        assert_eq!(variables["sorting"], "NAME");
        assert_eq!(variables["order"], "ASCENDING");
    }
}
