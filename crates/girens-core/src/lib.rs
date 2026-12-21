//! What Girens does apart from its windows: the accounts that are signed
//! in, what is kept on disk, playback, downloads and remote control.
//!
//! Nothing here knows the toolkit the windows are drawn with. What differs
//! per platform (where files go, how settings and tokens are kept, the main
//! loop) is handed in by the application through [`host`].

pub mod backend;
pub mod host;
pub mod runtime;
pub mod store;
pub mod util;
