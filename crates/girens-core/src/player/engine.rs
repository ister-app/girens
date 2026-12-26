//! What stands in for mpv in a browser: the page plays, with the element
//! for video or sound it has, and is spoken to in the words of mpv, so
//! that the player is the same everywhere.
//!
//! The page takes the properties and commands the player uses (`pause`,
//! `playback-time`, `speed`, `volume`, `mute`, `aid`, `sid`, `loadfile`,
//! `stop`, `sub-add` and so on; what it does not know it lets pass), and
//! tells what happens with [`tell`]. `start` is set before `loadfile`, to
//! the seconds at which what is loaded starts or to `none`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;

/// The value of a property.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Flag(bool),
    Int(i64),
    Double(f64),
    Text(String),
}

/// What plays in the page. Used from the one thread there is.
pub trait Page {
    fn set(&self, name: &str, value: Value);
    fn get(&self, name: &str) -> Option<Value>;
    fn command(&self, name: &str, args: &[&str]) -> Result<(), String>;
}

/// What the page tells, as mpv would.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// One of `time-pos` (seconds), `pause`, `eof-reached` and
    /// `track-list/count` changed.
    Property { name: String, value: Value },
    /// Playback goes on after loading or seeking.
    PlaybackRestart,
    /// What played was let go of, after `stop` or a new `loadfile`.
    EndFile,
    /// What was loaded cannot be played, or broke off for good.
    Failed(String),
}

thread_local! {
    static PAGE: RefCell<Option<Rc<dyn Page>>> = const { RefCell::new(None) };
    static TOLD: RefCell<VecDeque<Told>> = const { RefCell::new(VecDeque::new()) };
    static WAKE: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static WAKING: Cell<bool> = const { Cell::new(false) };
}

/// Hands in what plays in the page, before the first playback.
pub fn set_page(page: Rc<dyn Page>) {
    PAGE.set(Some(page));
}

/// Called by the page when something happens. The player hears it soon,
/// not within this call.
pub fn tell(told: Told) {
    TOLD.with_borrow_mut(|queue| queue.push_back(told));
    if WAKING.replace(true) {
        return;
    }
    crate::task::spawn_local(async {
        WAKING.set(false);
        if let Some(wake) = WAKE.with_borrow(Clone::clone) {
            wake();
        }
    });
}

#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a property can be set to.
pub trait SetData {
    fn value(self) -> Value;
}

impl SetData for bool {
    fn value(self) -> Value {
        Value::Flag(self)
    }
}

impl SetData for i64 {
    fn value(self) -> Value {
        Value::Int(self)
    }
}

impl SetData for f64 {
    fn value(self) -> Value {
        Value::Double(self)
    }
}

impl SetData for &str {
    fn value(self) -> Value {
        Value::Text(self.to_owned())
    }
}

/// What a property can be read as.
pub trait GetData: Sized {
    fn read(value: Value) -> Option<Self>;
}

impl GetData for bool {
    fn read(value: Value) -> Option<Self> {
        match value {
            Value::Flag(flag) => Some(flag),
            _ => None,
        }
    }
}

impl GetData for i64 {
    fn read(value: Value) -> Option<Self> {
        match value {
            Value::Int(number) => Some(number),
            Value::Double(number) => Some(number as i64),
            _ => None,
        }
    }
}

impl GetData for f64 {
    fn read(value: Value) -> Option<Self> {
        match value {
            Value::Double(number) => Some(number),
            Value::Int(number) => Some(number as f64),
            _ => None,
        }
    }
}

impl GetData for String {
    fn read(value: Value) -> Option<Self> {
        match value {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// The player of the page, by the name the rest knows it under.
pub struct Mpv {
    page: Rc<dyn Page>,
}

impl Mpv {
    /// `wake` is called, on the main loop, when the page told something.
    pub fn new(wake: impl Fn() + 'static) -> Result<Self, Error> {
        let page = PAGE
            .with_borrow(Clone::clone)
            .ok_or_else(|| Error("the page has no player".into()))?;
        WAKE.set(Some(Rc::new(wake)));
        Ok(Self { page })
    }

    pub fn set_property<T: SetData>(&self, name: &str, value: T) -> Result<(), Error> {
        self.page.set(name, value.value());
        Ok(())
    }

    pub fn get_property<T: GetData>(&self, name: &str) -> Result<T, Error> {
        self.page
            .get(name)
            .and_then(T::read)
            .ok_or_else(|| Error(format!("no property {name}")))
    }

    pub fn command(&self, name: &str, args: &[&str]) -> Result<(), Error> {
        self.page.command(name, args).map_err(Error)
    }

    /// The next thing the page told, if any.
    pub fn next_told(&self) -> Option<Told> {
        TOLD.with_borrow_mut(VecDeque::pop_front)
    }
}
