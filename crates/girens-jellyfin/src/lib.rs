//! A Jellyfin server, as far as Girens uses one.
//!
//! What the server tells is mapped onto the items of `girens-model`. The
//! play queue is kept here: the server has none of its own.

pub mod auth;
mod client;
mod map;
mod playback;
mod queue;
mod server;
mod wire;

pub use client::ClientInfo;
pub use server::{JellyfinServer, User};
