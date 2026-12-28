//! A player elsewhere that is steered from here, shown as the player here:
//! what it plays comes as the events of the player and as its state, and
//! what the buttons of the player ask for is done there. An interface so
//! shows one player, whether this device plays, a Chromecast, or another
//! player of the server (see `girens_core::remote::target`).

use std::cell::RefCell;
use std::sync::Arc;
use girens_model::time::{Duration, Instant};

use girens_core::remote::Link;
use girens_core::{runtime, task};
use girens_ister::remote::{Control, PlayState, Repeat, Session};
use girens_model::model;

use crate::player::{PlayerEvent, PlayerState};
use crate::types::{items, Item};
use crate::{Event, Listener};

/// What the steered player plays, as it was last heard.
struct Shown {
    queue: String,
    entry: Option<String>,
    /// Its queue, once that was fetched; only what plays when its queue is
    /// not known.
    items: Vec<model::Item>,
    index: usize,
    /// Whether the interface was told that it plays.
    started: bool,
    paused: bool,
    /// Where it was, from the start of its file, and when that was heard.
    progress: u64,
    heard: Instant,
    volume: Option<i32>,
    repeats: bool,
}

impl Shown {
    fn item(&self) -> Option<&model::Item> {
        self.items.get(self.index)
    }

    /// Where it is now, in what plays: counted on while it plays.
    fn position(&self) -> u64 {
        let on = if self.paused { 0 } else { self.heard.elapsed().as_millis() as u64 };
        let offset = self.item().map_or(0, |item| item.start_offset);
        let end = self.item().and_then(|item| item.duration).filter(|duration| *duration > 0);
        let now = (self.progress + on).saturating_sub(offset);
        end.map_or(now, |end| now.min(end))
    }
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static LISTENER: RefCell<Option<Arc<dyn Listener>>> = const { RefCell::new(None) };
}

fn tell(event: PlayerEvent) {
    if let Some(listener) = LISTENER.with_borrow(Clone::clone) {
        listener.event(Event::Player { event });
    }
}

/// Has `listener` hear what a steered player does, from here on.
pub(crate) fn watch(link: &Link, listener: Arc<dyn Listener>) {
    LISTENER.set(Some(listener));
    link.connect_changed(refresh);
    task::spawn_local(async {
        loop {
            task::sleep(Duration::from_secs(1)).await;
            let position = SHOWN.with_borrow(|shown| {
                shown.as_ref().filter(|shown| shown.started && !shown.paused).map(Shown::position)
            });
            if let Some(position_ms) = position {
                tell(PlayerEvent::Position { position_ms });
            }
        }
    });
}

/// Holds what is shown against what the link knows now.
fn refresh() {
    let Some(link) = Link::current() else {
        return;
    };
    let Some(session) = link.steered_session() else {
        let was = SHOWN.take();
        if was.is_some_and(|shown| shown.started) {
            tell(PlayerEvent::Stopped);
        }
        return;
    };
    let paused = session.play_state == PlayState::Paused;
    let repeats = session.repeat_mode.is_some_and(|mode| mode != Repeat::None);
    let same = SHOWN.with_borrow_mut(|shown| {
        let Some(shown) = shown.as_mut().filter(|shown| shown.queue == session.queue && shown.entry == session.entry)
        else {
            return None;
        };
        let was = (shown.paused, shown.repeats);
        shown.paused = paused;
        shown.repeats = repeats;
        shown.progress = session.progress;
        shown.heard = Instant::now();
        shown.volume = session.volume;
        Some((shown.started, was, shown.position()))
    });
    match same {
        Some((true, was, position_ms)) => {
            if was.0 != paused {
                tell(PlayerEvent::Paused { paused });
            }
            if was.1 != repeats {
                tell(PlayerEvent::RepeatChanged { repeat: repeats });
            }
            tell(PlayerEvent::Position { position_ms });
        }
        // Its queue is still being fetched.
        Some((false, ..)) => {}
        None => {
            SHOWN.set(Some(Shown {
                queue: session.queue.clone(),
                entry: session.entry.clone(),
                items: Vec::new(),
                index: 0,
                started: false,
                paused,
                progress: session.progress,
                heard: Instant::now(),
                volume: session.volume,
                repeats,
            }));
            task::spawn_local(open(link, session));
        }
    }
}

/// Fetches what `session` plays, and tells the interface that it plays.
async fn open(link: Link, session: Session) {
    let queue = if link.knows_queue(&session) { link.queue_of(&session).await.and_then(Result::ok) } else { None };
    let entry = link.entry_of(&session);
    let found = queue.and_then(|queue| {
        let index = queue.items.iter().position(|item| entry.is_some() && item.play_queue_item_id == entry)?;
        Some((queue.items, index))
    });
    let found = match found {
        Some(found) => Some(found),
        // Its queue is not known: what it plays is all there is to show.
        None => match (link.backend(), session.media_id.as_deref().map(girens_model::ItemId::new)) {
            (Some(server), Some(id)) => {
                runtime::run(async move { server.item(id).await }).await.ok().map(|item| (vec![item], 0))
            }
            _ => None,
        },
    };
    let Some((queued, index)) = found else {
        return;
    };
    let told = SHOWN.with_borrow_mut(|shown| {
        // Unless it went on to something else meanwhile.
        let shown = shown.as_mut().filter(|shown| shown.queue == session.queue && shown.entry == session.entry)?;
        shown.items = queued;
        shown.index = index;
        shown.started = true;
        Some((shown.item().map(Item::from)?, shown.paused, shown.position()))
    });
    if let Some((item, paused, position_ms)) = told {
        // The picture is on the other player: here it only sounds, as with
        // a Chromecast.
        tell(PlayerEvent::Started { item, video: false });
        tell(PlayerEvent::QueueChanged);
        tell(PlayerEvent::Paused { paused });
        tell(PlayerEvent::Position { position_ms });
    }
}

/// The steered player as the player here, while it plays something.
pub(crate) fn state() -> Option<PlayerState> {
    SHOWN.with_borrow(|shown| {
        let shown = shown.as_ref().filter(|shown| shown.started)?;
        Some(PlayerState {
            current: shown.item().map(Item::from),
            playing: true,
            paused: shown.paused,
            position_ms: shown.position(),
            queue: items(&shown.items),
            queue_index: shown.index as u32,
            shuffled: false,
            has_next: shown.index + 1 < shown.items.len(),
            has_previous: shown.index > 0,
            speed: 1.0,
            muted: false,
            volume: shown.volume.unwrap_or(100),
            passed_through: false,
            following: false,
            audio_streams: Vec::new(),
            subtitle_streams: Vec::new(),
            versions: Vec::new(),
            chapters: Vec::new(),
        })
    })
}

/// What a button of the player asks for, in the words of a player here.
pub(crate) enum Asked {
    PlayPause,
    Pause,
    Resume,
    Stop,
    Next,
    Previous,
    SeekBy(i32),
    SeekTo(u64),
    Index(u32),
    Volume(i32),
    Repeat(bool),
}

/// Has the steered player do what was asked. Tells whether there is one:
/// when not, it is for the player here to do.
pub(crate) fn ask(asked: Asked) -> bool {
    let Some(link) = Link::current() else {
        return false;
    };
    let Some(session) = link.steered_session() else {
        // A player that is steered and idle has nothing to do it to, and
        // the player here is not what the user means either.
        return link.steers();
    };
    let (paused, position, offset, item) = SHOWN.with_borrow(|shown| match shown {
        Some(shown) => (
            shown.paused,
            shown.position(),
            shown.item().map_or(0, |item| item.start_offset),
            match asked {
                Asked::Index(index) => shown.items.get(index as usize).cloned(),
                _ => None,
            },
        ),
        None => (session.play_state == PlayState::Paused, session.progress, 0, None),
    });
    let control = match asked {
        Asked::PlayPause if paused => Control::Play,
        Asked::PlayPause | Asked::Pause => Control::Pause,
        Asked::Resume => Control::Play,
        Asked::Stop => Control::Stop,
        Asked::Next => Control::Next,
        Asked::Previous => Control::Previous,
        Asked::SeekBy(seconds) => {
            Control::Seek((position as i64 + i64::from(seconds) * 1000).max(0) as u64 + offset)
        }
        Asked::SeekTo(position) => Control::Seek(position + offset),
        Asked::Index(_) => {
            if let Some(item) = item {
                link.skip_to(&session, &item);
            }
            return true;
        }
        Asked::Volume(volume) => Control::Volume(volume.clamp(0, 100)),
        Asked::Repeat(true) => Control::Repeat(Repeat::One),
        Asked::Repeat(false) => Control::Repeat(Repeat::None),
    };
    // Shown at once, as a player here does; the other player tells when it
    // did otherwise.
    match &control {
        Control::Play | Control::Pause => {
            let pauses = matches!(control, Control::Pause);
            SHOWN.with_borrow_mut(|shown| {
                if let Some(shown) = shown {
                    shown.progress = shown.position() + offset;
                    shown.heard = Instant::now();
                    shown.paused = pauses;
                }
            });
            tell(PlayerEvent::Paused { paused: pauses });
        }
        Control::Seek(to) => {
            SHOWN.with_borrow_mut(|shown| {
                if let Some(shown) = shown {
                    shown.progress = *to;
                    shown.heard = Instant::now();
                }
            });
            tell(PlayerEvent::Position { position_ms: to.saturating_sub(offset) });
        }
        Control::Volume(volume) => {
            SHOWN.with_borrow_mut(|shown| {
                if let Some(shown) = shown {
                    shown.volume = Some(*volume);
                }
            });
        }
        _ => {}
    }
    link.control(&session, control);
    true
}
