//! When the user played something: every time for a film, an episode or a
//! track, and for an album or an artist every time one of its tracks was
//! played. A play can be taken back.

use girens_model::{Error, ItemId, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::map::{self, Kind};
use crate::queries;
use crate::server::IsterServer;
use crate::wire;

/// One time something was played.
#[derive(Debug, Clone, PartialEq)]
pub struct Play {
    /// What to take it back by, see [`IsterServer::delete_play`].
    pub id: String,
    /// Whether it was played to the end.
    pub finished: bool,
    /// When, as the server writes it (ISO 8601).
    pub at: String,
    /// The track that was played, in the history of an album or an artist.
    pub track: Option<String>,
    /// The album of that track, in the history of an artist.
    pub album: Option<String>,
    /// The chapter that was listened to, in the history of a book.
    pub chapter: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    #[serde(default)]
    watched: bool,
    updated_at: String,
    chapter: Option<Chapter>,
    track: Option<wire::Track>,
}

#[derive(Deserialize)]
struct Chapter {
    number: u32,
}

impl IsterServer {
    /// The times the user played an item, newest first. Of an album or an
    /// artist: the times any of its tracks was played.
    pub async fn playback_history(&self, id: ItemId) -> Result<Vec<Play>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            #[serde(alias = "trackPlaybackHistory")]
            playback_history: Vec<Entry>,
        }
        let (kind, uuid) = map::split(id).ok_or(Error::NotFound(id))?;
        let scope = match kind {
            Kind::Album => Some("ALBUM"),
            Kind::Artist => Some("ARTIST"),
            _ => None,
        };
        let answer: Answer = match scope {
            Some(scope) => {
                self.query(queries::TRACK_PLAYBACK_HISTORY, json!({ "scope": scope, "id": uuid }))
                    .await?
            }
            None => {
                let media = match kind {
                    Kind::Movie => "MOVIE",
                    Kind::Episode => "EPISODE",
                    Kind::Track => "TRACK",
                    Kind::Book => "BOOK",
                    Kind::Chapter => "CHAPTER",
                    Kind::PodcastEpisode => "PODCAST_EPISODE",
                    _ => return Err(Error::NotFound(id)),
                };
                self.query(queries::PLAYBACK_HISTORY, json!({ "type": media, "id": uuid }))
                    .await?
            }
        };
        let context = self.context();
        Ok(answer
            .playback_history
            .into_iter()
            .map(|entry| {
                let track = entry.track.as_ref().map(|track| context.track(track));
                Play {
                    id: entry.id,
                    finished: entry.watched,
                    at: entry.updated_at,
                    // An album is one album already: only an artist's plays say which.
                    album: track
                        .as_ref()
                        .filter(|_| scope == Some("ARTIST"))
                        .and_then(|track| track.parent_title.clone()),
                    track: track.map(|track| track.title),
                    chapter: entry.chapter.map(|chapter| chapter.number),
                }
            })
            .collect())
    }

    /// Whether the history of an item of this kind can be asked for.
    pub fn has_playback_history(id: ItemId) -> bool {
        matches!(
            map::split(id),
            Some((
                Kind::Movie
                    | Kind::Episode
                    | Kind::Track
                    | Kind::Book
                    | Kind::Chapter
                    | Kind::PodcastEpisode
                    | Kind::Album
                    | Kind::Artist,
                _
            ))
        )
    }

    /// Takes back one time something was played.
    pub async fn delete_play(&self, play: &str) -> Result<()> {
        let _: Value = self.query(queries::DELETE_WATCH_STATUS, json!({ "id": play })).await?;
        Ok(())
    }
}
