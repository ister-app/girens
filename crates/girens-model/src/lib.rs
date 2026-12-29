//! What Girens shows and plays, whichever server it comes from.

mod de;
mod error;
mod id;
pub mod http;
pub mod model;
pub mod net;
pub mod plays;
mod queue;
pub mod subtitles;
pub mod time;

pub use error::{Error, Result};
pub use id::ItemId;
pub use queue::{entry_before, insert_entry, move_entry, remove_entry, PlayQueue};

/// What a user played and rated of a library: what its page suggests.
#[derive(Debug, Clone, Default)]
pub struct Discover {
    pub recently_played: Vec<model::Item>,
    pub most_played: Vec<model::Item>,
    pub highest_rated: Vec<model::Item>,
}

/// One of the lists of tracks on the page of an artist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtistList {
    MostPlayed,
    RecentlyPlayed,
    HighestRated,
    RecentlyAdded,
}

/// What an artist's page shows besides the artist's own albums.
#[derive(Debug, Clone, Default)]
pub struct ArtistDiscover {
    /// Tracks, the ones the user played most first.
    pub most_played: Vec<model::Item>,
    /// Tracks, the one the user played last first.
    pub recently_played: Vec<model::Item>,
    /// Tracks, the one the user rated highest first.
    pub highest_rated: Vec<model::Item>,
    /// Tracks, the one that came to the library last first.
    pub recently_added: Vec<model::Item>,
    /// Albums of others the artist is on.
    pub appears_on: Vec<model::Item>,
    /// The films and series the artist is in, as a person of their cast:
    /// each once, the newest first.
    pub credits: Vec<Credit>,
    /// The books the artist wrote, the newest first.
    pub books: Vec<model::Item>,
}

/// A film or a series someone is in.
#[derive(Debug, Clone)]
pub struct Credit {
    pub item: model::Item,
    /// Who the person plays in it.
    pub role: Option<String>,
    /// In how many episodes of a series the person is, when the server
    /// tells them apart; `0` when it does not.
    pub episodes: u32,
}

impl Credit {
    /// The credits for `items` of a server that tells no more than that
    /// the person is in them.
    pub fn plain(items: Vec<model::Item>) -> Vec<Self> {
        items.into_iter().map(|item| Self { item, role: None, episodes: 0 }).collect()
    }
}

impl ArtistDiscover {
    pub fn is_empty(&self) -> bool {
        self.most_played.is_empty()
            && self.recently_played.is_empty()
            && self.highest_rated.is_empty()
            && self.recently_added.is_empty()
            && self.appears_on.is_empty()
            && self.credits.is_empty()
            && self.books.is_empty()
    }
}

/// A slice of a longer list.
#[derive(Debug, Clone)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Position of the first item in the whole list.
    pub offset: u32,
    /// Size of the whole list.
    pub total: u32,
}

/// What a player tells the server about the item it has open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
}
