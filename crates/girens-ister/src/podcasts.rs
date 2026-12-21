//! Following podcasts: finding one in the directory the server asks,
//! having the server follow its feed, and letting it go again. Only who
//! runs the server may.

use girens_model::{Error, ItemId, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::map::{self, Kind};
use crate::queries;
use crate::server::IsterServer;
use crate::wire;

/// A podcast the directory knows, to follow by its feed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: Option<String>,
    pub author: Option<String>,
    pub feed_url: String,
    pub artwork_url: Option<String>,
}

impl IsterServer {
    /// The podcasts the directory has for some words.
    pub async fn search_podcast_directory(&self, term: &str) -> Result<Vec<Found>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            search_podcast_directory: Vec<Found>,
        }
        let answer: Answer = self
            .query(queries::SEARCH_PODCAST_DIRECTORY, json!({ "term": term }))
            .await?;
        Ok(answer.search_podcast_directory)
    }

    /// Has the server follow the feed at `feed`; the podcast it became.
    pub async fn subscribe_podcast(&self, feed: &str) -> Result<ItemId> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            subscribe_podcast: wire::Id,
        }
        let answer: Answer = self
            .query(queries::SUBSCRIBE_PODCAST, json!({ "feed": feed }))
            .await?;
        Ok(map::id(Kind::Podcast, &answer.subscribe_podcast.id))
    }

    /// Stops following a podcast: the server forgets it and its episodes.
    pub async fn unsubscribe_podcast(&self, podcast: ItemId) -> Result<()> {
        let Some((Kind::Podcast, uuid)) = map::split(podcast) else {
            return Err(Error::NotFound(podcast));
        };
        let _: Value = self
            .query(queries::UNSUBSCRIBE_PODCAST, json!({ "id": uuid }))
            .await?;
        Ok(())
    }
}
