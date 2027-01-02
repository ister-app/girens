//! What Girens does apart from its windows: the accounts that are signed
//! in, what is kept on disk, playback, downloads and remote control.
//!
//! Nothing here knows the toolkit the windows are drawn with. What differs
//! per platform (where files go, how settings and tokens are kept, the main
//! loop) is handed in by the application through [`host`].

// Callbacks are kept in `RefCell<Option<Box<dyn Fn(..)>>>` slots.
#![allow(clippy::type_complexity)]

pub mod backend;
pub mod covers;
#[cfg(debug_assertions)]
pub mod debug;
pub mod diagnostics;
pub mod host;
pub mod i18n;
/// On a computer only: a phone, a television and a browser run no server.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub mod helper;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub mod local_server;
pub mod notify;
pub mod player;
pub mod remote;
pub mod runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod search_data;
pub mod secrets;
pub mod session;
pub mod shelf;
pub mod store;
pub mod sync;
pub mod task;
pub mod upload;
pub mod util;
