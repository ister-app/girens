//! The pictures of an item, for who runs the server to choose between:
//! the ones the server has and the ones the source of its descriptions
//! offers besides. One of a kind is the one that shows.

use girens_model::{Error, ItemId, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::map::{self, Kind};
use crate::queries;
use crate::server::IsterServer;

/// A picture that could be the cover or the background of an item.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// What to choose it by, see [`IsterServer::choose_artwork`].
    pub key: String,
    /// Where it is: on the server, as the pictures of an item are named
    /// (see [`IsterServer::image_url`]), or a small version on the web.
    pub url: String,
    /// Whether the server has it already.
    pub stored: bool,
    /// Whether who runs the server chose it.
    pub selected: bool,
    /// Whether who runs the server added it, by sending a picture or by
    /// taking one out of the video: only such a picture can be removed.
    pub added: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// The language of what is written on it, ISO 639-3.
    pub language: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    id: String,
    #[serde(default)]
    selected: bool,
    source_uri: Option<String>,
    source: Option<String>,
    language: Option<String>,
    directory: crate::wire::Directory,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Offered {
    preview_url: String,
    source_uri: String,
    width: Option<u32>,
    height: Option<u32>,
    language: Option<String>,
}

fn kind_of(background: bool) -> &'static str {
    if background {
        "BACKGROUND"
    } else {
        "COVER"
    }
}

/// The item as the artwork calls name it; none for what has no artwork
/// to choose.
fn target(item: ItemId) -> Result<Value> {
    let (kind, uuid) = map::split(item).ok_or(Error::NotFound(item))?;
    let name = match kind {
        Kind::Movie => "movieId",
        Kind::Show => "showId",
        Kind::Episode => "episodeId",
        Kind::Album => "albumId",
        Kind::Artist => "personId",
        Kind::Book => "bookId",
        Kind::Podcast => "podcastId",
        _ => return Err(Error::NotFound(item)),
    };
    Ok(json!({ name: uuid }))
}

impl IsterServer {
    /// Whether the artwork of an item of this kind can be chosen.
    pub fn has_artwork(item: ItemId) -> bool {
        target(item).is_ok()
    }

    /// The pictures there are for the cover or the background of an item:
    /// first the ones the server has, then what is offered besides.
    pub async fn artwork(&self, item: ItemId, background: bool) -> Result<Vec<Candidate>> {
        #[derive(Deserialize)]
        struct Candidates {
            current: Vec<Stored>,
            remote: Vec<Offered>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            image_candidates: Candidates,
        }
        let variables = json!({ "target": target(item)?, "type": kind_of(background) });
        let answer: Answer = self.query(queries::IMAGE_CANDIDATES, variables).await?;
        let found = answer.image_candidates;
        let known: Vec<String> = found.current.iter().filter_map(|image| image.source_uri.clone()).collect();
        let stored = found.current.into_iter().map(|image| Candidate {
            url: format!(
                "{}/images/{}/download",
                image.directory.serving_node.url.trim_end_matches('/'),
                image.id
            ),
            key: format!("image:{}", image.id),
            stored: true,
            selected: image.selected,
            added: image.source.as_deref() == Some("USER"),
            width: None,
            height: None,
            language: image.language,
        });
        // What the server has already is listed once, as its own.
        let offered = found
            .remote
            .into_iter()
            .filter(|image| !known.contains(&image.source_uri))
            .map(|image| Candidate {
                key: format!("remote:{}", image.source_uri),
                url: image.preview_url,
                stored: false,
                selected: false,
                added: false,
                width: image.width,
                height: image.height,
                language: image.language,
            });
        Ok(stored.chain(offered).collect())
    }

    /// Has the picture with this [`Candidate::key`] show for the item;
    /// one the server does not have yet is fetched first.
    pub async fn choose_artwork(&self, item: ItemId, background: bool, key: &str) -> Result<()> {
        let _: Value = match key.split_once(':') {
            Some(("image", id)) => self.query(queries::SELECT_IMAGE, json!({ "id": id })).await?,
            Some(("remote", source)) => {
                let variables = json!({ "target": target(item)?, "type": kind_of(background), "source": source });
                self.query(queries::SELECT_REMOTE_IMAGE, variables).await?
            }
            _ => return Err(Error::NotFound(item)),
        };
        Ok(())
    }

    /// Has the picture in `bytes` show for the item. `mime` is what it is:
    /// `image/jpeg`, `image/png` or `image/webp`.
    pub async fn upload_artwork(&self, item: ItemId, background: bool, mime: &str, bytes: Vec<u8>) -> Result<()> {
        let target = target(item)?;
        let (name, uuid) = target
            .as_object()
            .and_then(|fields| fields.iter().next())
            .and_then(|(name, uuid)| Some((name.as_str(), uuid.as_str()?)))
            .ok_or(Error::NotFound(item))?;
        let mut url = url::Url::parse(&format!("{}/artwork/upload", self.api_url().trim_end_matches('/')))?;
        url.query_pairs_mut().append_pair("type", kind_of(background)).append_pair(name, uuid);
        let url = url.to_string();
        let token = self.access_token(None).await?;
        let response = self
            .http()
            .post(&url)
            .bearer_auth(&token)
            .header(girens_model::http::header::CONTENT_TYPE, mime)
            .body(bytes)
            .send()
            .await?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let text = response.text().await.unwrap_or_default();
        let said = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|answer| answer.get("detail").and_then(Value::as_str).map(str::to_owned));
        Err(match said {
            Some(said) => Error::Server(said),
            None => Error::Status { status, url },
        })
    }

    /// Whether a picture for this item can be taken out of its video.
    pub fn has_frame_artwork(item: ItemId) -> bool {
        matches!(map::split(item), Some((Kind::Movie | Kind::Episode, _)))
    }

    /// Has what the video of the item shows at `position_ms` show for it:
    /// of the file `file` (see [`IsterServer::media_files`]), or of its
    /// first without one.
    pub async fn frame_artwork(
        &self,
        item: ItemId,
        background: bool,
        file: Option<&str>,
        position_ms: u64,
    ) -> Result<()> {
        let file = match file {
            Some(file) => file.to_owned(),
            None => self.media_files(item).await?.into_iter().next().ok_or(Error::NotFound(item))?.id,
        };
        let variables = json!({
            "target": target(item)?,
            "type": kind_of(background),
            "file": file,
            "position": position_ms.min(i32::MAX as u64),
        });
        let _: Value = self.query(queries::SELECT_VIDEO_FRAME, variables).await?;
        Ok(())
    }

    /// Removes a picture who runs the server added, by its
    /// [`Candidate::key`]; see [`Candidate::added`].
    pub async fn delete_artwork(&self, key: &str) -> Result<()> {
        let Some(("image", id)) = key.split_once(':') else {
            return Err(Error::Server("only a picture that was added can be removed".into()));
        };
        let _: Value = self.query(queries::DELETE_IMAGE, json!({ "id": id })).await?;
        Ok(())
    }

    /// Leaves the choice to the server again.
    pub async fn reset_artwork(&self, item: ItemId, background: bool) -> Result<()> {
        let variables = json!({ "target": target(item)?, "type": kind_of(background) });
        let _: Value = self.query(queries::CLEAR_SELECTED_IMAGE, variables).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_named_by_its_kind() {
        assert_eq!(target(map::id(Kind::Movie, "m1")).unwrap(), json!({ "movieId": "m1" }));
        assert_eq!(target(map::id(Kind::Artist, "p1")).unwrap(), json!({ "personId": "p1" }));
        assert!(target(map::id(Kind::Track, "t1")).is_err());
        assert!(!IsterServer::has_artwork(map::id(Kind::Playlist, "x")));
    }
}
