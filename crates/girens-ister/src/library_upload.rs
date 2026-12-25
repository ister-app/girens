//! Sending files into a library, for who runs the server: a show, an
//! album under its artist, a folder full of artists.
//!
//! The server first tells what it would make of every file, before any of
//! it is sent. Then the files go in pieces to the node that has the
//! directory; the server says how far it got, so that after a connection
//! that broke the upload goes on where it was.

use girens_model::{Error, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::server::IsterServer;

/// A directory of a library that files can be sent to.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Directory {
    pub id: String,
    pub name: String,
    pub library_id: String,
    pub library_name: String,
    /// `MOVIE`, `SHOW`, `MUSIC` and so on.
    pub library_type: String,
    /// Where it is: a folder of the server, or `s3://bucket/prefix`.
    pub path: Option<String>,
    pub node_name: Option<String>,
    /// The node the files are sent to.
    pub node_url: Option<String>,
    /// How much room is left, where the server can tell.
    pub free_bytes: Option<u64>,
    /// Whether the server may write there at all.
    pub writable: bool,
}

/// A file of the folder that is sent: where it is in that folder, with
/// `/` between the parts, and how large it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub relative_path: String,
    pub size: u64,
}

/// What is sent and where it goes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub directory_id: String,
    /// The folder of the directory it goes under; none for its root.
    pub target_parent: Option<String>,
    /// What the folder is called on the server; without a name what is
    /// in it lands right under [`Plan::target_parent`].
    pub root_name: Option<String>,
    /// Whether a file that is there already is replaced.
    pub overwrite: bool,
    pub entries: Vec<Entry>,
}

/// What the server made of the name of a file. Only what its kind of
/// library has is given.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Recognition {
    pub kind: Option<String>,
    pub title: Option<String>,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episodes: Option<Vec<i32>>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub disc: Option<i32>,
    pub track: Option<i32>,
    pub author: Option<String>,
    pub book: Option<String>,
    pub chapter: Option<i32>,
    pub series: Option<String>,
    pub volume: Option<f64>,
    pub platform: Option<String>,
}

/// What would become of one file.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewEntry {
    pub relative_path: String,
    pub target_path: Option<String>,
    #[serde(default)]
    pub size: u64,
    /// `RECOGNISED`, `IGNORED`, `EXISTS`, `BUSY`, `INVALID` or `DUPLICATE`.
    pub status: String,
    /// Why it is ignored: `UNSUPPORTED_FILE`, `FOLDER_NOT_SCANNED` or
    /// `GAME_INCOMPLETE`.
    pub ignore_reason: Option<String>,
    pub detail: Option<String>,
    pub recognition: Option<Recognition>,
}

/// A folder the upload makes or adds to at the top, and what the server
/// takes it for: `SHOW`, `ARTIST`, `ALBUM` and so on.
#[derive(Debug, Clone, Deserialize)]
pub struct PreviewRoot {
    pub name: String,
    pub level: Option<String>,
    #[serde(default)]
    pub existing: bool,
}

/// What the server would do with a [`Plan`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub library_type: String,
    #[serde(default)]
    pub roots: Vec<PreviewRoot>,
    #[serde(default)]
    pub entries: Vec<PreviewEntry>,
    /// How much would really be sent.
    #[serde(default)]
    pub upload_bytes: u64,
    #[serde(default)]
    pub upload_files: u32,
}

/// How far the server is with one file of an upload.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    pub file_id: String,
    pub relative_path: String,
    pub target_path: Option<String>,
    pub size: u64,
    /// How large a piece the server wants.
    pub chunk_size: u64,
    #[serde(default)]
    pub received_bytes: u64,
    /// `PENDING`, `UPLOADING`, `COMPLETED`, `SKIPPED` or `FAILED`.
    pub status: String,
}

impl FileState {
    /// Whether there is still something of it to send.
    pub fn open(&self) -> bool {
        matches!(self.status.as_str(), "PENDING" | "UPLOADING")
    }
}

/// An upload the server takes files for.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub session_id: String,
    /// `ACTIVE`, `COMPLETED`, `ABORTED` or `EXPIRED`.
    pub status: String,
    #[serde(default)]
    pub files: Vec<FileState>,
    /// What is not sent, and why.
    #[serde(default)]
    pub skipped: Vec<PreviewEntry>,
}

/// Where a file goes on after a piece.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Received {
    #[serde(default)]
    pub received_bytes: u64,
    #[serde(default)]
    pub status: Option<String>,
}

/// Why the server did not take a piece.
#[derive(Debug)]
pub enum Refused {
    /// The server is somewhere else in the file: go on there.
    ContinueAt(u64),
    /// Worth another try in a moment: too busy, or the connection broke.
    Later(Error),
    Never(Error),
}

impl Refused {
    pub fn into_error(self) -> Error {
        match self {
            Refused::ContinueAt(_) => Error::Server("the server lost track of the upload".into()),
            Refused::Later(error) | Refused::Never(error) => error,
        }
    }
}

enum Body {
    None,
    Json(String),
    Bytes(Vec<u8>),
}

impl IsterServer {
    /// Asks the uploads of a node something; gives the answer with whether
    /// the server took it.
    async fn library_upload_call(
        &self,
        post: bool,
        node: Option<&str>,
        path: &str,
        body: Body,
    ) -> std::result::Result<(girens_model::http::StatusCode, String, String), Error> {
        let base = node.unwrap_or(self.api_url()).trim_end_matches('/');
        let url = format!("{base}/library-upload{path}");
        let token = self.access_token(None).await?;
        let request = if post { self.http().post(&url) } else { self.http().get(&url) };
        let request = match body {
            Body::None => request,
            Body::Json(text) => request.header(girens_model::http::header::CONTENT_TYPE, "application/json").body(text),
            Body::Bytes(bytes) => request
                .header(girens_model::http::header::CONTENT_TYPE, "application/octet-stream")
                .body(bytes),
        };
        let response = request.bearer_auth(&token).send().await?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        Ok((status, text, url))
    }

    async fn library_upload_json<T: DeserializeOwned>(
        &self,
        post: bool,
        node: Option<&str>,
        path: &str,
        body: Body,
    ) -> Result<T> {
        let (status, text, url) = self.library_upload_call(post, node, path, body).await?;
        if !status.is_success() {
            return Err(refusal(status, &text, url));
        }
        serde_json::from_str(&text).map_err(|source| Error::Decode { url, source })
    }

    /// The directories files can be sent to: of one library, or of all.
    pub async fn upload_directories(&self, library: Option<&str>) -> Result<Vec<Directory>> {
        let path = match library {
            Some(library) => format!("/directories?libraryId={library}"),
            None => "/directories".to_owned(),
        };
        self.library_upload_json(false, None, &path, Body::None).await
    }

    /// What the server would make of every file of `plan`, before any of
    /// it is sent. `node` is [`Directory::node_url`].
    pub async fn upload_preview(&self, node: Option<&str>, plan: &Plan) -> Result<Preview> {
        let body = Body::Json(serde_json::to_string(plan).unwrap_or_default());
        self.library_upload_json(true, node, "/preview", body).await
    }

    /// Has the server take the files of `plan`.
    pub async fn start_upload(&self, node: Option<&str>, plan: &Plan) -> Result<Session> {
        let body = Body::Json(serde_json::to_string(plan).unwrap_or_default());
        self.library_upload_json(true, node, "/sessions", body).await
    }

    /// How far an upload is, to go on with it.
    pub async fn upload_session(&self, node: Option<&str>, session: &str) -> Result<Session> {
        self.library_upload_json(false, node, &format!("/sessions/{session}"), Body::None).await
    }

    /// Stops an upload; what was sent of unfinished files is thrown away.
    pub async fn abort_upload(&self, node: Option<&str>, session: &str) -> Result<Session> {
        self.library_upload_json(true, node, &format!("/sessions/{session}/abort"), Body::None)
            .await
    }

    /// Sends the piece of a file that starts at `offset`.
    pub async fn upload_piece(
        &self,
        node: Option<&str>,
        session: &str,
        file: &str,
        offset: u64,
        piece: Vec<u8>,
    ) -> std::result::Result<Received, Refused> {
        let path = format!("/sessions/{session}/files/{file}/chunk?offset={offset}");
        let (status, text, url) = self
            .library_upload_call(true, node, &path, Body::Bytes(piece))
            .await
            .map_err(|error| match error {
                Error::Unauthorized => Refused::Never(error),
                error => Refused::Later(error),
            })?;
        if status.is_success() {
            return serde_json::from_str(&text).map_err(|source| Refused::Never(Error::Decode { url, source }));
        }
        let answer: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status == girens_model::http::StatusCode::CONFLICT {
            if let Some(at) = answer.get("receivedBytes").and_then(Value::as_u64) {
                return Err(Refused::ContinueAt(at));
            }
        }
        let error = refusal(status, &text, url);
        Err(
            if status == girens_model::http::StatusCode::TOO_MANY_REQUESTS
                || (status.is_server_error() && status != girens_model::http::StatusCode::INSUFFICIENT_STORAGE)
            {
                Refused::Later(error)
            } else {
                Refused::Never(error)
            },
        )
    }

    /// Closes a file all pieces of which were sent: the server puts it in
    /// its place and looks at it.
    pub async fn complete_upload(&self, node: Option<&str>, session: &str, file: &str) -> Result<Received> {
        let path = format!("/sessions/{session}/files/{file}/complete");
        self.library_upload_json(true, node, &path, Body::None).await
    }
}

/// Why the server refused, in its own words where it gave them.
fn refusal(status: girens_model::http::StatusCode, text: &str, url: String) -> Error {
    if status == girens_model::http::StatusCode::UNAUTHORIZED || status == girens_model::http::StatusCode::FORBIDDEN {
        return Error::Unauthorized;
    }
    let said = serde_json::from_str::<Value>(text).ok().and_then(|answer| {
        answer
            .get("detail")
            .or_else(|| answer.get("message"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    });
    match said {
        Some(said) => Error::Server(said),
        None => Error::Status { status, url },
    }
}

/// Sending from the files of this device.
#[cfg(not(target_arch = "wasm32"))]
mod files {
    use std::io::SeekFrom;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncSeekExt};

    use super::*;

    /// How often a piece is tried again before the upload gives up.
    const TRIES: u32 = 5;

    fn io(path: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
        move |source| Error::Io {
            path: path.display().to_string(),
            source,
        }
    }

    /// The files in a folder and below it, each with where it is in the
    /// folder, by name. Hidden files are left out: the server refuses
    /// them. A file gives itself, under its own name.
    pub fn entries_of(folder: &Path) -> Result<Vec<(Entry, PathBuf)>> {
        fn walk(folder: &Path, within: &str, found: &mut Vec<(Entry, PathBuf)>) -> Result<()> {
            let mut children: Vec<_> = std::fs::read_dir(folder)
                .map_err(io(folder))?
                .filter_map(|child| child.ok())
                .collect();
            children.sort_by_key(|child| child.file_name());
            for child in children {
                let name = child.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let path = child.path();
                let relative = if within.is_empty() { name } else { format!("{within}/{name}") };
                // What a link points at counts, as a file manager shows it.
                let about = std::fs::metadata(&path).map_err(io(&path))?;
                if about.is_dir() {
                    walk(&path, &relative, found)?;
                } else if about.is_file() {
                    found.push((
                        Entry {
                            relative_path: relative,
                            size: about.len(),
                        },
                        path,
                    ));
                }
            }
            Ok(())
        }
        let about = std::fs::metadata(folder).map_err(io(folder))?;
        if about.is_file() {
            let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            return Ok(vec![(
                Entry {
                    relative_path: name,
                    size: about.len(),
                },
                folder.to_owned(),
            )]);
        }
        let mut found = Vec::new();
        walk(folder, "", &mut found)?;
        Ok(found)
    }

    impl IsterServer {
        /// Sends what is left of one file of an upload from `path` and
        /// closes it. `sent` hears how many bytes the server has after
        /// every piece; when it says `false` the upload stops there, to
        /// go on later.
        pub async fn upload_file(
            &self,
            node: Option<&str>,
            session: &str,
            file: &FileState,
            path: &Path,
            mut sent: impl FnMut(u64) -> bool,
        ) -> Result<()> {
            if !file.open() {
                return Ok(());
            }
            let mut source = tokio::fs::File::open(path).await.map_err(io(path))?;
            let size = file.size;
            let piece_size = file.chunk_size.max(1);
            let mut offset = file.received_bytes.min(size);
            let mut failures = 0;
            while offset < size {
                let length = (size - offset).min(piece_size);
                let mut piece = vec![0u8; length as usize];
                source.seek(SeekFrom::Start(offset)).await.map_err(io(path))?;
                source.read_exact(&mut piece).await.map_err(io(path))?;
                match self.upload_piece(node, session, &file.file_id, offset, piece).await {
                    Ok(now) => {
                        offset = now.received_bytes.max(offset + length).min(size);
                        failures = 0;
                        if !sent(offset) {
                            return Ok(());
                        }
                    }
                    Err(Refused::ContinueAt(at)) if at != offset && at <= size => offset = at,
                    Err(Refused::Never(error)) => return Err(error),
                    Err(refused) => {
                        failures += 1;
                        if failures >= TRIES {
                            return Err(refused.into_error());
                        }
                        tokio::time::sleep(Duration::from_secs(1 << failures)).await;
                    }
                }
            }
            self.complete_upload(node, session, &file.file_id).await?;
            Ok(())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use files::entries_of;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_told_as_the_server_reads_it() {
        let plan = Plan {
            directory_id: "d1".into(),
            target_parent: Some("Artist".into()),
            root_name: None,
            overwrite: false,
            entries: vec![Entry {
                relative_path: "Album/01.flac".into(),
                size: 5,
            }],
        };
        let told = serde_json::to_value(&plan).unwrap();
        assert_eq!(told["directoryId"], "d1");
        assert_eq!(told["targetParent"], "Artist");
        assert!(told["rootName"].is_null());
        assert_eq!(told["entries"][0]["relativePath"], "Album/01.flac");
    }

    #[test]
    fn a_session_tells_what_is_left_to_send() {
        let session: Session = serde_json::from_str(
            r#"{"sessionId":"s","status":"ACTIVE","directoryId":"d","overwrite":false,
                "files":[{"fileId":"f1","relativePath":"a.mkv","targetPath":"Show/a.mkv","size":10,"chunkSize":4,
                          "receivedBytes":4,"status":"UPLOADING"},
                         {"fileId":"f2","relativePath":"b.mkv","size":3,"chunkSize":4,"receivedBytes":3,"status":"COMPLETED"}],
                "skipped":[{"relativePath":"notes.txt","size":1,"status":"IGNORED","ignoreReason":"UNSUPPORTED_FILE"}]}"#,
        )
        .unwrap();
        assert!(session.files[0].open());
        assert!(!session.files[1].open());
        assert_eq!(session.skipped[0].ignore_reason.as_deref(), Some("UNSUPPORTED_FILE"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_files_of_a_folder_are_named_within_it() {
        let dir = std::env::temp_dir().join(format!("girens-library-upload-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Season 1")).unwrap();
        std::fs::write(dir.join("Season 1/e2.mkv"), b"22").unwrap();
        std::fs::write(dir.join("Season 1/e1.mkv"), b"1").unwrap();
        std::fs::write(dir.join(".hidden"), b"x").unwrap();
        let found = entries_of(&dir).unwrap();
        let told: Vec<(&str, u64)> = found.iter().map(|(entry, _)| (entry.relative_path.as_str(), entry.size)).collect();
        assert_eq!(told, [("Season 1/e1.mkv", 1), ("Season 1/e2.mkv", 2)]);
        let single = entries_of(&dir.join("Season 1/e1.mkv")).unwrap();
        assert_eq!(single[0].0.relative_path, "e1.mkv");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
