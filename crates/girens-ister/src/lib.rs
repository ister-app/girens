//! A small client for Ister media servers, with exactly what Girens needs.
//!
//! The server speaks GraphQL and leaves signing in to an OpenID Connect
//! provider; what it answers is turned into the items of `girens-model`,
//! under the same operations as the Plex client has.

pub mod account;
pub mod admin;
pub mod artwork;
pub mod auth;
pub mod books;
pub mod diagnostics;
mod presence;
// A browser has no folders to keep copies in or to send files from.
#[cfg(not(target_arch = "wasm32"))]
pub mod download;
pub mod epub;
pub mod history;
pub mod podcasts;
pub mod library_upload;
pub mod live;
pub mod computers;
pub mod local;
pub mod photos;
mod map;
mod queries;
pub mod remote;
#[cfg(not(target_arch = "wasm32"))]
pub mod upload;
mod server;
pub mod views;
mod socket;
mod wire;

pub use map::Labels;
pub use server::{carried_as_it_is, fed_sound, machine_identifier, video_codec, IsterServer, Player, TokenKeeper, User, SUBTITLE_DELAY};

/// The documents sent to the server, for checking them against its schema.
#[doc(hidden)]
pub fn documents() -> &'static [&'static str] {
    queries::ALL
}
