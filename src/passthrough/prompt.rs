//! Tells why surround sound is not passed on, with a button that sets the
//! sound output up for it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::pulse::{self, Held};
use super::{classify, Cause, Stream};
use crate::i18n::{gettext, gettext_f};
use crate::player::{Event, Player};
use girens_model::ItemId;

/// How long the output gets to take the sound as it is, once it was set up
/// for it, before other sound gets it back.
const SETTLE: Duration = Duration::from_secs(5);

/// How long the sound server gets to let go of what played before.
const LET_GO: Duration = Duration::from_millis(800);

/// How often an item is offered again to an output that should take it.
const TRIES: u8 = 2;

thread_local! {
    static PROMPT: RefCell<Weak<Prompt>> = const { RefCell::new(Weak::new()) };
}

struct Prompt {
    player: Player,
    /// The item that was told about: once is enough.
    told: Cell<Option<ItemId>>,
    /// The item that was offered to the output again, and how often.
    tried: Cell<(Option<ItemId>, u8)>,
    /// Offers the sound to the output again in a moment.
    again: RefCell<Option<glib::SourceId>>,
    /// The sound of other programs that is off the output for now.
    held: RefCell<Option<Held>>,
    /// Looks whether the sound is passed on, a while after it should be.
    check: RefCell<Option<glib::SourceId>>,
}

/// Has the window tell when `player` could not pass its sound on.
pub fn setup(player: &Player) {
    let prompt = Rc::new(Prompt {
        player: player.clone(),
        told: Cell::new(None),
        tried: Cell::default(),
        again: RefCell::default(),
        held: RefCell::default(),
        check: RefCell::default(),
    });
    PROMPT.set(Rc::downgrade(&prompt));
    // A run that did not end well may have left other programs without
    // their output.
    gio::spawn_blocking(pulse::clean_up);

    let refused = prompt.clone();
    player.connect_passthrough_refused(move |codec| refused.clone().on_refused(codec));
    // The player keeps what listens to it, for as long as Girens runs.
    player.connect(move |event| prompt.on_event(event));
    if let Some(application) = gio::Application::default() {
        application.connect_shutdown(|_| release());
    }
}

/// Gives other programs their sound output back, when Girens had it to
/// itself.
pub fn release() {
    if let Some(prompt) = PROMPT.with_borrow(Weak::upgrade) {
        prompt.release();
    }
}

impl Prompt {
    fn on_refused(self: Rc<Self>, codec: &str) {
        let item = self.player.current_item().map(|item| item.rating_key);
        // While it is about to be offered again, this is of the try before.
        if item.is_none() || self.again.borrow().is_some() {
            return;
        }
        let codec = codec.to_owned();
        glib::spawn_future_local(async move {
            let output = match gio::spawn_blocking(pulse::look).await {
                Ok(Ok(output)) => output,
                Ok(Err(err)) => return log::info!("Could not ask the sound server: {err}"),
                Err(_) => return,
            };
            let cause = classify(&output, &codec);
            log::info!("{codec} was not passed on: {cause:?}, the output: {output:?}");
            let playing = self.player.current_item().map(|item| item.rating_key);
            if playing != item {
                return;
            }
            if cause == Cause::JustLeft {
                return self.try_again(item);
            }
            if self.told.get() == item {
                return;
            }
            let (text, button) = match &cause {
                Cause::EncoderProfile { .. } => (
                    gettext("The sound output turns everything into Dolby Digital, so surround sound is not passed through"),
                    Some(gettext("Change Output")),
                ),
                Cause::SinkBusy { streams } => (busy_text(streams), Some(gettext("Pass Through Anyway"))),
                Cause::CodecsOff { formats: Some(_), .. } => (
                    gettext("Dolby and DTS are switched off for this sound output"),
                    Some(gettext("Switch On")),
                ),
                Cause::CodecsOff { formats: None, .. } => (
                    gettext("Dolby and DTS are switched off for this sound output. Allow them in PulseAudio Volume Control, under Output Devices › Advanced."),
                    None,
                ),
                Cause::JustLeft | Cause::Unknown => return,
            };
            self.told.set(item);
            let prompt = self.clone();
            let sink = output.sink_name;
            let act = move || prompt.clone().act(cause.clone(), sink.clone());
            // `GIRENS_DEBUG_PASSTHROUGH=act` presses the button, a moment
            // after the message is there.
            #[cfg(debug_assertions)]
            if std::env::var("GIRENS_DEBUG_PASSTHROUGH").as_deref() == Ok("act") {
                let act = act.clone();
                glib::timeout_add_local_once(Duration::from_secs(3), act);
            }
            crate::notify::offer(&text, button.as_deref(), act);
        });
    }

    /// Does what the button of the message stands for.
    fn act(self: Rc<Self>, cause: Cause, sink: String) {
        glib::spawn_future_local(async move {
            let done = match cause {
                Cause::EncoderProfile { card, profile } => {
                    let set = gio::spawn_blocking(move || pulse::set_profile(card, &profile)).await;
                    flatten(set).map(|()| {
                        Some(gettext("The sound output now leaves surround sound as it is, and stays that way"))
                    })
                }
                Cause::CodecsOff { sink, formats: Some(formats) } => {
                    let set = gio::spawn_blocking(move || pulse::allow_formats(sink, &formats)).await;
                    flatten(set).map(|()| None)
                }
                Cause::SinkBusy { streams } => {
                    let streams: Vec<u32> = streams.iter().map(|stream| stream.index).collect();
                    let held = gio::spawn_blocking(move || pulse::hold(&sink, &streams)).await;
                    flatten(held).map(|held| {
                        // One that is still there is of an earlier item.
                        self.release();
                        self.held.replace(Some(held));
                        Some(gettext("Other apps are silent until this has played"))
                    })
                }
                Cause::CodecsOff { formats: None, .. } | Cause::JustLeft | Cause::Unknown => return,
            };
            match done {
                Ok(told) => {
                    if let Some(text) = told {
                        crate::notify::message(&text);
                    }
                    // The sound server needs a moment to have the output so.
                    glib::timeout_future(Duration::from_millis(500)).await;
                    self.player.retry_passthrough();
                    self.clone().check_later();
                }
                Err(err) => {
                    log::warn!("Could not set the sound output up: {err}");
                    crate::notify::message(&gettext("Could not change the sound output"));
                }
            }
        });
    }

    /// Offers the sound of `item` to the output once more, when by then it
    /// is still decoded here. Not forever: every try is heard.
    fn try_again(self: Rc<Self>, item: Option<ItemId>) {
        let tries = match self.tried.get() {
            (tried, tries) if tried == item => tries,
            _ => 0,
        };
        if tries >= TRIES || self.again.borrow().is_some() {
            return;
        }
        let prompt = self.clone();
        let again = glib::timeout_add_local_once(LET_GO, move || {
            prompt.again.replace(None);
            let playing = prompt.player.current_item().map(|item| item.rating_key);
            if playing == item && !prompt.player.sound_passed_through() {
                prompt.tried.set((item, tries + 1));
                prompt.player.retry_passthrough();
            }
        });
        self.again.replace(Some(again));
    }

    fn on_event(self: &Rc<Self>, event: &Event) {
        if self.held.borrow().is_none() {
            return;
        }
        match event {
            Event::Stopped => self.release(),
            // What plays next may have sound that needs no output of its own.
            Event::Started { .. } | Event::PassedThrough(false) => self.clone().check_later(),
            _ => {}
        }
    }

    /// Other sound stays off the output only while it is of use: when the
    /// sound is not passed on after a while, it gets the output back.
    fn check_later(self: Rc<Self>) {
        let prompt = Rc::downgrade(&self);
        let check = glib::timeout_add_local_once(SETTLE, move || {
            let Some(prompt) = prompt.upgrade() else { return };
            prompt.check.replace(None);
            if !prompt.player.sound_passed_through() {
                prompt.release();
            }
        });
        if let Some(earlier) = self.check.replace(Some(check)) {
            earlier.remove();
        }
    }

    /// Puts the sound of other programs back on the output. This waits for
    /// the sound server, so that it is done before Girens is gone.
    fn release(&self) {
        if let Some(check) = self.check.take() {
            check.remove();
        }
        if let Some(held) = self.held.take() {
            pulse::release(held);
        }
    }
}

/// What a thread that waited for the sound server came back with.
fn flatten<T>(result: Result<Result<T, String>, Box<dyn std::any::Any + Send>>) -> Result<T, String> {
    result.unwrap_or_else(|_| Err("the thread failed".into()))
}

/// Names the programs that play on the output.
fn busy_text(streams: &[Stream]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for stream in streams {
        if !stream.name.is_empty() && !names.contains(&stream.name.as_str()) {
            names.push(&stream.name);
        }
    }
    match names.as_slice() {
        [one] => gettext_f(
            "Surround sound is not passed through while {} uses the sound output",
            &[one],
        ),
        [one, other] => gettext_f(
            "Surround sound is not passed through while {0} and {1} use the sound output",
            &[one, other],
        ),
        _ => gettext("Surround sound is not passed through while other apps use the sound output"),
    }
}
