//! When the user played something, on an Ister server: the times a film,
//! an episode or a track was played, which can each be taken back.

use girens_model::ItemId;

use crate::error::BridgeError;
use crate::{server, Bridge};

/// One time something was played.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Play {
    /// What to take it back by.
    pub id: String,
    /// Whether it was played to the end.
    pub finished: bool,
    /// When, in seconds since 1970; `None` when the server wrote a time
    /// that cannot be read.
    pub at: Option<i64>,
    /// The track that was played, in the history of an album or an artist.
    pub track: Option<String>,
    /// The album of that track, in the history of an artist.
    pub album: Option<String>,
    /// The chapter that was listened to, in the history of a book.
    pub chapter: Option<u32>,
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Whether [`Self::play_history`] has something to tell about an item:
    /// only on an Ister server, and only of what is played.
    pub fn has_play_history(&self, id: String) -> bool {
        girens_ister::IsterServer::has_playback_history(ItemId::new(&id))
    }

    /// The times the user played an item, newest first; of an album or an
    /// artist the times any of its tracks was played.
    pub async fn play_history(&self, id: String) -> Result<Vec<Play>, BridgeError> {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Ok(Vec::new());
            };
            let plays = girens_core::runtime::run(async move { ister.playback_history(ItemId::new(&id)).await })
                .await?;
            Ok(plays
                .into_iter()
                .map(|play| Play {
                    id: play.id,
                    finished: play.finished,
                    at: girens_core::util::unix_seconds(&play.at),
                    track: play.track,
                    album: play.album,
                    chapter: play.chapter,
                })
                .collect())
        })
        .await
    }

    /// Takes back one time something was played.
    pub async fn delete_play(&self, play: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server keeps no such history"));
            };
            Ok(girens_core::runtime::run(async move { ister.delete_play(&play).await }).await?)
        })
        .await
    }
}
