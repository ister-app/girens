//! Sending photos and videos of this device to the photos of the user.
//!
//! A file is announced with its size and its SHA-256, sent in pieces to
//! the node that takes photos, and closed. The server says how far it got,
//! so that a piece that was lost on the way is sent again and no more.

use std::io::SeekFrom;
use std::path::Path;
use std::time::Duration;

use girens_model::{Error, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::server::IsterServer;

/// What became of a file that was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uploaded {
    Added,
    /// The server had it already.
    Duplicate,
}

/// How far the server is with a file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct State {
    id: Option<String>,
    status: Option<String>,
    received_bytes: u64,
    chunk_size: Option<u64>,
    duplicate: bool,
}

impl State {
    fn done(&self) -> bool {
        self.duplicate || self.status.as_deref() == Some("COMPLETED")
    }
}

/// A refusal of a piece: with `continue_at` the server says where it wants
/// to go on, `transient` is worth another try.
struct Refused {
    error: Error,
    continue_at: Option<u64>,
    transient: bool,
}

/// The piece the server asks for when it names none.
const PIECE: u64 = 8 * 1024 * 1024;
/// How often a piece is tried again before the upload gives up.
const TRIES: u32 = 4;

fn io(path: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.display().to_string(),
        source,
    }
}

/// The SHA-256 of a file, in hexadecimal.
pub async fn sha256_of(path: &Path) -> Result<String> {
    let mut file = tokio::fs::File::open(path).await.map_err(io(path))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).await.map_err(io(path))?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

impl IsterServer {
    async fn upload_call(&self, url: &str, body: girens_model::http::Body, json: bool) -> std::result::Result<State, Refused> {
        let hard = |error: Error| Refused {
            error,
            continue_at: None,
            transient: false,
        };
        let token = self.access_token(None).await.map_err(hard)?;
        let kind = if json { "application/json" } else { "application/octet-stream" };
        let response = self
            .http()
            .post(url)
            .bearer_auth(&token)
            .header(girens_model::http::header::CONTENT_TYPE, kind)
            .body(body)
            .send()
            .await
            .map_err(|err| Refused {
                error: err.into(),
                continue_at: None,
                transient: true,
            })?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let answer: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(serde_json::from_value(answer).unwrap_or_default());
        }
        let said = answer
            .get("detail")
            .or_else(|| answer.get("message"))
            .and_then(Value::as_str);
        Err(Refused {
            error: match said {
                Some(said) => Error::Server(said.to_owned()),
                None => Error::Status {
                    status,
                    url: url.to_owned(),
                },
            },
            continue_at: (status == girens_model::http::StatusCode::CONFLICT)
                .then(|| answer.get("receivedBytes").and_then(Value::as_u64))
                .flatten(),
            transient: status.is_server_error() || status == girens_model::http::StatusCode::TOO_MANY_REQUESTS,
        })
    }

    /// Sends the photo or video in the file at `path` to the photos of the
    /// user, into `album` when one is named. `name` is what the file is
    /// called; `taken_ms` when it was made, as far as the device knows:
    /// that decides the folder the server files it in.
    pub async fn upload_photo(
        &self,
        path: &Path,
        name: &str,
        taken_ms: Option<i64>,
        album: Option<&str>,
    ) -> Result<Uploaded> {
        self.upload_from(path, name, taken_ms, album, None).await
    }

    /// Like [`Self::upload_photo`], for the backup of this device: `asset`
    /// is what the device knows the photo by, which the server keeps with
    /// the name of this device, so that it can tell later what of the
    /// device it has.
    pub async fn backup_photo(&self, path: &Path, name: &str, taken_ms: Option<i64>, asset: &str) -> Result<Uploaded> {
        self.upload_from(path, name, taken_ms, None, Some(asset)).await
    }

    async fn upload_from(
        &self,
        path: &Path,
        name: &str,
        taken_ms: Option<i64>,
        album: Option<&str>,
        asset: Option<&str>,
    ) -> Result<Uploaded> {
        let node = self
            .photo_config()
            .await?
            .upload_node_url
            .ok_or_else(|| Error::Server("the server takes no photos".into()))?;
        let base = format!("{}/photo-upload", node.trim_end_matches('/'));
        let size = tokio::fs::metadata(path).await.map_err(io(path))?.len();
        let mut announced = json!({
            "fileName": name,
            "size": size,
            "sha256": sha256_of(path).await?,
        });
        if let Some(album) = album {
            announced["albumId"] = json!(album);
        }
        if let Some(taken) = taken_ms {
            announced["takenAtEpochMs"] = json!(taken);
        }
        if let (Some(asset), Some(device)) = (asset, self.device_id()) {
            announced["deviceId"] = json!(device);
            announced["deviceAssetId"] = json!(asset);
        }
        let mut state = self
            .upload_call(&format!("{base}/files"), announced.to_string().into(), true)
            .await
            .map_err(|refused| refused.error)?;
        if state.duplicate {
            return Ok(Uploaded::Duplicate);
        }
        if state.done() {
            return Ok(Uploaded::Added);
        }
        let id = state
            .id
            .clone()
            .ok_or_else(|| Error::Server("the server gave the upload no name".into()))?;

        let mut file = tokio::fs::File::open(path).await.map_err(io(path))?;
        let mut offset = state.received_bytes;
        let mut failures = 0;
        while offset < size {
            let length = (size - offset).min(state.chunk_size.filter(|size| *size > 0).unwrap_or(PIECE));
            let mut piece = vec![0u8; length as usize];
            file.seek(SeekFrom::Start(offset)).await.map_err(io(path))?;
            file.read_exact(&mut piece).await.map_err(io(path))?;
            let url = format!("{base}/files/{id}/chunk?offset={offset}");
            match self.upload_call(&url, piece.into(), false).await {
                Ok(now) => {
                    offset = now.received_bytes.max(offset + length);
                    state = now;
                    failures = 0;
                }
                Err(Refused {
                    continue_at: Some(at), ..
                }) if at != offset && at <= size => offset = at,
                Err(refused) => {
                    failures += 1;
                    if !refused.transient || failures >= TRIES {
                        return Err(refused.error);
                    }
                    tokio::time::sleep(Duration::from_secs(1 << failures)).await;
                }
            }
        }
        let closed = self
            .upload_call(&format!("{base}/files/{id}/complete"), "{}".into(), true)
            .await
            .map_err(|refused| refused.error)?;
        Ok(if closed.duplicate {
            Uploaded::Duplicate
        } else {
            Uploaded::Added
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_hash_of_a_file_is_that_of_its_bytes() {
        let dir = std::env::temp_dir().join(format!("girens-upload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_of(&path).await.unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_answer_of_the_server_says_when_a_file_is_done() {
        let state: State = serde_json::from_str(r#"{"id":"u1","status":"ACTIVE","receivedBytes":10,"chunkSize":4}"#).unwrap();
        assert!(!state.done());
        assert_eq!((state.received_bytes, state.chunk_size), (10, Some(4)));
        let state: State = serde_json::from_str(r#"{"id":null,"duplicate":true}"#).unwrap();
        assert!(state.done());
        let state: State = serde_json::from_str(r#"{"id":"u1","status":"COMPLETED"}"#).unwrap();
        assert!(state.done());
    }
}
