//! Where the interface plays, with the player of the system: on iOS and
//! macOS always, on Android when that player is chosen instead of mpv. It
//! stands in for mpv as the page of a browser does (see
//! `girens_core::player::engine`).

use std::rc::Rc;
use std::sync::Arc;

use girens_core::player::engine::{self, Told, Value};

use crate::Bridge;

/// The value of a property of the player.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum PlayerValue {
    Flag { value: bool },
    Int { value: i64 },
    Double { value: f64 },
    Text { value: String },
}

impl From<Value> for PlayerValue {
    fn from(value: Value) -> Self {
        match value {
            Value::Flag(value) => Self::Flag { value },
            Value::Int(value) => Self::Int { value },
            Value::Double(value) => Self::Double { value },
            Value::Text(value) => Self::Text { value },
        }
    }
}

impl From<PlayerValue> for Value {
    fn from(value: PlayerValue) -> Self {
        match value {
            PlayerValue::Flag { value } => Self::Flag(value),
            PlayerValue::Int { value } => Self::Int(value),
            PlayerValue::Double { value } => Self::Double(value),
            PlayerValue::Text { value } => Self::Text(value),
        }
    }
}

/// What plays in the interface, spoken to in the words of mpv: the
/// properties and commands the player of the core uses (`pause`,
/// `playback-time`, `speed`, `volume`, `mute`, `aid`, `sid`, `loadfile`,
/// `stop`, `sub-add` and so on). What it does not know it lets pass.
/// `start` is set before `loadfile`, to the seconds at which what is loaded
/// starts or to `none`: one that starts there spares the server the
/// beginning; one that does not is sent there once it is ready.
///
/// Called from the thread of the core: answer at once, from what is known,
/// and hand what touches the player over to its own thread.
#[uniffi::export(with_foreign)]
pub trait PagePlayer: Send + Sync {
    fn set(&self, name: String, value: PlayerValue);
    fn get(&self, name: String) -> Option<PlayerValue>;
    /// Gives why it failed, or nothing when it went well.
    fn command(&self, name: String, args: Vec<String>) -> Option<String>;
}

/// What the player of the interface tells, as mpv would.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum PlayerTold {
    /// One of `time-pos` (seconds), `pause`, `eof-reached` and
    /// `track-list/count` changed.
    Property { name: String, value: PlayerValue },
    /// Playback goes on after loading or seeking.
    PlaybackRestart,
    /// What played was let go of, after `stop` or a new `loadfile`.
    EndFile,
    /// What was loaded cannot be played, or broke off for good.
    Failed { reason: String },
}

struct Playing(Arc<dyn PagePlayer>);

impl engine::Page for Playing {
    fn set(&self, name: &str, value: Value) {
        self.0.set(name.to_owned(), value.into());
    }

    fn get(&self, name: &str) -> Option<Value> {
        self.0.get(name.to_owned()).map(Into::into)
    }

    fn command(&self, name: &str, args: &[&str]) -> Result<(), String> {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect();
        match self.0.command(name.to_owned(), args) {
            None => Ok(()),
            Some(why) => Err(why),
        }
    }
}

#[uniffi::export]
impl Bridge {
    /// Hands in what plays in the interface, before the first playback.
    pub fn set_page_player(&self, player: Arc<dyn PagePlayer>) {
        self.main.invoke(move || engine::set_page(Rc::new(Playing(player))));
    }

    /// The player of the interface tells that something happened.
    pub fn player_told(&self, told: PlayerTold) {
        let told = match told {
            PlayerTold::Property { name, value } => Told::Property {
                name,
                value: value.into(),
            },
            PlayerTold::PlaybackRestart => Told::PlaybackRestart,
            PlayerTold::EndFile => Told::EndFile,
            PlayerTold::Failed { reason } => Told::Failed(reason),
        };
        self.main.invoke(move || engine::tell(told));
    }
}
