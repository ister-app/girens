//! Media playback with mpv.
//!
//! Everything runs on the main thread: mpv wakes
//! the main loop when it has events, and what happens when a file ends is
//! decided by an explicit [`EndAction`] instead of a set of flags.

/// The sizes a server can be asked to convert video to: what each is
/// called, and what `transcode-media-to-resolution` holds for it. The same
/// in every application.
pub const TRANSCODE_RESOLUTIONS: [(&str, &str); 5] = [
    ("2160p", "3840x2160"),
    ("1080p", "1920x1080"),
    ("720p", "1280x720"),
    ("480p", "854x480"),
    ("240p", "427x240"),
];

#[cfg(not(target_arch = "wasm32"))]
pub mod cast;
#[cfg(any(page_player, chosen_player))]
pub mod engine;
#[cfg(chosen_player)]
mod motor;
mod reporting;
mod streams;
pub use streams::{file_title, stream_title};

use girens_ister::remote::Repeat;
use girens_model::plays::{Plays, Step};
use girens_model::ItemId;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
#[cfg(not(page_player))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use girens_model::time::{Duration, Instant};

use girens_model::model::{Item, ItemKind, LibrarySection, Segment, SegmentKind, StreamKind};
use girens_model::subtitles::{Cue, PictureSubtitles};
use girens_model::{ArtistList, PlayQueue, PlaybackState};
#[cfg(not(page_player))]
use libmpv2::events::{Event as MpvEvent, PropertyData};
#[cfg(not(page_player))]
use libmpv2::Format;
#[cfg(not(any(page_player, chosen_player)))]
use libmpv2::{Mpv, SetData};

#[cfg(page_player)]
use engine::{Mpv, SetData};
#[cfg(chosen_player)]
use motor::{Mpv, SetData};

/// mpv itself, as it is handed to what draws its video; where the
/// interface plays there is none.
#[cfg(not(page_player))]
pub type MadeMpv = libmpv2::Mpv;
#[cfg(page_player)]
pub type MadeMpv = Mpv;
// The list a copy of a stream starts at; a browser keeps no copies.
#[cfg(not(target_arch = "wasm32"))]
use girens_ister::download::MASTER;
#[cfg(target_arch = "wasm32")]
const MASTER: &str = "master.m3u8";

use crate::backend::{Opened, QueueEdit, StreamOptions};
use crate::host::{self, Settings};
use crate::session::Session;
use crate::{runtime, task};

/// Seconds between position updates sent to the UI and to the server.
const UI_INTERVAL: f64 = 0.5;
const TIMELINE_INTERVAL: f64 = 5.0;
const PING_INTERVAL: u32 = 30;
/// Has FFmpeg connect again when a stream breaks off, instead of ending
/// playback as if the file were over.
const RECONNECT: &str =
    "reconnect=1,reconnect_streamed=1,reconnect_on_network_error=1,reconnect_delay_max=30";
/// Seconds an intro plays before it is skipped for a user who wants that.
const AUTO_SKIP_DELAY: f64 = 5.0;
/// A file has to go on for this long after an episode, in seconds, for the
/// episode to be taken as a part of it.
const SLICE_MARGIN: f64 = 2.0;
/// How far, in seconds, from where it was told to start what plays may be
/// when it is ready, and still count as having started there.
const START_SLACK: f64 = 1.0;

/// Where playback of an item starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartMode {
    /// Ask the user when the item was partly watched.
    Ask,
    /// Where the user left off; the beginning for something new.
    Resume,
    Beginning,
    /// At this position in milliseconds.
    At(u64),
}

/// The queue for the item `key`, with what it is made of and the item.
async fn item_queue(
    server: &crate::backend::Server,
    key: ItemId,
    shuffle: bool,
    known: Option<Item>,
) -> girens_model::Result<(PlayQueue, Option<ItemId>, Option<Item>)> {
    let item = match known {
        Some(item) => item,
        None => server.item(key).await?,
    };
    // A track plays within its album, so that the rest of the album
    // follows.
    match (item.kind, item.parent_rating_key) {
        (ItemKind::Track, Some(album)) => {
            let album = server.item(album).await?;
            server
                .create_play_queue(&album, Some(&item), shuffle)
                .await
                .map(|queue| (queue, Some(album.rating_key), Some(item)))
        }
        _ => server
            .create_play_queue(&item, None, shuffle)
            .await
            .map(|queue| (queue, Some(key), Some(item))),
    }
}

/// What to play.
#[derive(Debug, Clone)]
pub enum PlayTarget {
    /// Any item, by rating key.
    Item(ItemId),
    /// A playlist, starting at one of its items; both by rating key.
    PlaylistItem { playlist: ItemId, item: ItemId },
    /// A whole library in the given sort order, by the items of the kind
    /// `of` when it is browsed by those.
    Section {
        section: LibrarySection,
        of: Option<ItemKind>,
        sort: Option<String>,
    },
    /// One of the lists of tracks of an artist, starting at one of them;
    /// artist and track by rating key.
    ArtistList {
        artist: ItemId,
        list: ArtistList,
        track: ItemId,
    },
}

#[derive(Debug, Clone)]
pub enum Event {
    /// A receiver was chosen to play on, or let go of: see
    /// [`Player::on_receiver`].
    ReceiverChanged,
    /// Something was asked for that takes the server a moment: `true` from
    /// the click until there is something else to show for it.
    Busy(bool),
    /// This item is being opened; [`Event::Started`] follows once it plays,
    /// [`Event::Stopped`] when it does not come to that.
    Loading(Box<Item>),
    /// The item was partly watched; answer with [`Player::start_current`].
    /// Until then nothing of it is loaded.
    AskResume(Box<Item>),
    /// Playback of an item began. `video` tells whether there is a picture.
    Started {
        item: Box<Item>,
        video: bool,
    },
    Paused(bool),
    /// Position in milliseconds.
    Position(u64),
    /// The play queue or the position in it changed.
    QueueChanged,
    /// Playback entered the intro or the credits, or left them.
    Segment(Option<SegmentKind>),
    /// Another audio or subtitle stream of the loaded item was chosen.
    StreamsChanged,
    /// The subtitles to draw over the video changed; `None` when there
    /// are none to draw.
    Subtitles(Option<SubtitlePictures>),
    /// Whether the item that is playing starts over when it ends.
    RepeatChanged(bool),
    /// The playback speed, 1.0 being the normal one.
    SpeedChanged(f64),
    /// Whether this player plays along with another one, which then
    /// decides what plays and where it is.
    Following(bool),
    /// Whether the sound goes to the receiver as it is in the file. The
    /// volume is the receiver's then; the one here changes nothing.
    PassedThrough(bool),
    /// Nothing is playing any more.
    Stopped,
}

/// Subtitles that are pictures, as they are on screen at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct SubtitlePictures {
    /// The size of the frame the cues are placed on.
    pub canvas: (f32, f32),
    /// Width over height of the video as it is shown, which need not be
    /// that of the canvas (a DVD has pixels that are not square).
    pub aspect: f64,
    /// Each picture with where to get the sheet it is cut out of.
    pub cues: Vec<(String, Cue)>,
}

/// What the buttons of a player do, and a remote control with them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transport {
    Play,
    Pause,
    Next,
    Previous,
    /// To this position in milliseconds.
    Seek(u64),
    /// To this entry of the queue.
    Index(usize),
}

/// What to do when mpv reports that the current file ended.
#[derive(Debug, Clone, Copy, PartialEq)]
enum EndAction {
    /// It ended by itself: continue with the next item of the queue.
    Advance,
    Stop,
    Previous,
    Index(usize),
    /// Play the same item again from this position (milliseconds), e.g. after
    /// choosing another audio track of a transcoded stream.
    Restart(u64),
    /// Something else was requested while this was still playing.
    Replace(StartMode),
}

/// Whether two entries are of different queues of a server that names an
/// entry `<queue>:<entry>`, as Ister does. Entries that do not tell are
/// taken to be of one queue.
fn another_queue(before: Option<ItemId>, after: Option<ItemId>) -> bool {
    let queue = |entry: &ItemId| entry.as_str().split_once(':').map(|(queue, _)| queue.to_owned());
    match (before.as_ref().and_then(queue), after.as_ref().and_then(queue)) {
        (Some(before), Some(after)) => before != after,
        _ => false,
    }
}

/// Which queue entry to start, and how, after the entry at `index` of a
/// queue of `length` ended with `action`. `None` means playback is over.
fn next_after(
    action: EndAction,
    index: usize,
    length: usize,
    failed: bool,
    repeat_all: bool,
) -> Option<(usize, StartMode)> {
    match action {
        // Do not run through the whole queue when files fail to open.
        EndAction::Advance if failed => None,
        // A queue that repeats starts over after its last entry.
        EndAction::Advance if repeat_all && length > 0 && index + 1 >= length => {
            Some((0, StartMode::Beginning))
        }
        EndAction::Advance => (index + 1 < length).then_some((index + 1, StartMode::Ask)),
        EndAction::Previous => index.checked_sub(1).map(|index| (index, StartMode::Ask)),
        EndAction::Index(index) => (index < length).then_some((index, StartMode::Ask)),
        EndAction::Restart(position) => Some((index, StartMode::At(position))),
        EndAction::Replace(mode) => (index < length).then_some((index, mode)),
        EndAction::Stop => None,
    }
}

struct Playing {
    /// The entry of the play queue.
    item: Item,
    /// What is actually loaded: `item`, or the music video of a track.
    loading: Item,
    /// Transcode session; `None` for direct play.
    session: Option<String>,
    /// Seconds into the item, which is what the user sees.
    position: f64,
    /// When mpv told that position.
    position_at: Instant,
    /// Whether the server is told how far this is; not for what plays
    /// along with another player, which tells it for both.
    reports: bool,
    /// Where the item starts in the file mpv plays, in seconds.
    base: f64,
    /// The intro or credits playback is in.
    segment: Option<Segment>,
    /// Whether the intro was skipped for the user already.
    intro_skipped: bool,
    /// The subtitles the player draws itself, of the stream with this id.
    pictures: Option<(ItemId, Rc<PictureSubtitles>)>,
    /// Those on screen now.
    shown: Vec<Cue>,
    last_ui_update: f64,
    last_timeline_update: f64,
    paused: bool,
    started: bool,
    pending_seek: Option<f64>,
    /// Where it was to start, in seconds into the file: for the other
    /// player to start at, when this one cannot, or for this one to start
    /// at again with the converted stream.
    #[cfg(any(page_player, chosen_player))]
    from: f64,
    /// What to do to it when the player cannot start it the way it was
    /// given; none when there is nothing left to try.
    #[cfg(any(page_player, chosen_player))]
    next_step: Option<Step>,
    tracks_applied: bool,
    queue_refreshed: bool,
    end_action: EndAction,
}

/// What was taken out of a queue, and where it was.
struct Removed {
    queue: ItemId,
    item: Item,
    index: usize,
}

#[derive(Default)]
struct State {
    /// The file the user chose for an item that comes in several, by the
    /// item.
    version: std::collections::HashMap<ItemId, ItemId>,
    queue: Option<PlayQueue>,
    index: usize,
    /// Counts the changes the user made to the queue, so that what the
    /// server made of an older one does not undo a newer one on show.
    edits: u64,
    /// How many of those changes the server has not answered yet.
    editing: u32,
    /// Counts how often the queue was told anew or asked for again, so
    /// that an answer that was overtaken is not taken for the newest.
    told: u64,
    /// What was last taken out of the queue, to put back.
    removed: Option<Removed>,
    current: Option<Playing>,
    /// Incremented for every start, so that a slow start that was overtaken
    /// by a newer one can notice and give up.
    generation: u64,
    /// What the player of the interface could not start, where there is
    /// mpv to play it instead.
    #[cfg(chosen_player)]
    page_failed: Option<ItemId>,
    /// What the player of the interface could not start the way it was
    /// given, and what is done to it for the next try. What is known of a
    /// file does not tell all a player has to know to play it.
    #[cfg(any(page_player, chosen_player))]
    failed_at: Option<(ItemId, Step)>,
    /// Incremented for every request to play something, so that the answer
    /// to an older one is dropped when the user chose something else since.
    request: u64,
    /// The page of a video shows that it loads, while nothing was loaded
    /// yet: when it does not come to that, the page is told to close.
    ahead: bool,
    /// The item the user asked for, as fetched for making its queue, so
    /// that loading it does not fetch it again.
    preloaded: Option<Item>,
    prefer_music_clips: bool,
    repeat: bool,
    /// Whether the queue starts over after its last entry.
    repeat_all: bool,
    speed: f64,
    muted: bool,
    /// The formats mpv was last told to hand to the output as they are.
    passthrough: String,
    /// Whether the sound now goes out as it is in the file.
    passed_through: bool,
    /// Whether this player plays along with another one.
    following: bool,
    /// What the speed is multiplied by to get in step with that one.
    steer: f64,
}

impl State {
    /// Whether sound that is passed on would come out right: a receiver
    /// cannot be muted from here, nor play faster or slower.
    fn may_pass_through(&self) -> bool {
        !self.muted && !self.following && self.effective_speed() == 1.0
    }

    /// The speed mpv plays at: what the user chose, or the normal one
    /// while playing along, and what gets that in step.
    fn effective_speed(&self) -> f64 {
        let chosen = if self.following { 1.0 } else { self.speed };
        chosen * self.steer
    }
}

struct Inner {
    /// Created when something is played for the first time, so that only
    /// browsing does not cost mpv's memory and threads.
    mpv: OnceCell<Arc<Mpv>>,
    /// Called with the new mpv core, before it opens its first file; the
    /// video page connects its renderer here.
    on_mpv_created: RefCell<Option<Box<dyn Fn(Arc<MadeMpv>)>>>,
    /// Called with the codec the output did not take as it is.
    on_passthrough_refused: RefCell<Option<Rc<dyn Fn(&str)>>>,
    /// The receiver that plays in place of this device, when one was chosen.
    #[cfg(not(target_arch = "wasm32"))]
    receiver: RefCell<Option<cast::CastPage>>,
    /// The choice of a receiver changed, and what plays next has yet to go
    /// to the one that plays from here on.
    #[cfg(not(target_arch = "wasm32"))]
    receiver_changed: Cell<bool>,
    /// What the player that played last says it plays.
    #[cfg(chosen_player)]
    told: RefCell<Plays>,
    /// What starts next stays paused: it was, where it played before.
    stay_paused: Cell<bool>,
    /// What starts next is not told to the server until it plays: it is
    /// only laid ready.
    quiet_start: Cell<bool>,
    /// The `--deinterlace` option, applied when mpv is created.
    deinterlace: RefCell<Option<String>>,
    settings: Rc<dyn Settings>,
    state: RefCell<State>,
    /// Whether [`Event::Busy`] was last sent as `true`.
    busy: Cell<bool>,
    /// Takes what the buttons ask while playing along, to ask it of the
    /// player that leads. `false` when it could not be asked.
    forward: RefCell<Option<Rc<dyn Fn(Transport) -> bool>>>,
    listeners: RefCell<Vec<Rc<dyn Fn(&Event)>>>,
}

/// What pages show of the playback: which row to mark and which play button
/// is a pause button for the time being.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct NowPlaying {
    /// Rating key of the item that is playing.
    item: Option<ItemId>,
    /// Rating key of the album, artist or playlist the queue was made of.
    source: Option<ItemId>,
    paused: bool,
}

thread_local! {
    /// What is playing, and who wants to know when it changes.
    static NOW_PLAYING: std::cell::Cell<NowPlaying> = const {
        std::cell::Cell::new(NowPlaying { item: None, source: None, paused: false })
    };
    static NOW_PLAYING_LISTENERS: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Rating key of the item that is playing, for lists that mark it.
pub fn now_playing() -> Option<ItemId> {
    NOW_PLAYING.get().item
}

/// Whether what is playing is paused.
pub fn now_paused() -> bool {
    NOW_PLAYING.get().paused
}

/// Rating key of the album, artist or playlist that is playing: what the
/// user asked for, of which [`now_playing`] is one item.
pub fn playing_source() -> Option<ItemId> {
    let playing = NOW_PLAYING.get();
    playing.item.and(playing.source)
}

/// Whether something plays that more can be queued after.
pub fn can_enqueue() -> bool {
    PLAYER
        .with_borrow(Weak::upgrade)
        .is_some_and(|inner| inner.server_queue().is_some())
}

/// Calls `listener` whenever another item starts, or playback pauses, goes
/// on or stops.
pub fn connect_now_playing(listener: impl Fn() + 'static) {
    NOW_PLAYING_LISTENERS.with_borrow_mut(|listeners| listeners.push(Box::new(listener)));
}

fn update_now_playing(change: impl FnOnce(&mut NowPlaying)) {
    let mut playing = NOW_PLAYING.get();
    change(&mut playing);
    if NOW_PLAYING.replace(playing) != playing {
        NOW_PLAYING_LISTENERS.with_borrow(|listeners| {
            for listener in listeners {
                listener();
            }
        });
    }
}

thread_local! {
    /// mpv's wakeup callback runs on an mpv thread and cannot carry a
    /// reference to the (main-thread only) player, so it looks it up here.
    static PLAYER: RefCell<Weak<Inner>> = const { RefCell::new(Weak::new()) };
}

#[derive(Clone)]
pub struct Player {
    inner: Rc<Inner>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        let settings = host::settings();
        let inner = Rc::new(Inner {
            mpv: OnceCell::new(),
            on_mpv_created: RefCell::default(),
            on_passthrough_refused: RefCell::default(),
            #[cfg(not(target_arch = "wasm32"))]
            receiver: RefCell::default(),
            #[cfg(chosen_player)]
            told: RefCell::default(),
            #[cfg(not(target_arch = "wasm32"))]
            receiver_changed: Cell::new(false),
            stay_paused: Cell::new(false),
            quiet_start: Cell::new(false),
            deinterlace: RefCell::default(),
            state: RefCell::new(State {
                prefer_music_clips: settings.boolean("prefer-music-clips"),
                speed: 1.0,
                steer: 1.0,
                ..State::default()
            }),
            settings,
            busy: Cell::new(false),
            forward: RefCell::default(),
            listeners: RefCell::default(),
        });
        PLAYER.set(Rc::downgrade(&inner));

        let weak = Rc::downgrade(&inner);
        inner.settings.connect_changed(Box::new(move |key| {
            let Some(inner) = weak.upgrade() else { return };
            match key {
                "volume-level" => inner.apply_volume(),
                "audio-passthrough" => inner.apply_passthrough(),
                "prefer-music-clips" => {
                    let prefer = inner.settings.boolean(key);
                    inner.state.borrow_mut().prefer_music_clips = prefer;
                }
                _ => {}
            }
        }));

        let weak = Rc::downgrade(&inner);
        task::every(Duration::from_secs(PING_INTERVAL.into()), move || {
            match weak.upgrade() {
                Some(inner) => {
                    inner.ping_session();
                    inner.report_when_paused();
                    task::ControlFlow::Continue
                }
                None => task::ControlFlow::Break,
            }
        });

        Self { inner }
    }

    /// Registers what connects a video surface to mpv. It is called once,
    /// when mpv is created for the first playback.
    pub fn connect_mpv_created(&self, callback: impl Fn(Arc<MadeMpv>) + 'static) {
        self.inner.on_mpv_created.replace(Some(Box::new(callback)));
    }

    /// Registers what hears that the output did not take the sound as it
    /// is, with the codec as mpv names it. The sound is decoded from then
    /// on; [`Self::retry_passthrough`] has it tried again, once the output
    /// was set up for it.
    pub fn connect_passthrough_refused(&self, callback: impl Fn(&str) + 'static) {
        self.inner
            .on_passthrough_refused
            .replace(Some(Rc::new(callback)));
    }

    /// Offers the output every format again, also what it refused before.
    pub fn retry_passthrough(&self) {
        self.inner.apply_passthrough();
    }

    /// Registers a callback for everything the player reports.
    pub fn connect(&self, listener: impl Fn(&Event) + 'static) {
        self.inner.listeners.borrow_mut().push(Rc::new(listener));
    }

    // What is playing

    /// The queue entry that is playing, if any.
    pub fn current_item(&self) -> Option<Item> {
        let state = self.inner.state.borrow();
        state.current.as_ref().map(|playing| playing.item.clone())
    }

    /// The loaded item with its audio and subtitle streams.
    pub fn loaded_item(&self) -> Option<Item> {
        let state = self.inner.state.borrow();
        state
            .current
            .as_ref()
            .map(|playing| playing.loading.clone())
    }

    pub fn queue_items(&self) -> Vec<Item> {
        let state = self.inner.state.borrow();
        state
            .queue
            .as_ref()
            .map(|queue| queue.items.clone())
            .unwrap_or_default()
    }

    pub fn queue_index(&self) -> usize {
        self.inner.state.borrow().index
    }

    pub fn is_shuffled(&self) -> bool {
        let state = self.inner.state.borrow();
        state.queue.as_ref().is_some_and(|queue| queue.shuffled)
    }

    pub fn has_next(&self) -> bool {
        let state = self.inner.state.borrow();
        state
            .queue
            .as_ref()
            .is_some_and(|queue| state.index + 1 < queue.items.len())
    }

    pub fn has_previous(&self) -> bool {
        self.inner.state.borrow().index > 0
    }

    /// Tells that the interface shows the page of what [`Player::play`] is
    /// asked to start next, as loading: it hears [`Event::Stopped`] when
    /// that does not start after all.
    pub fn shows_page(&self) {
        let mut state = self.inner.state.borrow_mut();
        if state.current.is_none() {
            state.ahead = true;
        }
    }

    pub fn is_playing(&self) -> bool {
        self.inner.state.borrow().current.is_some()
    }

    pub fn is_paused(&self) -> bool {
        let state = self.inner.state.borrow();
        state.current.as_ref().is_some_and(|playing| playing.paused)
    }

    /// Position in milliseconds.
    pub fn position(&self) -> u64 {
        let state = self.inner.state.borrow();
        state
            .current
            .as_ref()
            .map(|playing| (playing.position * 1000.0) as u64)
            .unwrap_or(0)
    }

    // Starting playback

    /// Builds a play queue for `target` on the server and starts it.
    pub fn play(&self, target: PlayTarget, shuffle: bool, mode: StartMode) {
        let inner = self.inner.clone();
        let Some(server) = Session::current().server() else {
            return;
        };
        // Choosing something is the end of playing along.
        inner.set_following(false);
        let request = {
            let mut state = inner.state.borrow_mut();
            state.request += 1;
            state.request
        };
        // Making the queue takes a few requests; the user sees at once that
        // the click was taken.
        inner.set_busy(true);
        task::spawn_local(async move {
            // What the item is comes first: a video then has its page while
            // its queue is made.
            let known = match &target {
                PlayTarget::Item(key) => {
                    let (server, key) = (server.clone(), *key);
                    runtime::run(async move { server.item(key).await }).await.ok()
                }
                _ => None,
            };
            if let Some(item) = &known {
                if inner.state.borrow().request == request {
                    inner.show_ahead(item, mode);
                }
            }
            let queue = runtime::run(async move {
                // Each with what the queue is made of, for the page of that
                // to tell that it is playing.
                match target {
                    PlayTarget::Section { section, of, sort } => server
                        .create_section_play_queue(&section, of, sort.as_deref(), shuffle)
                        .await
                        .map(|queue| (queue, None, None)),
                    PlayTarget::PlaylistItem { playlist, item } => {
                        let (playlist, item) =
                            tokio::try_join!(server.item(playlist), server.item(item))?;
                        server
                            .create_play_queue(&playlist, Some(&item), shuffle)
                            .await
                            .map(|queue| (queue, Some(playlist.rating_key), Some(item)))
                    }
                    PlayTarget::ArtistList { artist, list, track } => {
                        match server.create_artist_list_play_queue(artist, list, track).await? {
                            // As with a library: the queue tells what to open first.
                            Some(queue) => Ok((queue, Some(artist), None)),
                            // No such queue on this server: the track within its album.
                            None => item_queue(&server, track, shuffle, None).await,
                        }
                    }
                    PlayTarget::Item(key) => item_queue(&server, key, shuffle, known).await,
                }
            })
            .await;
            if inner.state.borrow().request != request {
                // The user chose something else in the meantime.
                return;
            }
            match queue {
                Ok((queue, _, _)) if queue.items.is_empty() => {
                    inner.give_up();
                    crate::notify::message(&crate::i18n::gettext("Nothing to play"))
                }
                Ok((queue, source, item)) => {
                    let index = queue.selected_index().unwrap_or(0);
                    inner.state.borrow_mut().preloaded = item;
                    inner.set_queue(queue, index, source);
                    inner.start(index, mode);
                }
                Err(err) => {
                    inner.give_up();
                    crate::notify::failure(
                        &crate::i18n::gettext("Could not create a play queue"),
                        &err,
                    )
                }
            }
        });
    }

    /// Plays offline copies, without involving the server.
    pub fn play_local(&self, items: Vec<Item>) {
        if items.is_empty() {
            return;
        }
        self.inner.set_following(false);
        self.inner.set_queue(PlayQueue::local(items), 0, None);
        self.inner.start(0, StartMode::Ask);
    }

    /// Takes the item at `index` out of the queue that is playing. What
    /// plays now stays: it is not taken out. The queue shows it at once;
    /// the server follows, where it keeps the queue.
    pub fn remove_queued(&self, index: usize) {
        let entry = {
            let mut state = self.inner.state.borrow_mut();
            let current = state.index;
            let Some(queue) = state.queue.as_mut() else {
                return;
            };
            let id = queue.id;
            let Some((item, current)) = girens_model::remove_entry(&mut queue.items, current, index) else {
                return;
            };
            let entry = item.play_queue_item_id;
            state.index = current;
            state.removed = Some(Removed { queue: id, item, index });
            entry
        };
        self.inner.emit(Event::QueueChanged);
        self.edit_queue(entry.map(QueueEdit::Remove));
    }

    /// Whether something was taken out of the queue that plays, that can
    /// be put back.
    pub fn can_restore_queued(&self) -> bool {
        let state = self.inner.state.borrow();
        let queue = state.queue.as_ref().map(|queue| queue.id);
        state.removed.as_ref().is_some_and(|removed| Some(removed.queue) == queue)
    }

    /// Puts back what was last taken out of the queue that is playing,
    /// where it was.
    pub fn restore_queued(&self) {
        let edit = {
            let mut state = self.inner.state.borrow_mut();
            let current = state.index;
            let Some(removed) = state.removed.take() else {
                return;
            };
            let Some(queue) = state.queue.as_mut().filter(|queue| queue.id == removed.queue) else {
                return;
            };
            let local = queue.is_local();
            let (at, current) =
                girens_model::insert_entry(&mut queue.items, current, removed.index, removed.item.clone());
            let after = at.checked_sub(1).and_then(|before| queue.items[before].play_queue_item_id);
            state.index = current;
            (!local).then(|| QueueEdit::Restore { item: Box::new(removed.item), after })
        };
        self.inner.emit(Event::QueueChanged);
        self.edit_queue(edit);
    }

    /// Moves the item at `from` in the queue that is playing to where the
    /// item at `to` is. The queue shows it at once; the server follows,
    /// where it keeps the queue.
    pub fn move_queued(&self, from: usize, to: usize) {
        let edit = {
            let mut state = self.inner.state.borrow_mut();
            let current = state.index;
            let Some(queue) = state.queue.as_mut() else {
                return;
            };
            let entry = queue.items.get(from).and_then(|item| item.play_queue_item_id);
            let after = girens_model::entry_before(&queue.items, from, to);
            let Some(current) = girens_model::move_entry(&mut queue.items, current, from, to) else {
                return;
            };
            state.index = current;
            match (entry, after) {
                (Some(entry), Some(after)) => Some(QueueEdit::Move { entry, after }),
                _ => None,
            }
        };
        self.inner.emit(Event::QueueChanged);
        self.edit_queue(edit);
    }

    /// Has the server make a change the queue here shows already, and
    /// takes over what it makes of it. A queue that only exists here has
    /// nothing to tell.
    fn edit_queue(&self, edit: Option<QueueEdit>) {
        let inner = self.inner.clone();
        let queue = {
            let mut state = inner.state.borrow_mut();
            state.edits += 1;
            state.queue.as_ref().filter(|queue| !queue.is_local()).map(|queue| (queue.id, state.edits))
        };
        let (Some(server), Some((queue, edits)), Some(edit)) = (Session::current().server(), queue, edit) else {
            return;
        };
        inner.state.borrow_mut().editing += 1;
        task::spawn_local(async move {
            let changed = runtime::run(async move { server.edit_play_queue(queue, edit).await }).await;
            {
                let mut state = inner.state.borrow_mut();
                state.editing = state.editing.saturating_sub(1);
            }
            // Something else may have been started in the meantime.
            if inner.state.borrow().queue.as_ref().map(|queue| queue.id) != Some(queue) {
                return;
            }
            match changed {
                // Not what an older change made of it, while a newer one
                // shows already.
                Ok(changed) if inner.state.borrow().edits == edits => inner.replace_queue(changed),
                Ok(_) => {}
                Err(err) => {
                    crate::notify::failure(&crate::i18n::gettext("Could not change the play queue"), &err);
                    inner.refresh_queue();
                }
            }
        });
    }

    /// Adds the item with this rating key to the queue that is playing:
    /// right after what plays now with `next`, at the end otherwise.
    pub fn enqueue(&self, key: ItemId, next: bool) {
        let inner = self.inner.clone();
        let (Some(server), Some((queue, playing))) =
            (Session::current().server(), inner.server_queue())
        else {
            return;
        };
        task::spawn_local(async move {
            let after = playing.filter(|_| next);
            let added = runtime::run(async move {
                let item = server.item(key).await?;
                server.add_to_play_queue(queue, &item, after).await
            })
            .await;
            match added {
                Ok(queue) => {
                    // Something else may have been started in the meantime.
                    let current = inner.server_queue().map(|(id, _)| id);
                    if current == Some(queue.id) {
                        inner.replace_queue(queue);
                    }
                    crate::notify::message(&if next {
                        crate::i18n::gettext("Plays next")
                    } else {
                        crate::i18n::gettext("Added to the play queue")
                    });
                }
                Err(err) => crate::notify::failure(
                    &crate::i18n::gettext("Could not add to the play queue"),
                    &err,
                ),
            }
        });
    }

    /// Plays a queue the server already has, from the entry `entry` on:
    /// one that is taken over from another player or, with `following`,
    /// one that is played along with.
    pub fn play_queue(
        &self,
        queue: PlayQueue,
        entry: Option<ItemId>,
        mode: StartMode,
        following: bool,
    ) {
        if queue.items.is_empty() {
            crate::notify::message(&crate::i18n::gettext("Nothing to play"));
            return;
        }
        let index = queue
            .items
            .iter()
            .position(|item| entry.is_some() && item.play_queue_item_id == entry)
            .or_else(|| queue.selected_index())
            .unwrap_or(0);
        {
            let mut state = self.inner.state.borrow_mut();
            // Whatever was being asked for is overtaken.
            state.request += 1;
            state.preloaded = None;
        }
        self.inner.set_following(following);
        self.inner.set_queue(queue, index, None);
        self.inner.start(index, mode);
    }

    /// Lays a queue of the server ready without playing it: its entry is
    /// loaded paused, and the server hears of it once it plays. Does
    /// nothing when something plays or loads already.
    pub fn lay_ready(&self, queue: PlayQueue, mode: StartMode) {
        if self.is_playing() || self.inner.state.borrow().queue.is_some() {
            return;
        }
        self.inner.stay_paused.set(true);
        self.inner.quiet_start.set(true);
        self.play_queue(queue, None, mode, false);
    }

    /// The queue that plays and the entry of it, when the server keeps it.
    pub fn server_queue(&self) -> Option<(ItemId, Option<ItemId>)> {
        self.inner.server_queue()
    }

    /// Fetches the queue again, after someone else changed it.
    pub fn reload_queue(&self) {
        self.inner.refresh_queue();
    }

    /// Whether this player plays along with another one.
    pub fn is_following(&self) -> bool {
        self.inner.state.borrow().following
    }

    /// Sets what takes the buttons while playing along.
    pub fn set_forward(&self, forward: impl Fn(Transport) -> bool + 'static) {
        self.inner.forward.replace(Some(Rc::new(forward)));
    }

    /// Does what a button does, also while playing along: this is how
    /// what the leading player does is done here.
    pub fn apply(&self, transport: Transport) {
        if !self.is_playing() {
            return;
        }
        match transport {
            Transport::Play => self.inner.set_pause(false),
            Transport::Pause => self.inner.set_pause(true),
            Transport::Next => self.inner.end_with(EndAction::Advance),
            Transport::Previous => self.inner.end_with(EndAction::Previous),
            Transport::Seek(position) => self.inner.seek_to(position),
            Transport::Index(index) => {
                if index != self.queue_index() {
                    self.inner.end_with(EndAction::Index(index));
                }
            }
        }
    }

    /// Where playback is right now, in milliseconds, asked of mpv itself:
    /// [`Player::position`] is only as new as its last report. `None`
    /// until something plays.
    pub fn exact_position(&self) -> Option<f64> {
        self.inner.exact_position().map(|(position, _)| position * 1000.0)
    }

    /// Plays `factor` times as fast as it otherwise would, to get in step
    /// with a player that is played along with.
    pub fn steer(&self, factor: f64) {
        let speed = {
            let mut state = self.inner.state.borrow_mut();
            if state.steer == factor {
                return;
            }
            state.steer = factor;
            state.effective_speed()
        };
        self.inner.set_mpv("speed", speed);
        self.inner.apply_passthrough();
    }

    /// What [`Player::steer`] last set.
    pub fn steering(&self) -> f64 {
        self.inner.state.borrow().steer
    }

    /// The file to play of an item that comes in several.
    pub fn prefer_file(&self, item: ItemId, file: ItemId) {
        self.inner.state.borrow_mut().version.insert(item, file);
    }

    /// Puts the file of `item` that plays first among its files, or the one
    /// that would: the one the user chose, or else one that plays as it is.
    pub fn as_it_plays(&self, item: &mut Item) {
        let playing = self
            .loaded_item()
            .filter(|loaded| loaded.rating_key == item.rating_key)
            .and_then(|loaded| loaded.media.first().map(|media| media.id))
            .and_then(|playing| item.media.iter().position(|media| media.id == playing));
        match playing {
            Some(playing) => item.media.swap(0, playing),
            None => self.inner.prefer_version(item, &self.inner.known_plays()),
        }
    }

    /// The player of this thread, once there is one.
    pub fn current() -> Option<Player> {
        PLAYER
            .with_borrow(Weak::upgrade)
            .map(|inner| Player { inner })
    }

    /// Chooses the file to play of an item that comes in several, before it
    /// plays or while it does: what plays goes on in the other file.
    pub fn choose_file(&self, item: ItemId, file: ItemId) {
        let loaded = self.loaded_item().filter(|loaded| loaded.rating_key == item);
        match loaded {
            Some(loaded) if loaded.media.first().is_some_and(|media| media.id == file) => {}
            Some(_) => self.set_version(file),
            None => self.prefer_file(item, file),
        }
    }

    /// Chooses the sound or the subtitles (`None` for none) of the file
    /// `file` of `item`, before it plays or while it does.
    pub async fn choose_stream(
        &self,
        item: ItemId,
        file: ItemId,
        kind: StreamKind,
        stream: Option<ItemId>,
    ) -> girens_model::Result<()> {
        let plays = self.loaded_item().is_some_and(|loaded| {
            loaded.rating_key == item && loaded.media.first().is_some_and(|media| media.id == file)
        });
        if plays {
            self.inner.clone().select_stream(kind, stream);
            return Ok(());
        }
        let server = Session::current()
            .server()
            .ok_or(girens_model::Error::NotFound(item))?;
        runtime::run(async move {
            let fetched = server.item(item).await?;
            let part = fetched
                .media
                .iter()
                .find(|media| media.id == file)
                .and_then(|media| media.parts.first())
                .ok_or(girens_model::Error::NotFound(file))?;
            match (kind, stream) {
                (StreamKind::Audio, Some(id)) => server.select_audio_stream(part, id).await,
                (StreamKind::Subtitle, id) => server.select_subtitle_stream(part, id).await,
                _ => Ok(()),
            }
        })
        .await
    }

    pub fn repeat_mode(&self) -> Repeat {
        let state = self.inner.state.borrow();
        match (state.repeat, state.repeat_all) {
            (true, _) => Repeat::One,
            (false, true) => Repeat::All,
            (false, false) => Repeat::None,
        }
    }

    /// Repeats the item that plays, the whole queue, or nothing.
    pub fn set_repeat_mode(&self, mode: Repeat) {
        self.inner.state.borrow_mut().repeat_all = mode == Repeat::All;
        self.set_repeat(mode == Repeat::One);
    }

    /// Tells the server now where playback is.
    pub fn report(&self) {
        let paused = self.is_paused();
        self.inner.report_timeline(if paused {
            PlaybackState::Paused
        } else {
            PlaybackState::Playing
        });
    }

    /// Answers [`Event::AskResume`] for the current queue entry.
    pub fn start_current(&self, mode: StartMode) {
        let index = self.inner.state.borrow().index;
        self.inner.start(index, mode);
    }

    /// Jumps to another entry of the queue.
    pub fn play_index(&self, index: usize) {
        if self.inner.forwarded(Transport::Index(index)) {
            return;
        }
        if self.is_playing() {
            self.inner.end_with(EndAction::Index(index));
        } else {
            self.inner.start(index, StartMode::Ask);
        }
    }

    // Controls

    pub fn play_pause(&self) {
        if self.is_playing() {
            if self.is_paused() {
                self.resume();
            } else {
                self.pause();
            }
        }
    }

    pub fn pause(&self) {
        if self.is_playing() && !self.inner.forwarded(Transport::Pause) {
            self.inner.set_pause(true);
        }
    }

    pub fn resume(&self) {
        if self.is_playing() && !self.inner.forwarded(Transport::Play) {
            self.inner.set_pause(false);
        }
    }

    /// Ends playback here. What is played along with goes on where it is.
    pub fn stop(&self) {
        // What was asked for and has yet to start does not start any more.
        self.inner.state.borrow_mut().request += 1;
        if self.is_playing() {
            self.inner.set_busy(false);
            self.inner.end_with(EndAction::Stop);
        } else {
            self.inner.give_up();
        }
    }

    pub fn next(&self) {
        if !self.inner.forwarded(Transport::Next) {
            self.inner.end_with(EndAction::Advance);
        }
    }

    pub fn previous(&self) {
        if !self.inner.forwarded(Transport::Previous) {
            self.inner.end_with(EndAction::Previous);
        }
    }

    /// Seeks relative to the current position, in seconds.
    pub fn seek_by(&self, seconds: i32) {
        if !self.is_playing() {
            return;
        }
        if self.is_following() {
            let position = self.position() as i64 + i64::from(seconds) * 1000;
            self.seek_to(position.max(0) as u64);
        } else {
            self.inner
                .command("seek", &[&seconds.to_string(), "relative"]);
        }
    }

    /// Seeks to a position in milliseconds.
    pub fn seek_to(&self, position: u64) {
        if !self.inner.forwarded(Transport::Seek(position)) {
            self.inner.seek_to(position);
        }
    }

    /// Jumps past the intro that is playing, or from the credits to the
    /// next item.
    pub fn skip_segment(&self) {
        let segment = self
            .inner
            .state
            .borrow()
            .current
            .as_ref()
            .and_then(|playing| playing.segment);
        match segment {
            Some(segment) if segment.kind == SegmentKind::Outro && self.has_next() => self.next(),
            Some(segment) => {
                // A segment is told in the time of the file.
                let base = self
                    .inner
                    .state
                    .borrow()
                    .current
                    .as_ref()
                    .map_or(0.0, |playing| playing.base);
                self.seek_to(segment.end.saturating_sub((base * 1000.0) as u64));
            }
            None => {}
        }
    }

    /// The chapters of the loaded item, in milliseconds into it.
    pub fn chapters(&self) -> Vec<girens_model::model::Chapter> {
        self.inner
            .state
            .borrow()
            .current
            .as_ref()
            .map(|playing| playing.loading.chapters.clone())
            .unwrap_or_default()
    }

    /// Jumps to the start of the chapter `steps` further on (or back, when
    /// negative); backwards first goes to the start of the current one.
    pub fn seek_chapter(&self, steps: i32) {
        let chapters = self.chapters();
        if chapters.is_empty() {
            return;
        }
        let position = self.position();
        // Leeway so that "previous" from just after a start goes further back.
        let current = chapters
            .iter()
            .rposition(|chapter| chapter.start_time_offset + 2000 <= position)
            .map_or(-1, |index| index as i32);
        let target = (current + steps).clamp(0, chapters.len() as i32 - 1);
        self.seek_to(chapters[target as usize].start_time_offset);
    }

    pub fn speed(&self) -> f64 {
        self.inner.state.borrow().speed
    }

    /// Plays at `speed` times the normal pace, between 0.5 and 2.
    pub fn set_speed(&self, speed: f64) {
        let speed = (speed * 100.0).round() / 100.0;
        let speed = speed.clamp(0.5, 2.0);
        let changed = std::mem::replace(&mut self.inner.state.borrow_mut().speed, speed) != speed;
        let effective = self.inner.state.borrow().effective_speed();
        self.inner.set_mpv("speed", effective);
        self.inner.apply_passthrough();
        if changed {
            self.inner.emit(Event::SpeedChanged(speed));
        }
    }

    /// Has the picture fill the screen, losing what does not fit, instead of
    /// showing all of it between bars.
    pub fn set_fill(&self, fill: bool) {
        self.inner.set_mpv("panscan", if fill { 1.0 } else { 0.0 });
    }

    /// Width by height of the picture that plays, once mpv knows it: for
    /// what shows the video in a window of its own shape.
    pub fn video_aspect(&self) -> Option<f64> {
        let mpv = self.inner.mpv.get()?;
        mpv.get_property::<f64>("video-params/aspect")
            .ok()
            .filter(|aspect| *aspect > 0.0)
    }

    /// Whether the sound goes to the receiver as it is, see
    /// [`Event::PassedThrough`].
    pub fn sound_passed_through(&self) -> bool {
        self.inner.state.borrow().passed_through
    }

    pub fn is_muted(&self) -> bool {
        self.inner.state.borrow().muted
    }

    pub fn set_muted(&self, muted: bool) {
        self.inner.set_mpv("mute", muted);
        self.inner.state.borrow_mut().muted = muted;
        self.inner.apply_passthrough();
    }

    /// Sets the volume in percent, right away in mpv and remembered in
    /// the settings, which the volume buttons follow.
    pub fn set_volume(&self, volume: i32) {
        let volume = volume.clamp(0, 100);
        self.inner.set_mpv("volume", i64::from(volume));
        if let Err(err) = self.inner.settings.set_int("volume-level", volume) {
            log::warn!("Could not save the volume: {err}");
        }
    }

    pub fn volume(&self) -> i32 {
        self.inner.settings.int("volume-level")
    }

    pub fn set_repeat(&self, repeat: bool) {
        self.inner
            .set_mpv("loop-file", if repeat { "inf" } else { "no" });
        let changed = std::mem::replace(&mut self.inner.state.borrow_mut().repeat, repeat) != repeat;
        if changed {
            self.inner.emit(Event::RepeatChanged(repeat));
        }
    }

    /// Shuffles or restores the order of the play queue on the server.
    pub fn set_shuffle(&self, shuffle: bool) {
        let inner = self.inner.clone();
        let Some(id) = inner
            .state
            .borrow()
            .queue
            .as_ref()
            .filter(|queue| !queue.is_local())
            .map(|queue| queue.id)
        else {
            return;
        };
        task::spawn_local(async move {
            let Some(server) = Session::current().server() else {
                return;
            };
            match runtime::run(async move { server.shuffle_play_queue(id, shuffle).await }).await {
                Ok(queue) => inner.replace_queue(queue),
                Err(err) => crate::notify::failure(
                    &crate::i18n::gettext("Could not shuffle the play queue"),
                    &err,
                ),
            }
        });
    }

    /// `yes`, `no` or `auto`: whether mpv deinterlaces the video.
    pub fn set_deinterlace(&self, mode: &str) {
        self.inner.deinterlace.replace(Some(mode.to_owned()));
        self.inner.set_mpv("deinterlace", mode);
    }

    /// Ends playback for good, e.g. when the application closes: reports the
    /// final position and releases the transcoder, waiting a few seconds at
    /// most for the server to answer.
    pub async fn shutdown(&self) {
        let Some(playing) = self.inner.state.borrow_mut().current.take() else {
            return;
        };
        self.inner.command("stop", &[]);
        let Some(server) = Session::current().server() else {
            return;
        };
        let mut item = playing.item.clone();
        item.duration = playing.loading.duration.or(item.duration);
        let position = ((playing.position + playing.base) * 1000.0) as u64;
        let (loading, session, reports) = (playing.loading, playing.session, playing.reports);
        runtime::run(async move {
            let farewell = async {
                if !reports {
                    return;
                }
                if let Err(err) = server
                    .update_timeline(
                        &item,
                        position,
                        PlaybackState::Stopped,
                        session.as_deref(),
                        &girens_ister::remote::Report {
                            ended: true,
                            ..Default::default()
                        },
                    )
                    .await
                {
                    log::warn!("Could not report the playback position: {err}");
                }
                if let Some(session) = &session {
                    if let Err(err) = server.end_stream(&loading, session).await {
                        log::warn!("Could not end the transcode session: {err}");
                    }
                }
            };
            let _ = girens_model::time::timeout(Duration::from_secs(3), farewell).await;
        })
        .await;
    }

    /// Plays on a receiver from here on: what plays now goes on there,
    /// from where it is, and so does all that is played after it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn play_on_receiver(&self, page: cast::CastPage) {
        let weak = Rc::downgrade(&self.inner);
        page.on_gone(move || {
            // It left by itself: what played there is over, and nothing
            // starts here unasked.
            let Some(inner) = weak.upgrade() else {
                return;
            };
            inner.receiver.take();
            inner.receiver_changed.set(true);
            if let Some(playing) = inner.state.borrow_mut().current.as_mut() {
                playing.end_action = EndAction::Stop;
            }
            inner.emit(Event::ReceiverChanged);
        });
        let before = self.inner.receiver.replace(Some(page));
        self.inner.receiver_changed.set(true);
        self.go_on_elsewhere();
        if let Some(before) = before {
            before.leave();
        }
        self.inner.emit(Event::ReceiverChanged);
    }

    /// Plays on this device again; what plays on the receiver goes on here.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn leave_receiver(&self) {
        let Some(before) = self.inner.receiver.take() else {
            return;
        };
        self.inner.receiver_changed.set(true);
        self.go_on_elsewhere();
        before.leave();
        self.inner.emit(Event::ReceiverChanged);
    }

    /// Lets go of the receiver without what it plays coming here: it plays
    /// on there by itself, and nothing plays here.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn forget_receiver(&self) {
        let Some(before) = self.inner.receiver.take() else {
            return;
        };
        self.inner.receiver_changed.set(true);
        before.forget();
        // Ends here only: the receiver hears nothing of it.
        self.stop();
        self.inner.emit(Event::ReceiverChanged);
    }

    /// Whether a receiver plays in place of this device.
    pub fn on_receiver(&self) -> bool {
        self.inner.on_receiver()
    }

    /// Starts what plays anew from where it is, which takes it to the
    /// player that was chosen meanwhile.
    #[cfg(not(target_arch = "wasm32"))]
    fn go_on_elsewhere(&self) {
        let playing = self.inner.state.borrow().current.as_ref().map(|playing| (playing.position, playing.paused));
        if let Some((position, paused)) = playing {
            self.inner.stay_paused.set(paused);
            self.inner.end_with(EndAction::Restart((position * 1000.0) as u64));
        }
    }

    /// Plays another of the files the loaded item comes in, from where
    /// playback is now.
    pub fn set_version(&self, media: ItemId) {
        let position = {
            let mut state = self.inner.state.borrow_mut();
            let Some((item, position)) = state
                .current
                .as_ref()
                .map(|playing| (playing.loading.rating_key, playing.position))
            else {
                return;
            };
            state.version.insert(item, media);
            position
        };
        self.inner
            .end_with(EndAction::Restart((position * 1000.0) as u64));
    }

    /// Selects an audio stream of the loaded item (a Plex stream id).
    pub fn set_audio_stream(&self, stream_id: ItemId) {
        self.inner
            .clone()
            .select_stream(StreamKind::Audio, Some(stream_id));
    }

    /// Selects a subtitle stream of the loaded item, or none.
    pub fn set_subtitle_stream(&self, stream_id: Option<ItemId>) {
        self.inner
            .clone()
            .select_stream(StreamKind::Subtitle, stream_id);
    }
}

impl Inner {
    fn on_receiver(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.receiver.borrow().is_some();
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// Has the receiver that was chosen, or this device when it was let go
    /// of, play what is loaded from here on. What played before has ended.
    #[cfg(not(target_arch = "wasm32"))]
    fn apply_receiver(&self) {
        if !self.receiver_changed.replace(false) {
            return;
        }
        let page = self.receiver.borrow().clone();
        engine::set_stand_in(page.map(|page| Rc::new(page) as Rc<dyn engine::Page>));
    }

    /// Tells the receiver, when one plays, what to show with `item`: its
    /// title, what it is part of, and its cover.
    #[cfg(not(target_arch = "wasm32"))]
    fn show_on_receiver(&self, item: &Item) {
        let Some(page) = self.receiver.borrow().clone() else {
            return;
        };
        let part_of = item.grandparent_title.clone().or_else(|| item.parent_title.clone());
        // An episode has a still of its own; a track the cover of its album.
        let thumb = item.thumb.as_deref().or(item.parent_thumb.as_deref()).or(item.grandparent_thumb.as_deref());
        let image = thumb.and_then(|thumb| Some(Session::current().server()?.image_url(thumb, 800, 800)));
        page.show(Some(item.title.clone()), part_of, image);
    }

    /// The mpv core, created on first use.
    #[cfg(not(chosen_player))]
    fn ensure_mpv(&self) -> Result<&Arc<Mpv>, String> {
        if let Some(mpv) = self.mpv.get() {
            return Ok(mpv);
        }
        let mpv = Arc::new(create_mpv().map_err(|err| format!("could not start mpv: {err}"))?);
        if let Some(mode) = self.deinterlace.borrow().as_deref() {
            if let Err(err) = mpv.set_property("deinterlace", mode) {
                log::warn!("Could not set deinterlacing: {err}");
            }
        }
        if let Some(callback) = self.on_mpv_created.borrow().as_ref() {
            callback(mpv.clone());
        }
        Ok(self.mpv.get_or_init(|| mpv))
    }

    /// What plays, by the name of mpv: which of the two it is, is chosen
    /// for every item (see [`Self::choose_player`]).
    // An `Arc` as where mpv alone plays, so that the rest reads the same;
    // this one stays on the main loop.
    #[cfg(chosen_player)]
    #[allow(clippy::arc_with_non_send_sync)]
    fn ensure_mpv(&self) -> Result<&Arc<Mpv>, String> {
        Ok(self.mpv.get_or_init(|| {
            Arc::new(Mpv::new(|| {
                if let Some(inner) = PLAYER.with_borrow(Weak::upgrade) {
                    inner.drain_events();
                }
            }))
        }))
    }

    /// What the player says it plays (`played-video`, `played-sound` and
    /// `played-containers`, see [`Plays::told`]); nothing when it does not
    /// tell, and plays what it is given or fails at it.
    fn plays(&self) -> Plays {
        let Ok(player) = self.ensure_mpv() else {
            return Plays::default();
        };
        let told = |name: &str| player.get_property::<String>(name).ok();
        let (video, sound) = (told("played-video"), told("played-sound"));
        let mut plays = Plays::told(video.as_deref(), sound.as_deref(), told("played-containers").as_deref());
        plays.fed = cfg!(target_arch = "wasm32") || self.on_receiver();
        plays
    }

    /// What the player that plays, or did last, says it plays.
    fn known_plays(&self) -> Plays {
        #[cfg(not(chosen_player))]
        return self.plays();
        #[cfg(chosen_player)]
        self.told.borrow().clone()
    }

    /// Whether the player of the interface would have the server convert
    /// what it does not play, sooner than have mpv play it.
    #[cfg(chosen_player)]
    fn converts_rather(&self) -> bool {
        self.ensure_mpv().is_ok_and(|player| player.get_property::<bool>("converts-rather").unwrap_or(false))
    }

    /// Has the player of the interface play what comes (`page`), or mpv,
    /// which is made when it is first asked for. Tells what the one that
    /// plays can play, when it does not play all.
    #[cfg(chosen_player)]
    fn choose_player(&self, page: bool) -> Result<Plays, String> {
        let mpv = self.ensure_mpv()?;
        let was_on_page = mpv.on_page();
        let on_page = mpv.choose(page, || {
            let made =
                Arc::new(create_real_mpv().map_err(|err| format!("could not start mpv: {err}"))?);
            if let Some(mode) = self.deinterlace.borrow().as_deref() {
                if let Err(err) = made.set_property("deinterlace", mode) {
                    log::warn!("Could not set deinterlacing: {err}");
                }
            }
            if let Some(callback) = self.on_mpv_created.borrow().as_ref() {
                callback(made.clone());
            }
            Ok(made)
        })?;
        if on_page != was_on_page {
            // What was set for the one before has to be set anew.
            self.state.borrow_mut().passthrough.clear();
        }
        Ok(if on_page { self.plays() } else { Plays::default() })
    }

    /// Tells the listeners that the player is busy with a request, or done.
    /// Shows the page of the video `item` as loading while its queue is
    /// still to be made, unless the user is asked where to start first.
    fn show_ahead(&self, item: &Item, mode: StartMode) {
        {
            let mut state = self.state.borrow_mut();
            let asks = mode == StartMode::Ask && item.view_offset != 0 && !state.following;
            let video = item.kind.is_playable() && !item.kind.is_audio();
            if state.current.is_some() || asks || !video {
                return;
            }
            if std::mem::replace(&mut state.ahead, true) {
                // The interface showed it by itself.
                return;
            }
        }
        self.emit(Event::Loading(Box::new(item.clone())));
    }

    /// What was asked for does not start: a page that showed it loading closes.
    fn give_up(&self) {
        self.set_busy(false);
        if std::mem::take(&mut self.state.borrow_mut().ahead) {
            self.emit(Event::Stopped);
        }
    }

    fn set_busy(&self, busy: bool) {
        if self.busy.replace(busy) != busy {
            self.emit(Event::Busy(busy));
        }
    }

    fn emit(&self, event: Event) {
        // From here on there is something else to show for the request: a
        // question, the page of the video that loads, or what plays.
        let answered = match &event {
            Event::Loading(item) => !item.kind.is_audio(),
            Event::AskResume(_) | Event::Started { .. } | Event::Stopped => true,
            _ => false,
        };
        if answered {
            self.set_busy(false);
        }
        #[cfg(debug_assertions)]
        match &event {
            Event::Busy(busy) => crate::debug::mark(&format!("player busy: {busy}")),
            Event::Loading(item) => crate::debug::mark(&format!("loading {}", item.title)),
            Event::AskResume(_) => crate::debug::mark("asked whether to resume"),
            Event::Started { .. } => crate::debug::mark("playback started"),
            Event::Stopped => crate::debug::mark("playback stopped"),
            _ => {}
        }
        match &event {
            Event::Started { item, .. } => update_now_playing(|playing| {
                playing.item = Some(item.rating_key);
                playing.paused = false;
            }),
            Event::Paused(paused) => update_now_playing(|playing| playing.paused = *paused),
            Event::Stopped => update_now_playing(|playing| {
                playing.item = None;
                playing.paused = false;
            }),
            _ => {}
        }
        // Listeners may call back into the player, so no borrow is held.
        let listeners: Vec<_> = self.listeners.borrow().clone();
        for listener in listeners {
            listener(&event);
        }
    }

    fn command(&self, name: &str, args: &[&str]) {
        // Without mpv nothing is playing, so there is nothing to command.
        if let Some(Err(err)) = self.mpv.get().map(|mpv| mpv.command(name, args)) {
            log::warn!("mpv {name} failed: {err}");
        }
    }

    fn set_mpv<T: SetData>(&self, name: &str, value: T) {
        if let Some(Err(err)) = self.mpv.get().map(|mpv| mpv.set_property(name, value)) {
            log::warn!("Could not set mpv property {name}: {err}");
        }
    }

    /// Whether mpv itself plays, not the player of an interface in its
    /// place.
    fn plays_with_mpv(&self) -> bool {
        #[cfg(page_player)]
        return false;
        #[cfg(chosen_player)]
        return self.mpv.get().is_some_and(|mpv| !mpv.on_page());
        #[cfg(not(any(page_player, chosen_player)))]
        true
    }

    fn set_pause(&self, pause: bool) {
        self.set_mpv("pause", pause);
    }

    /// Seeks to a position in milliseconds into the item.
    fn seek_to(&self, position: u64) {
        let base = self
            .state
            .borrow()
            .current
            .as_ref()
            .map(|playing| playing.base);
        if let Some(base) = base {
            self.set_mpv("playback-time", base + position as f64 / 1000.0);
        }
    }

    /// Hands what a button asks to whoever leads, while playing along.
    /// `true` when it was handed over, and is not to be done here.
    fn forwarded(&self, transport: Transport) -> bool {
        if !self.state.borrow().following {
            return false;
        }
        let forward = self.forward.borrow().clone();
        forward.is_some_and(|forward| forward(transport))
    }

    fn set_following(&self, following: bool) {
        let speed = {
            let mut state = self.state.borrow_mut();
            if state.following == following {
                return;
            }
            state.following = following;
            state.steer = 1.0;
            state.effective_speed()
        };
        self.set_mpv("speed", speed);
        self.apply_passthrough();
        self.emit(Event::Following(following));
    }

    /// Seconds into the item as mpv has it now, and when that was asked.
    fn exact_position(&self) -> Option<(f64, Instant)> {
        let state = self.state.borrow();
        let playing = state.current.as_ref().filter(|playing| playing.started)?;
        let time = self.mpv.get()?.get_property::<f64>("time-pos").ok()?;
        Some((item_time(time, playing.base), Instant::now()))
    }

    fn apply_volume(&self) {
        self.set_mpv("volume", i64::from(self.settings.int("volume-level")));
    }

    /// Has mpv hand surround sound to the output as it is in the file, for
    /// a receiver to decode, or decode it itself. mpv still decodes what
    /// the output does not take.
    fn apply_passthrough(&self) {
        let enabled = self.settings.boolean("audio-passthrough")
            && self.state.borrow().may_pass_through();
        self.set_passthrough(passthrough_formats(enabled));
    }

    /// Sets the formats mpv hands to the output as they are.
    fn set_passthrough(&self, formats: &str) {
        let Some(mpv) = self.mpv.get() else { return };
        // mpv starts the sound anew for this, which is heard.
        if self.state.borrow().passthrough == formats {
            return;
        }
        self.state.borrow_mut().passthrough = formats.to_owned();
        // mpv only tells in its log that the output refused a format.
        request_log(mpv, if formats.is_empty() { c"no" } else { c"v" });
        let _ = mpv;
        // Only a sound server knows what the receiver takes. ALSA, which mpv
        // would try as well, plays the undecoded sound on whatever it opens.
        // And only over the PulseAudio protocol, which PipeWire answers too,
        // is a format the output is not set up for refused: mpv's own
        // PipeWire output opens the stream anyway and then loads it anew
        // forever ("no target node available"), with the clock running free.
        // Elsewhere the output of the system knows what it is wired to.
        #[cfg(target_os = "linux")]
        self.set_mpv("ao", if formats.is_empty() { "" } else { "pulse" });
        self.set_mpv("audio-spdif", formats);
    }

    #[cfg_attr(page_player, allow(dead_code))]
    /// The output did not take the sound as it is. mpv goes on to decode it
    /// but then waits forever for sound that does not come; setting the
    /// formats again gets it going. What was refused is left out until the
    /// next item, so that another track can still be passed on.
    fn on_passthrough_refused(&self) {
        let Some(mpv) = self.mpv.get() else { return };
        let formats = self.state.borrow().passthrough.clone();
        let codec = mpv
            .get_property::<String>("current-tracks/audio/codec")
            .unwrap_or_default();
        let left = without_refused(&formats, &codec);
        log::info!("The output does not take {codec} as it is; passing on: {left:?}");
        self.set_passthrough(&left);
        let callback = self.on_passthrough_refused.borrow().clone();
        if let Some(callback) = callback {
            callback(&codec);
        }
    }

    /// The id of the queue and of the entry that is playing, when something
    /// plays from a queue the server keeps.
    fn server_queue(&self) -> Option<(ItemId, Option<ItemId>)> {
        let state = self.state.borrow();
        let playing = state.current.as_ref()?;
        let queue = state.queue.as_ref().filter(|queue| !queue.is_local())?;
        Some((queue.id, playing.item.play_queue_item_id))
    }

    /// Starts over with `queue`, made of the album, artist or playlist
    /// `source`.
    fn set_queue(&self, queue: PlayQueue, index: usize, source: Option<ItemId>) {
        update_now_playing(|playing| playing.source = source);
        {
            let mut state = self.state.borrow_mut();
            state.queue = Some(queue);
            state.index = index;
            state.removed = None;
        }
        self.emit(Event::QueueChanged);
    }

    /// Takes over a newer version of the queue, keeping the place in it.
    fn replace_queue(&self, queue: PlayQueue) {
        {
            let mut state = self.state.borrow_mut();
            state.told += 1;
            let playing = state
                .current
                .as_ref()
                .and_then(|playing| playing.item.play_queue_item_id);
            let index = queue
                .items
                .iter()
                .position(|item| playing.is_some() && item.play_queue_item_id == playing)
                .or_else(|| queue.selected_index())
                .unwrap_or(0);
            state.queue = Some(queue);
            state.index = index;
        }
        self.emit(Event::QueueChanged);
    }

    /// Ends the current file; `action` decides what follows.
    fn end_with(&self, action: EndAction) {
        let playing = {
            let mut state = self.state.borrow_mut();
            match state.current.as_mut() {
                Some(playing) => {
                    playing.end_action = action;
                    true
                }
                None => false,
            }
        };
        if playing {
            self.command("stop", &[]);
        }
    }

    /// Starts the queue entry at `index`, replacing whatever is playing.
    fn start(self: &Rc<Self>, index: usize, mode: StartMode) {
        let item = {
            let mut state = self.state.borrow_mut();
            let Some(item) = state
                .queue
                .as_ref()
                .and_then(|queue| queue.items.get(index).cloned())
            else {
                return;
            };
            state.index = index;
            if let Some(playing) = state.current.as_mut() {
                // Continue here once mpv has let go of the current file.
                playing.end_action = EndAction::Replace(mode);
                drop(state);
                self.command("stop", &[]);
                return;
            }
            item
        };

        // Where to start is not up to who plays along.
        let following = self.state.borrow().following;
        if mode == StartMode::Ask && item.view_offset != 0 && !following {
            // With all that is known of the item, for the page that asks to
            // tell about it.
            let known = self.state.borrow().preloaded.clone();
            let item = known
                .filter(|known| known.rating_key == item.rating_key)
                .unwrap_or(item);
            self.emit(Event::AskResume(Box::new(item)));
            return;
        }

        let generation = {
            let mut state = self.state.borrow_mut();
            // From here on a failure tells by itself that nothing plays.
            state.ahead = false;
            state.generation += 1;
            state.generation
        };
        self.emit(Event::Loading(Box::new(item.clone())));
        let inner = self.clone();
        task::spawn_local(async move {
            if let Err(err) = inner.load(item, mode, generation).await {
                let text = match &err {
                    NotLoaded::FileGone(_) => crate::i18n::gettext("The file is not on the server (any more)"),
                    NotLoaded::Other(_) => crate::i18n::gettext("Could not start playback"),
                };
                crate::notify::failure(&text, &err);
                inner.emit(Event::Stopped);
            }
        });
    }

    async fn load(&self, item: Item, mode: StartMode, generation: u64) -> Result<(), NotLoaded> {
        let session_state = Session::current();
        let server = session_state.server();
        let machine = session_state.machine_identifier().unwrap_or_default();
        let user = session_state.user_key().unwrap_or_default();
        let prefer_clips = self.state.borrow().prefer_music_clips;

        // The play queue lists items without their streams, and a track may
        // be replaced by its music video. Without a connection the item is
        // used as it was stored with its offline copy.
        let loading = match &server {
            Some(server) => {
                let key = match (prefer_clips, item.kind, item.primary_extra_key.as_deref()) {
                    (true, ItemKind::Track, Some(clip)) => {
                        crate::util::rating_key_from_path(clip).unwrap_or(item.rating_key)
                    }
                    _ => item.rating_key,
                };
                let preloaded = self.state.borrow_mut().preloaded.take();
                match preloaded.filter(|preloaded| preloaded.rating_key == key) {
                    Some(preloaded) => preloaded,
                    None => {
                        let server = server.clone();
                        runtime::run(async move { server.item(key).await })
                            .await
                            .map_err(|err| err.to_string())?
                    }
                }
            }
            None => item.clone(),
        };
        let mut loading = loading;
        let direct = self.settings.boolean("play-media-direct") || loading.kind.is_audio();
        #[cfg(any(page_player, chosen_player))]
        let at_least = {
            let mut state = self.state.borrow_mut();
            if state.failed_at.is_some_and(|(failed, _)| failed != loading.rating_key) {
                state.failed_at = None;
            }
            state.failed_at.map(|(_, step)| step).unwrap_or_default()
        };
        #[cfg(not(any(page_player, chosen_player)))]
        let at_least = Step::File;

        // Which of the two plays it, where there are two: the player of the
        // interface when the user wants that one, unless it failed at this.
        #[cfg(chosen_player)]
        let mut plays = {
            let failed = self.state.borrow().page_failed;
            if failed.is_some_and(|failed| failed != loading.rating_key) {
                self.state.borrow_mut().page_failed = None;
            }
            self.apply_receiver();
            self.show_on_receiver(&loading);
            // A receiver plays all there is to play while it is chosen.
            let page = engine::stands_in()
                || (self.settings.boolean("system-player") && failed != Some(loading.rating_key));
            let plays = self.choose_player(page)?;
            // What it says it does not show, mpv does, out of the file as
            // it is; unless the player asks to have it converted, as on a
            // television, where mpv is too slow for a large picture.
            let left_to_mpv = page
                && direct
                && !engine::stands_in()
                && plays.tells_video()
                && !self.converts_rather()
                && server.as_ref().is_some_and(|server| {
                    self.prefer_version(&mut loading, &plays);
                    let shows = |plays: &Plays| {
                        !loading.media.first().is_some_and(|media| server.step_for(media, plays).converts_video())
                    };
                    !shows(&plays) && shows(&Plays::default())
                });
            if left_to_mpv {
                self.choose_player(false)?
            } else {
                plays
            }
        };
        #[cfg(all(page_player, not(target_arch = "wasm32")))]
        {
            self.apply_receiver();
            self.show_on_receiver(&loading);
        }
        #[cfg(not(chosen_player))]
        let mut plays = self.plays();
        #[cfg(chosen_player)]
        self.told.replace(plays.clone());
        // What is fed the stream of an Ister server reads less sound out of
        // it than it plays out of a file.
        if plays.fed && plays.tells_video() && matches!(server, Some(crate::backend::Server::Ister(_))) {
            plays.retain_sound(girens_ister::fed_sound);
            // The stream holds these in fragmented MP4 only, which no
            // receiver was seen to take yet: there they are converted.
            if self.on_receiver() {
                plays.retain_video(|codec| !matches!(codec, "av1" | "vp9"));
            }
        }
        self.prefer_version(&mut loading, &plays);
        // Of sound the player does not play, a track that it does play is
        // taken where there is one, sooner than have a server convert it.
        if plays.tells_video() {
            for part in loading.media.iter_mut().flat_map(|media| media.parts.iter_mut()) {
                part.prefer_heard(&plays);
            }
        }
        // A receiver plays few kinds of files. An Ister server hands every
        // file over as a stream it takes; of the others it gets a file that
        // it plays whole, and else a stream as every receiver takes it.
        let whole = |part: &girens_model::model::Part| plays.verdict(part).step().and(at_least) == Step::File;
        let direct = direct
            && (!self.on_receiver()
                || loading.kind.is_audio()
                || matches!(server, Some(crate::backend::Server::Ister(_)))
                || loading.parts().next().is_some_and(whole));
        if let Some(part) = loading.parts().next().filter(|_| direct && !loading.kind.is_audio()) {
            log::info!("Of {} {}", loading.rating_key, plays.verdict(part));
        }

        let mut local_subtitles = Vec::new();
        // A receiver fetches what it plays from the server: a copy kept on
        // this device is out of its reach.
        let kept = crate::sync::local_file(&machine, &user, loading.rating_key)
            .filter(|_| !(self.on_receiver() && server.is_some()));
        let opened = if let Some(path) = kept {
            // An offline copy plays without the server. The copy of a
            // stream is a folder, with its subtitles beside the list.
            let stream = path.is_dir();
            if stream {
                local_subtitles = subtitles_in(&path);
            }
            Opened {
                url: if stream {
                    path.join(MASTER)
                } else {
                    path
                }
                .to_string_lossy()
                .into_owned(),
                session: None,
                subtitle_delay: if stream {
                    girens_ister::SUBTITLE_DELAY
                } else {
                    0.0
                },
                segmented: false,
                // Nothing lighter or heavier is to be had without a server.
                step: Step::All,
            }
        } else {
            let server = server.ok_or("not connected to a server")?;
            let options = StreamOptions {
                direct,
                resolution: Some(
                    self.settings
                        .string("transcode-media-to-resolution")
                        .to_string(),
                ),
                // A receiver decodes it, or mpv does, for speakers
                // of the computer that are more than two.
                keep_surround: self.settings.boolean("audio-passthrough")
                    || self.settings.boolean("keep-surround"),
                plays: plays.clone(),
                at_least,
                receiver: self.on_receiver(),
            };
            let loading = loading.clone();
            runtime::run(async move { server.open_stream(&loading, &options).await })
                .await
                .map_err(|err| match err {
                    girens_model::Error::NotFound(_) => NotLoaded::from("the item has no media file"),
                    girens_model::Error::FileGone(_) => NotLoaded::FileGone(err.to_string()),
                    err => NotLoaded::from(err.to_string()),
                })?
        };
        let Opened {
            url,
            session,
            subtitle_delay,
            segmented,
            step,
        } = opened;
        // What to try when this cannot be started. A player that does not
        // tell what it plays is not taken through every step: a failure at
        // the file as it is may well be at anything of it.
        #[cfg(any(page_player, chosen_player))]
        let next_step = step.heavier().filter(|_| direct && !loading.kind.is_audio()).map(|next| {
            if plays.tells_video() { next } else { Step::All }
        });
        #[cfg(not(any(page_player, chosen_player)))]
        let _ = step;

        if self.state.borrow().generation != generation {
            // Another start overtook this one.
            return Ok(());
        }

        let in_order = segmented
            && session.is_none()
            && Session::current()
                .server()
                .is_some_and(|server| server.streams_in_order());
        let audio = audio_to_start_with(&loading, in_order);
        let base = loading.start_offset as f64 / 1000.0;
        let offset = base
            + match mode {
                StartMode::At(position) => position as f64 / 1000.0,
                StartMode::Resume => loading.view_offset as f64 / 1000.0,
                StartMode::Ask | StartMode::Beginning => 0.0,
            };
        let reports = !self.state.borrow().following && !self.quiet_start.replace(false);
        self.state.borrow_mut().current = Some(Playing {
            item,
            loading,
            session,
            position: 0.0,
            position_at: Instant::now(),
            reports,
            base,
            segment: None,
            intro_skipped: false,
            pictures: None,
            shown: Vec::new(),
            last_ui_update: 0.0,
            last_timeline_update: 0.0,
            paused: true,
            started: false,
            pending_seek: (offset > 0.0).then_some(offset),
            #[cfg(any(page_player, chosen_player))]
            from: offset,
            #[cfg(any(page_player, chosen_player))]
            next_step,
            tracks_applied: false,
            queue_refreshed: false,
            end_action: EndAction::Advance,
        });

        let mpv = self.ensure_mpv()?;
        self.set_mpv("sub-delay", subtitle_delay);
        // A stream in many short files asks again for a file that failed,
        // over a new connection each time: a kept one that went stale would
        // fail them all.
        let demuxer = if segmented {
            format!("{RECONNECT},seg_max_retry=5,http_persistent=0")
        } else {
            RECONNECT.to_owned()
        };
        self.set_mpv("demuxer-lavf-o", demuxer.as_str());
        self.apply_volume();
        let (speed, muted) = {
            let state = self.state.borrow();
            (state.effective_speed(), state.muted)
        };
        self.set_mpv("speed", speed);
        self.set_mpv("mute", muted);
        // Every item tries again what the output refused for the last one.
        self.apply_passthrough();
        // Where to start is told before loading: what plays then opens the
        // stream there, and the server is not asked for the beginning first.
        // It is told every time, or the place of the item before would stay.
        if offset > 0.0 {
            self.set_mpv("start", format!("{offset:.3}").as_str());
        } else {
            self.set_mpv("start", "none");
        }
        // So is the sound, where it is known which track it will be: mpv
        // then never fetches the one it would have taken by itself. The
        // player of an interface is told once it knows its tracks.
        if self.plays_with_mpv() {
            match audio {
                Some(id) => self.set_mpv("aid", id),
                None => self.set_mpv("aid", "auto"),
            }
        }
        // mpv fetches by itself, and Android tells only an application
        // which proxy leads to a server.
        #[cfg(target_os = "android")]
        if self.plays_with_mpv() {
            let proxy = girens_model::http::Url::parse(url.as_str())
                .ok()
                .and_then(|url| girens_model::net::proxy_for(url.host_str()?));
            self.set_mpv("http-proxy", proxy.unwrap_or_default().as_str());
        }
        // Stay paused until mpv is ready and the start position is set.
        self.set_pause(true);
        mpv.command("loadfile", &[url.as_str(), "replace"])
            .map_err(|err| format!("mpv could not open the stream: {err}"))?;
        // Offered, not shown: which to show is up to the user.
        for (path, language) in local_subtitles {
            let path = path.to_string_lossy();
            self.command("sub-add", &[&path, "auto", &language, &language]);
        }
        Ok(())
    }

    // mpv events

    /// What the page told since the last time.
    #[cfg(page_player)]
    fn drain_events(self: &Rc<Self>) {
        let Some(mpv) = self.mpv.get() else {
            return;
        };
        while let Some(told) = mpv.next_told() {
            self.on_told(told);
        }
    }

    /// What mpv and the interface told since the last time. What the one
    /// that does not play tells, is of what it let go of.
    #[cfg(chosen_player)]
    fn drain_events(self: &Rc<Self>) {
        let Some(mpv) = self.mpv.get().cloned() else {
            return;
        };
        while let Some(told) = mpv.next_told() {
            if mpv.on_page() {
                self.on_told(told);
            }
        }
        if let Some(made) = mpv.mpv().cloned() {
            self.drain_mpv(&made, || !mpv.on_page());
        }
    }

    #[cfg(any(page_player, chosen_player))]
    fn on_told(self: &Rc<Self>, told: engine::Told) {
        use engine::{Told, Value};

        match told {
            Told::Property { name, value } => match (name.as_str(), value) {
                ("time-pos", Value::Double(position)) => self.on_position(position),
                ("pause", Value::Flag(paused)) => self.on_pause(paused),
                ("eof-reached", Value::Flag(true)) => self.command("stop", &[]),
                // A page tells every number the same way.
                ("track-list/count", Value::Int(1..) | Value::Double(1.0..)) => {
                    self.on_tracks_available()
                }
                _ => {}
            },
            Told::PlaybackRestart => self.on_playback_restart(),
            Told::EndFile => self.on_end_file(false),
            Told::Failed(why) => self.on_failure(why),
        }
    }

    #[cfg(not(any(page_player, chosen_player)))]
    fn drain_events(self: &Rc<Self>) {
        let Some(mpv) = self.mpv.get().cloned() else {
            return;
        };
        self.drain_mpv(&mpv, || true);
    }

    /// What `mpv` told since the last time; it is only heard while `heard`.
    #[cfg(not(page_player))]
    fn drain_mpv(self: &Rc<Self>, mpv: &MadeMpv, heard: impl Fn() -> bool) {
        while let Some(event) = mpv.wait_event(0.0) {
            if !heard() {
                continue;
            }
            match event {
                Ok(MpvEvent::PropertyChange { name, change, .. }) => match (name, change) {
                    ("time-pos", PropertyData::Double(position)) => self.on_position(position),
                    ("pause", PropertyData::Flag(paused)) => self.on_pause(paused),
                    ("eof-reached", PropertyData::Flag(true)) => self.command("stop", &[]),
                    ("track-list/count", PropertyData::Int64(count)) if count > 0 => {
                        self.on_tracks_available()
                    }
                    ("audio-out-params/format", format) => {
                        let passed = matches!(format, PropertyData::Str(format) if format.starts_with("spdif"));
                        if std::mem::replace(&mut self.state.borrow_mut().passed_through, passed) != passed {
                            self.emit(Event::PassedThrough(passed));
                        }
                    }
                    _ => {}
                },
                Ok(MpvEvent::PlaybackRestart) => self.on_playback_restart(),
                Ok(MpvEvent::EndFile(_)) => self.on_end_file(false),
                Ok(MpvEvent::LogMessage { prefix: "cplayer", text, .. })
                    if text.trim_end() == PASSTHROUGH_REFUSED =>
                {
                    self.on_passthrough_refused()
                }
                Ok(_) => {}
                // A file that ends because of an error comes as that error,
                // not as an end.
                Err(libmpv2::Error::Raw(code)) => self.on_failure(code),
                Err(err) => log::warn!("mpv error: {err}"),
            }
        }
    }

    fn on_playback_restart(&self) {
        let pending = self
            .state
            .borrow_mut()
            .current
            .as_mut()
            .and_then(|playing| playing.pending_seek.take());
        if let Some(seek) = pending {
            // What plays was told where to start before it loaded. Only one
            // that did not start there is still sent there.
            let at = self
                .mpv
                .get()
                .and_then(|mpv| mpv.get_property::<f64>("playback-time").ok());
            if starts_elsewhere(at, seek) {
                // Triggers another playback-restart, which then starts
                // playback.
                self.set_mpv("playback-time", seek);
                return;
            }
        }
        let started = {
            let mut state = self.state.borrow_mut();
            let Some(playing) = state.current.as_mut() else {
                return;
            };
            if playing.started {
                None
            } else {
                playing.started = true;
                Some(playing.item.clone())
            }
        };
        if let Some(item) = started {
            let video = self
                .state
                .borrow()
                .current
                .as_ref()
                .is_some_and(|playing| !playing.loading.kind.is_audio());
            let stay_paused = self.stay_paused.replace(false);
            self.set_pause(stay_paused);
            self.emit(Event::Started {
                item: Box::new(item),
                video,
            });
            if stay_paused {
                // It was loaded paused, so nothing tells that it is.
                self.on_pause(true);
            }
        } else {
            // After a jump: who plays along hears at once where it went.
            let paused = self
                .state
                .borrow()
                .current
                .as_ref()
                .is_some_and(|playing| playing.paused);
            self.report_timeline(if paused {
                PlaybackState::Paused
            } else {
                PlaybackState::Playing
            });
        }
    }

    /// What plays is the first file of an item: puts the one the user chose
    /// for `item` there, or else the one of which the least has to be
    /// converted for a player that plays `plays`.
    fn prefer_version(&self, item: &mut Item, plays: &Plays) {
        if self.settings.boolean("play-media-direct") {
            if let Some(server) = Session::current().server() {
                let steps = item.media.iter().map(|media| server.step_for(media, plays));
                let fitting = steps.enumerate().min_by_key(|(place, step)| (*step, *place));
                if let Some((fitting, _)) = fitting {
                    item.media[..=fitting].rotate_right(1);
                }
            }
        }
        let chosen = self
            .state
            .borrow()
            .version
            .get(&item.rating_key)
            .and_then(|media| item.media.iter().position(|file| file.id == *media));
        if let Some(chosen) = chosen {
            item.media.swap(0, chosen);
        }
    }

    /// `time` is where mpv is in the file, in seconds.
    fn on_position(self: &Rc<Self>, time: f64) {
        let (position, slice_end, segment, auto_skip) = {
            let mut state = self.state.borrow_mut();
            let Some(playing) = state.current.as_mut() else {
                return;
            };
            let position = item_time(time, playing.base);
            // Where the item ends, when it is followed by another in the
            // same file.
            let slice_end = playing
                .loading
                .duration
                .map(|duration| playing.base + duration as f64 / 1000.0)
                .filter(|end| playing.started && time >= *end);
            let now = segment_at(&playing.loading.segments, time);
            let changed = (now != playing.segment).then_some(now);
            playing.segment = now;
            let auto_skip = now.filter(|segment| {
                segment.kind == SegmentKind::Intro
                    && !playing.intro_skipped
                    && time >= segment.start as f64 / 1000.0 + AUTO_SKIP_DELAY
            });
            (position, slice_end, changed, auto_skip)
        };
        self.show_pictures(time);
        if let Some(segment) = segment {
            self.emit(Event::Segment(segment.map(|segment| segment.kind)));
        }
        if let Some(intro) = auto_skip {
            let wanted = Session::current()
                .server()
                .is_some_and(|server| server.skips_intros());
            if let Some(playing) = self.state.borrow_mut().current.as_mut() {
                // Once: who goes back into the intro wants to see it.
                playing.intro_skipped = true;
            }
            if wanted {
                self.set_mpv("playback-time", intro.end as f64 / 1000.0);
                return;
            }
        }
        if let Some(end) = slice_end {
            let file_ends = self
                .mpv
                .get()
                .and_then(|mpv| mpv.get_property::<f64>("duration").ok());
            if file_ends.is_some_and(|file_ends| file_ends > end + SLICE_MARGIN) {
                // The next episode of the file is not this item.
                self.end_with(EndAction::Advance);
                return;
            }
        }

        let (ui, timeline, refresh_queue) = {
            let mut state = self.state.borrow_mut();
            let Some(playing) = state.current.as_mut() else {
                return;
            };
            playing.position = position;
            playing.position_at = Instant::now();
            let ui = playing.started && (position - playing.last_ui_update).abs() > UI_INTERVAL;
            if ui {
                playing.last_ui_update = position;
            }
            let timeline = playing.started
                && (position - playing.last_timeline_update).abs() > TIMELINE_INTERVAL;
            if timeline {
                playing.last_timeline_update = position;
            }
            // Once playback is really under way the server may have extended
            // the queue (the next episodes of a show).
            let refresh_queue = playing.started && position > 1.0 && !playing.queue_refreshed;
            if refresh_queue {
                playing.queue_refreshed = true;
            }
            (ui, timeline, refresh_queue)
        };
        if ui {
            self.emit(Event::Position((position * 1000.0) as u64));
        }
        if timeline {
            self.report_timeline(PlaybackState::Playing);
        }
        if refresh_queue {
            self.refresh_queue();
        }
    }

    fn on_pause(&self, paused: bool) {
        let started = {
            let mut state = self.state.borrow_mut();
            let Some(playing) = state.current.as_mut() else {
                return;
            };
            playing.paused = paused;
            playing.started
        };
        // What was laid ready is told of from the moment it plays.
        if !paused {
            let mut state = self.state.borrow_mut();
            let following = state.following;
            if let Some(playing) = state.current.as_mut() {
                playing.reports = !following;
            }
        }
        if started {
            self.emit(Event::Paused(paused));
            self.report_timeline(if paused {
                PlaybackState::Paused
            } else {
                PlaybackState::Playing
            });
        }
    }

    /// mpv gave up on the file: it could not be opened, or broke off for
    /// good.
    fn on_failure(self: &Rc<Self>, code: impl std::fmt::Display) {
        // What the player of the interface cannot start the way it was
        // given, it may once the server has done more to it.
        #[cfg(page_player)]
        let steps_on = true;
        #[cfg(chosen_player)]
        let steps_on =
            engine::stands_in() || (self.mpv.get().is_some_and(|mpv| mpv.on_page()) && self.converts_rather());
        #[cfg(any(page_player, chosen_player))]
        if steps_on {
            let again = {
                let mut state = self.state.borrow_mut();
                let again = state.current.as_mut().filter(|playing| !playing.started).and_then(|playing| {
                    let next = playing.next_step?;
                    let from = (playing.from - playing.base).max(0.0);
                    playing.end_action = EndAction::Restart((from * 1000.0) as u64);
                    Some((playing.loading.rating_key, next))
                });
                if again.is_some() {
                    state.failed_at = again;
                }
                again
            };
            if let Some((_, next)) = again {
                log::warn!("It could not be played the way it was given ({code}): next is {next:?}");
                self.on_end_file(false);
                return;
            }
        }
        // What it cannot start at all, mpv may: it knows more formats.
        #[cfg(chosen_player)]
        if self.mpv.get().is_some_and(|mpv| mpv.on_page()) && !engine::stands_in() {
            let again = {
                let mut state = self.state.borrow_mut();
                let again = state.current.as_mut().filter(|playing| !playing.started).map(|playing| {
                    let from = (playing.from - playing.base).max(0.0);
                    playing.end_action = EndAction::Restart((from * 1000.0) as u64);
                    playing.loading.rating_key
                });
                if again.is_some() {
                    state.page_failed = again;
                    // mpv starts from the file as it is.
                    state.failed_at = None;
                }
                again
            };
            if again.is_some() {
                log::warn!("The player of the interface could not start it ({code}): mpv plays it");
                self.on_end_file(false);
                return;
            }
        }
        let started = match self.state.borrow().current.as_ref() {
            Some(playing) => playing.started,
            None => {
                log::warn!("mpv error {code}");
                return;
            }
        };
        if started {
            log::warn!("Playback broke off: mpv error {code}");
        } else {
            let detail = format!("mpv error {code}");
            crate::notify::failure(&crate::i18n::gettext("Could not start playback"), &detail);
        }
        self.on_end_file(true);
    }

    fn on_end_file(self: &Rc<Self>, failed: bool) {
        let Some(playing) = self.state.borrow_mut().current.take() else {
            return;
        };
        let (index, length, repeat_all) = {
            let state = self.state.borrow();
            (
                state.index,
                state.queue.as_ref().map_or(0, |queue| queue.items.len()),
                state.repeat_all,
            )
        };
        let next = next_after(playing.end_action, index, length, failed, repeat_all);
        // The player is done with the queue of what ended when nothing
        // follows, and also when what follows is of another queue: one that
        // was started while this played. Its server is told so, or it would
        // list what played as still playing until it gives up on it.
        let left = next.is_some_and(|(index, _)| {
            let state = self.state.borrow();
            let follows = state.queue.as_ref().and_then(|queue| queue.items.get(index));
            another_queue(playing.item.play_queue_item_id, follows.and_then(|item| item.play_queue_item_id))
        });
        self.send_timeline_of(&playing, PlaybackState::Stopped, next.is_none() || left);
        self.end_transcode_session(&playing);
        match next {
            Some((index, mode)) => {
                self.emit(Event::QueueChanged);
                self.start(index, mode);
            }
            None => {
                self.emit(Event::Stopped);
                self.set_following(false);
            }
        }
    }

    // The queue

    fn refresh_queue(self: &Rc<Self>) {
        let (Some(server), Some(id)) = (
            Session::current().server(),
            self.state
                .borrow()
                .queue
                .as_ref()
                .filter(|queue| !queue.is_local())
                .map(|queue| queue.id),
        ) else {
            return;
        };
        let asked = {
            let mut state = self.state.borrow_mut();
            state.told += 1;
            state.told
        };
        let inner = self.clone();
        task::spawn_local(async move {
            match runtime::run(async move { server.refresh_play_queue(id).await }).await {
                Ok(queue) => {
                    let state = inner.state.borrow();
                    // What the server said before a newer answer came is
                    // not how the queue is now; nor is what it says halfway
                    // a change that was made here, whose own answer follows.
                    let overtaken = state.told != asked || state.editing > 0;
                    let another = state.queue.as_ref().map(|queue| queue.id) != Some(id);
                    drop(state);
                    if !overtaken && !another {
                        inner.replace_queue(queue);
                    }
                }
                Err(err) => log::warn!("Could not refresh the play queue: {err}"),
            }
        });
    }
}

/// Why an item was not loaded, in words for the log.
#[derive(Debug)]
enum NotLoaded {
    /// The server knows the item, but no longer has its file.
    FileGone(String),
    Other(String),
}

impl From<String> for NotLoaded {
    fn from(why: String) -> Self {
        Self::Other(why)
    }
}

impl From<&str> for NotLoaded {
    fn from(why: &str) -> Self {
        Self::Other(why.to_owned())
    }
}

impl std::fmt::Display for NotLoaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::FileGone(why) | Self::Other(why)) = self;
        f.write_str(why)
    }
}

/// The subtitle files in the folder of a copy, each with its language as
/// the name of the file tells it (`sub_<language>_<id>.srt`).
fn subtitles_in(dir: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
    let mut found: Vec<(std::path::PathBuf, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().to_str()?.to_owned();
            let language = name.strip_prefix("sub_")?.strip_suffix(".srt")?;
            let language = language.split('_').next()?.to_owned();
            Some((file.path(), language))
        })
        .collect();
    found.sort();
    found
}

/// Seconds into an item for a time in the file it starts at `base` in.
fn item_time(time: f64, base: f64) -> f64 {
    (time - base).max(0.0)
}

/// The intro or credits that `time`, in seconds into the file, falls in.
fn segment_at(segments: &[Segment], time: f64) -> Option<Segment> {
    let time = (time * 1000.0) as u64;
    segments
        .iter()
        .copied()
        .find(|segment| (segment.start..segment.end).contains(&time))
}

/// The formats mpv leaves for a receiver to decode. Lossless DTS goes whole
/// (`dts-hd`); a receiver that only knows the core plays that part of it.
const PASSTHROUGH_FORMATS: &str = "ac3,eac3,dts-hd,truehd";

/// The value of mpv's `audio-spdif` for the setting.
fn passthrough_formats(enabled: bool) -> &'static str {
    if enabled {
        PASSTHROUGH_FORMATS
    } else {
        ""
    }
}

#[cfg_attr(page_player, allow(dead_code))]
/// What mpv 0.42 logs, at its verbose level, when the output refused the
/// sound as it is and it starts decoding instead.
const PASSTHROUGH_REFUSED: &str = "Falling back to PCM output.";

#[cfg_attr(page_player, allow(dead_code))]
/// The formats still to pass on after the output refused the track with
/// `codec` (as mpv names it). Refused lossless DTS is tried once more as its
/// core, which older receivers and optical outputs do take. Never the same
/// as `formats`: mpv only starts again on a change.
fn without_refused(formats: &str, codec: &str) -> String {
    let mut left: Vec<&str> = formats.split(',').filter(|format| !format.is_empty()).collect();
    match left.iter_mut().find(|format| **format == "dts-hd") {
        Some(lossless) if codec == "dts" => *lossless = "dts",
        _ => left.retain(|format| *format != codec),
    }
    let left = left.join(",");
    if left == formats {
        String::new()
    } else {
        left
    }
}

/// A page tells what it cannot play by itself.
#[cfg(page_player)]
fn request_log(_mpv: &Mpv, _level: &std::ffi::CStr) {}

/// The player of the page, which wakes the main loop for what it tells.
#[cfg(page_player)]
fn create_mpv() -> Result<Mpv, engine::Error> {
    Mpv::new(|| {
        if let Some(inner) = PLAYER.with_borrow(Weak::upgrade) {
            inner.drain_events();
        }
    })
}

/// Only mpv has a log to ask for, when it is the one that plays.
#[cfg(chosen_player)]
fn request_log(mpv: &Mpv, level: &std::ffi::CStr) {
    if let Some(mpv) = mpv.playing_mpv() {
        request_mpv_log(mpv, level);
    }
}

#[cfg(not(any(page_player, chosen_player)))]
fn request_log(mpv: &Mpv, level: &std::ffi::CStr) {
    request_mpv_log(mpv, level);
}

#[cfg(not(any(page_player, chosen_player)))]
fn create_mpv() -> Result<Mpv, libmpv2::Error> {
    create_real_mpv()
}

/// Has mpv send its log from `level` on as events; `no` ends that.
#[cfg(not(page_player))]
fn request_mpv_log(mpv: &MadeMpv, level: &std::ffi::CStr) {
    // SAFETY: the handle is valid for as long as `mpv` is borrowed, and
    // `level` is a C string that mpv copies.
    let code = unsafe { libmpv2_sys::mpv_request_log_messages(mpv.ctx.as_ptr(), level.as_ptr()) };
    if code < 0 {
        log::warn!("Could not ask mpv for its log: error {code}");
    }
}

/// Creates the mpv core and makes it wake the main loop for its events.
#[cfg(not(page_player))]
fn create_real_mpv() -> Result<MadeMpv, libmpv2::Error> {
    let mut mpv = MadeMpv::with_initializer(|init| {
        // The interface draws the video itself, through the render API;
        // on Android mpv does, on a surface the interface hands over later,
        // and on Windows too, on a swap chain it makes for the interface.
        #[cfg(not(any(target_os = "android", target_os = "windows")))]
        init.set_property("vo", "libmpv")?;
        #[cfg(target_os = "windows")]
        {
            init.set_property("vo", "null")?;
            init.set_property("gpu-context", "d3d11")?;
            init.set_property("d3d11-output-mode", "composition")?;
        }
        #[cfg(target_os = "android")]
        {
            init.set_property("vo", "null")?;
            init.set_property("gpu-context", "android")?;
            init.set_property("opengl-es", "yes")?;
            init.set_property("ao", "audiotrack,opensles")?;
        }
        init.set_property("keep-open", "yes")?;
        // What does not play is not handed to youtube-dl: it is an address
        // of the server with the token in it. Where mpv finds no such
        // program it also tries to start one, which on Android takes file
        // descriptors of the application along and ends it.
        // An mpv that was built without it does not know the option.
        let _ = init.set_property("ytdl", "no");
        init.set_property("cache", "yes")?;
        // Decode on the GPU where that is known to work, else in software.
        init.set_property("hwdec", "auto-safe")?;
        // Give a server that went quiet half a minute, then try again.
        init.set_property("network-timeout", 30i64)?;
        init.set_property("stream-lavf-o", RECONNECT)?;
        init.set_property("demuxer-lavf-o", RECONNECT)?;
        // `GIRENS_MPV_LOG=v` (or any mpv message level) prints mpv's log.
        if let Ok(level) = std::env::var("GIRENS_MPV_LOG") {
            init.set_property("terminal", "yes")?;
            init.set_property("msg-level", format!("all={level}").as_str())?;
        }
        Ok(())
    })?;
    mpv.disable_deprecated_events()?;
    mpv.observe_property("time-pos", Format::Double, 1)?;
    mpv.observe_property("pause", Format::Flag, 2)?;
    mpv.observe_property("eof-reached", Format::Flag, 3)?;
    mpv.observe_property("track-list/count", Format::Int64, 4)?;
    mpv.observe_property("audio-out-params/format", Format::String, 5)?;

    // mpv calls from its own threads; its events are handled on the main
    // loop.
    let main = task::main_handle();
    let pending = Arc::new(AtomicBool::new(false));
    mpv.set_wakeup_callback(move || {
        if pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = pending.clone();
        main.invoke(move || {
            pending.store(false, Ordering::Release);
            if let Some(inner) = PLAYER.with_borrow(Weak::upgrade) {
                inner.drain_events();
            }
        });
    });
    Ok(mpv)
}


/// A fixed delay before the cursor and controls hide, shared by the views.
pub const CONTROLS_HIDE_DELAY: Duration = Duration::from_secs(3);

/// Whether what plays, told to start at `wanted` seconds, is somewhere else
/// (`at`) once it is ready, and so still has to be sent there. One that
/// cannot tell where it is, is sent.
/// The track of mpv that holds the sound chosen for `item`, in a stream
/// that offers the sound of the file one by one (`in_order`): mpv numbers
/// them from one.
fn audio_to_start_with(item: &Item, in_order: bool) -> Option<i64> {
    if !in_order || item.kind.is_audio() {
        return None;
    }
    let chosen = item.selected_stream(StreamKind::Audio)?;
    item.streams(StreamKind::Audio)
        .position(|stream| stream.id == chosen.id)
        .map(|position| position as i64 + 1)
}

fn starts_elsewhere(at: Option<f64>, wanted: f64) -> bool {
    at.is_none_or(|at| (at - wanted).abs() > START_SLACK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_follows_from_another_queue_ends_the_one_before() {
        let entry = |name: &str| Some(ItemId::new(name));
        assert!(another_queue(entry("q1:3"), entry("q2:1")));
        assert!(!another_queue(entry("q1:3"), entry("q1:4")));
        // A server that does not name the queue in an entry.
        assert!(!another_queue(entry("17"), entry("18")));
        assert!(!another_queue(entry("q1:3"), None));
    }

    fn film_with_sound(chosen: Option<u64>) -> Item {
        use girens_model::model::{Media, Part, Stream};
        let stream = |id: u64, stream_type| Stream {
            id: id.into(),
            stream_type,
            selected: chosen == Some(id),
            ..Stream::default()
        };
        Item {
            kind: ItemKind::Movie,
            media: vec![Media {
                parts: vec![Part {
                    // The video, a subtitle between the sound, as in a file.
                    streams: vec![stream(10, 1), stream(11, 2), stream(12, 3), stream(13, 2)],
                    ..Part::default()
                }],
                ..Media::default()
            }],
            ..Item::default()
        }
    }

    #[test]
    fn the_chosen_sound_is_told_by_its_place_among_the_sound() {
        assert_eq!(audio_to_start_with(&film_with_sound(Some(11)), true), Some(1));
        assert_eq!(audio_to_start_with(&film_with_sound(Some(13)), true), Some(2));
    }

    #[test]
    fn no_sound_is_told_where_none_is_chosen_or_the_order_is_not_known() {
        assert_eq!(audio_to_start_with(&film_with_sound(None), true), None);
        assert_eq!(audio_to_start_with(&film_with_sound(Some(13)), false), None);
        let mut album = film_with_sound(Some(13));
        album.kind = ItemKind::Track;
        assert_eq!(audio_to_start_with(&album, true), None);
    }

    #[test]
    fn what_started_where_it_was_told_to_is_not_sent_there_again() {
        assert!(!starts_elsewhere(Some(1800.0), 1800.0));
        // The picture it can show may be a little before or after.
        assert!(!starts_elsewhere(Some(1799.2), 1800.0));
        assert!(!starts_elsewhere(Some(1800.9), 1800.0));
    }

    #[test]
    fn what_started_elsewhere_or_cannot_tell_is_sent_to_the_start() {
        assert!(starts_elsewhere(Some(0.0), 1800.0));
        assert!(starts_elsewhere(Some(1795.0), 1800.0));
        assert!(starts_elsewhere(None, 1800.0));
    }

    #[test]
    fn surround_sound_is_passed_on_only_when_asked() {
        assert_eq!(passthrough_formats(false), "");
        assert_eq!(passthrough_formats(true), "ac3,eac3,dts-hd,truehd");
    }

    #[test]
    fn a_refused_format_is_left_out_and_lossless_dts_tried_as_its_core() {
        let all = PASSTHROUGH_FORMATS;
        assert_eq!(without_refused(all, "truehd"), "ac3,eac3,dts-hd");
        assert_eq!(without_refused(all, "eac3"), "ac3,dts-hd,truehd");
        assert_eq!(without_refused(all, "dts"), "ac3,eac3,dts,truehd");
        assert_eq!(without_refused("ac3,eac3,dts,truehd", "dts"), "ac3,eac3,truehd");
        // mpv has to see a change, also for a codec that is not in the list.
        assert_eq!(without_refused(all, "aac"), "");
        assert_eq!(without_refused("ac3", "ac3"), "");
    }

    #[test]
    fn a_finished_item_is_followed_by_the_next_until_the_queue_ends() {
        assert_eq!(
            next_after(EndAction::Advance, 0, 3, false, false),
            Some((1, StartMode::Ask))
        );
        assert_eq!(next_after(EndAction::Advance, 2, 3, false, false), None);
    }

    #[test]
    fn a_queue_that_repeats_starts_over_after_its_last_entry() {
        assert_eq!(
            next_after(EndAction::Advance, 2, 3, false, true),
            Some((0, StartMode::Beginning))
        );
        assert_eq!(
            next_after(EndAction::Advance, 0, 3, false, true),
            Some((1, StartMode::Ask))
        );
        // Not when the last one could not be played.
        assert_eq!(next_after(EndAction::Advance, 2, 3, true, true), None);
        assert_eq!(next_after(EndAction::Stop, 2, 3, false, true), None);
    }

    #[test]
    fn a_failed_item_does_not_run_through_the_queue() {
        assert_eq!(next_after(EndAction::Advance, 0, 3, true, false), None);
    }

    #[test]
    fn previous_stops_at_the_start() {
        assert_eq!(
            next_after(EndAction::Previous, 2, 3, false, false),
            Some((1, StartMode::Ask))
        );
        assert_eq!(next_after(EndAction::Previous, 0, 3, false, false), None);
    }

    #[test]
    fn jumping_needs_an_existing_entry() {
        assert_eq!(
            next_after(EndAction::Index(2), 0, 3, false, false),
            Some((2, StartMode::Ask))
        );
        assert_eq!(next_after(EndAction::Index(3), 0, 3, false, false), None);
    }

    #[test]
    fn restart_and_replace_keep_their_start_position() {
        assert_eq!(
            next_after(EndAction::Restart(42_000), 1, 3, false, false),
            Some((1, StartMode::At(42_000)))
        );
        assert_eq!(
            next_after(EndAction::Replace(StartMode::Beginning), 1, 3, false, false),
            Some((1, StartMode::Beginning))
        );
        // A failure of the old file does not cancel what was requested next.
        assert_eq!(
            next_after(EndAction::Replace(StartMode::Resume), 1, 3, true, false),
            Some((1, StartMode::Resume))
        );
    }

    #[test]
    fn stop_ends_playback() {
        assert_eq!(next_after(EndAction::Stop, 0, 3, false, false), None);
    }
    #[test]
    fn an_item_counts_from_where_it_starts_in_its_file() {
        assert_eq!(item_time(12.5, 0.0), 12.5);
        assert_eq!(item_time(192.5, 180.0), 12.5);
        // mpv may report a moment before the start while it seeks there.
        assert_eq!(item_time(179.9, 180.0), 0.0);
    }

    #[test]
    fn a_position_is_in_the_intro_the_credits_or_neither() {
        let segments = [
            Segment {
                kind: SegmentKind::Intro,
                start: 5_000,
                end: 35_000,
            },
            Segment {
                kind: SegmentKind::Outro,
                start: 270_000,
                end: 300_000,
            },
        ];
        let kind = |time| segment_at(&segments, time).map(|segment| segment.kind);
        assert_eq!(kind(4.9), None);
        assert_eq!(kind(5.0), Some(SegmentKind::Intro));
        assert_eq!(kind(34.9), Some(SegmentKind::Intro));
        // The end is where a skip lands: no longer in it.
        assert_eq!(kind(35.0), None);
        assert_eq!(kind(280.0), Some(SegmentKind::Outro));
        assert_eq!(segment_at(&[], 10.0), None);
    }

}
