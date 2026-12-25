//! Finding out what went wrong on a server, for who runs it: the work
//! that kept failing, what is incomplete in the libraries, what the
//! upkeep found, how the conversion of a file stands, why a file is or is
//! not in a library, and the settings a node really runs with. A server
//! has all of this from 6.6 on ([`IsterServer::knows_diagnostics`]).

use girens_model::{Error, ItemId, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::admin::{EndedTranscode, Transcode};
use crate::map::{self, Kind};
use crate::queries;
use crate::server::IsterServer;

/// Work whose handler kept failing, as it waits to be looked at.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadLetter {
    pub id: String,
    /// What kind of work, such as `MovieFoundData`.
    pub event_type: Option<String>,
    /// Where it failed; sending it again sends it back there.
    pub queue: Option<String>,
    pub error_message: Option<String>,
    /// Cut off by the server when long.
    pub stack_trace: Option<String>,
    pub occurred_at: Option<String>,
    /// What the work was about, as the server wrote it down.
    pub payload: Option<String>,
}

/// Which of the failed work is meant: what meets every condition that is
/// set, so everything when none is.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadLetterFilter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
}

/// Something to look for in the libraries that is not as it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsistencyCheck {
    WithoutMetadata,
    WithoutArtwork,
    FilesWithoutStreams,
    DuplicateTmdbIds,
}

impl ConsistencyCheck {
    pub const ALL: [Self; 4] = [
        Self::WithoutMetadata,
        Self::WithoutArtwork,
        Self::FilesWithoutStreams,
        Self::DuplicateTmdbIds,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::WithoutMetadata => "ITEMS_WITHOUT_METADATA",
            Self::WithoutArtwork => "ITEMS_WITHOUT_ARTWORK",
            Self::FilesWithoutStreams => "MEDIA_FILES_WITHOUT_STREAMS",
            Self::DuplicateTmdbIds => "DUPLICATE_TMDB_IDS",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConsistencyItem {
    /// `MOVIE`, `SHOW`, `EPISODE`, `ALBUM`, `BOOK` or `MEDIA_FILE`.
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    pub title: Option<String>,
    /// The path of the file, or the id that is shared.
    pub detail: Option<String>,
}

impl ConsistencyItem {
    /// What the server can be asked to do again for this item, in the
    /// words of [`IsterServer::republish`]; none for a kind it does
    /// nothing again for.
    pub fn event(&self) -> Option<&'static str> {
        Some(match self.kind.as_str() {
            "MOVIE" => "MOVIE_FOUND",
            "SHOW" => "SHOW_FOUND",
            "EPISODE" => "EPISODE_FOUND",
            "ALBUM" => "ALBUM_FOUND",
            "BOOK" => "BOOK_FOUND",
            "MEDIA_FILE" => "MEDIA_FILE_FOUND",
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConsistencyReport {
    /// How many there are in all; `items` may hold fewer.
    pub total: u32,
    #[serde(default)]
    pub items: Vec<ConsistencyItem>,
}

/// What came of asking the server to do something again.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Republished {
    pub published: u32,
    /// The ids the server does not have.
    #[serde(default)]
    pub not_found: Vec<String>,
    /// The ids there is nothing to do again for.
    #[serde(default)]
    pub unsupported: Vec<String>,
}

/// What the last run of an upkeep job made of one directory.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceRun {
    /// `CACHE_CLEANUP` or `MISSING_FILES`.
    pub job: String,
    pub directory_name: String,
    pub node_name: String,
    pub ran_at: String,
    /// Nothing was removed, only counted.
    #[serde(default)]
    pub dry_run: bool,
    /// Files nothing refers to, or what is known of a file that is gone.
    pub affected: u32,
    pub bytes: f64,
    pub kept: u32,
    /// Some of the paths it is about.
    #[serde(default)]
    pub examples: Vec<String>,
    /// Why the run failed, when it did.
    pub error: Option<String>,
}

/// When a job that runs once for all nodes last ran.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledJobRun {
    pub name: String,
    pub last_run_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Maintenance {
    #[serde(default)]
    pub maintenance_runs: Vec<MaintenanceRun>,
    #[serde(default)]
    pub scheduled_job_runs: Vec<ScheduledJobRun>,
}

/// A stretch of pieces, both ends included.
#[derive(Debug, Clone, Deserialize)]
pub struct SegmentRange {
    pub from: u32,
    pub to: u32,
}

/// One of the forms a file is converted into, such as `video_720p`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodeRendition {
    pub rendition: String,
    /// A conversion may begin at any piece.
    #[serde(default)]
    pub seekable: bool,
    /// Every piece is there.
    #[serde(default)]
    pub done: bool,
    /// How many pieces there are to be, when the node knows.
    pub segments_advertised: Option<u32>,
    pub segments_present: u32,
    /// How many are in the store the nodes share, when there is one.
    pub segments_shared: Option<u32>,
    /// The holes among the pieces.
    #[serde(default)]
    pub missing: Vec<SegmentRange>,
    /// Where the conversions that wait or run began.
    #[serde(default)]
    pub active_starts: Vec<u32>,
}

/// How the conversion of one file stands on the node that answered.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodeState {
    pub media_file_id: String,
    pub node_name: String,
    #[serde(default)]
    pub local_files: bool,
    #[serde(default)]
    pub shared_tmp: bool,
    #[serde(default)]
    pub master_playlist: bool,
    /// Why conversions of this file only run from its start, when so.
    pub legacy_timing: Option<String>,
    /// How many players have the file open.
    #[serde(default)]
    pub viewers: u32,
    #[serde(default)]
    pub renditions: Vec<TranscodeRendition>,
    #[serde(default)]
    pub running: Vec<Transcode>,
    /// The newest first.
    #[serde(default)]
    pub ended: Vec<EndedTranscode>,
}

/// A file of an item, to ask the server about.
#[derive(Debug, Clone, Deserialize)]
pub struct MediaFile {
    pub id: String,
    pub path: String,
}

/// A setting a node runs with.
#[derive(Debug, Clone, Deserialize)]
pub struct Property {
    pub name: String,
    /// Hidden by the server when it is a secret.
    pub value: Option<String>,
    /// Where the value comes from: a file, the environment, a flag.
    pub source: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeConfig {
    pub node_name: String,
    pub version: Option<String>,
    #[serde(default)]
    pub properties: Vec<Property>,
}

/// What is at a path on the storage.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredFile {
    #[serde(default)]
    pub exists: bool,
    #[serde(default)]
    pub directory: bool,
    pub size: Option<u64>,
    pub last_modified: Option<String>,
}

/// What a scan makes of a path.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanVerdict {
    /// `PICKED_UP`, `FOLDER_SCANNED`, `FOLDER_NOT_SCANNED`,
    /// `UNSUPPORTED_FILE` or `GAME_TREE_FILE`.
    pub outcome: String,
    /// The first folder on the way down that the scan skips.
    pub pruned_at: Option<String>,
    #[serde(default)]
    pub scanners: Vec<String>,
    /// What was read from the path: a title, a year, a season and so on.
    #[serde(default)]
    pub recognition: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFileRow {
    pub id: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub duration_in_milliseconds: u64,
    /// None when the file was never looked into.
    #[serde(default)]
    pub streams: u32,
    pub date_created: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRow {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub source: Option<String>,
    pub owner_type: Option<String>,
    pub owner_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OtherFileRow {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

/// What the server wrote down for a path: at most one of these.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    pub media_file: Option<MediaFileRow>,
    pub image: Option<ImageRow>,
    pub other_file: Option<OtherFileRow>,
    pub photo_asset_id: Option<String>,
    pub game_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataRow {
    pub language: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub description: bool,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImageCount {
    #[serde(rename = "type")]
    pub kind: String,
    pub count: u32,
}

/// The film, episode, track or book a file belongs to.
#[derive(Debug, Clone, Deserialize)]
pub struct DiagnosedItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    /// One for each language; none when nothing was ever fetched.
    #[serde(default)]
    pub metadata: Vec<MetadataRow>,
    #[serde(default)]
    pub images: Vec<ImageCount>,
}

/// Everything the server knows about one path, from the file on the
/// storage to the item it became.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathDiagnosis {
    pub directory_id: Option<String>,
    pub directory_name: Option<String>,
    pub library_type: Option<String>,
    pub path: Option<String>,
    pub relative_path: Option<String>,
    pub answered_by: Option<String>,
    /// The node that holds the files, and where it is.
    pub serving_node: Option<String>,
    pub serving_node_url: Option<String>,
    /// Whether the node that answered could look at the file itself.
    #[serde(default)]
    pub storage_checked: bool,
    pub file: Option<StoredFile>,
    pub scan: Option<ScanVerdict>,
    pub rows: Option<Rows>,
    pub item: Option<DiagnosedItem>,
    /// Failed work that names the path or what came of it.
    #[serde(default)]
    pub dead_letters: Vec<DeadLetter>,
}

/// The file a diagnosis is asked about.
#[derive(Debug, Clone)]
pub enum Diagnose {
    /// A path as the server stores it.
    Path(String),
    /// A file known by its id.
    MediaFile(String),
}

impl IsterServer {
    /// Whether the server has what this module asks of it, which it does
    /// from 6.6 on. An older one refuses the question.
    pub async fn knows_diagnostics(&self) -> bool {
        let known = self
            .diagnostics_known()
            .get_or_try_init(|| async {
                match self.query::<Value>(queries::KNOWS_DIAGNOSTICS, json!({})).await {
                    Ok(_) => Ok(true),
                    Err(Error::Server(message)) if message.contains("scheduledJobRuns") => Ok(false),
                    // Not known yet; asked again next time.
                    Err(err) => Err(err),
                }
            })
            .await;
        known.is_ok_and(|known| *known)
    }

    /// The work that kept failing, the oldest first; at most `limit`.
    pub async fn dead_letters(&self, limit: u32) -> Result<Vec<DeadLetter>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            dead_letters: Vec<DeadLetter>,
        }
        let answer: Answer = self.query(queries::DEAD_LETTERS, json!({ "limit": limit })).await?;
        Ok(answer.dead_letters)
    }

    /// Has the failed work that `filter` selects tried again. Gives how
    /// many; what fails again is back among the failed work.
    pub async fn replay_dead_letters(&self, filter: &DeadLetterFilter) -> Result<u32> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            replay_dead_letters: u32,
        }
        let answer: Answer = self
            .query(queries::REPLAY_DEAD_LETTERS, json!({ "filter": filter }))
            .await?;
        Ok(answer.replay_dead_letters)
    }

    /// Throws the failed work that `filter` selects away for good. Gives
    /// how many.
    pub async fn discard_dead_letters(&self, filter: &DeadLetterFilter) -> Result<u32> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            discard_dead_letters: u32,
        }
        let answer: Answer = self
            .query(queries::DISCARD_DEAD_LETTERS, json!({ "filter": filter }))
            .await?;
        Ok(answer.discard_dead_letters)
    }

    /// Has the server do again what it does for something it just found:
    /// `event` is what ([`ConsistencyItem::event`]), `ids` for which.
    /// Nothing the server has is thrown away first.
    pub async fn republish(&self, event: &str, ids: &[String]) -> Result<Republished> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            republish_event: Republished,
        }
        let variables = json!({ "event": event, "ids": ids });
        let answer: Answer = self.query(queries::REPUBLISH_EVENT, variables).await?;
        Ok(answer.republish_event)
    }

    /// What is incomplete, in one library or in all; at most `limit`
    /// items.
    pub async fn consistency_report(
        &self,
        check: ConsistencyCheck,
        library: Option<&str>,
        limit: u32,
    ) -> Result<ConsistencyReport> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            consistency_report: ConsistencyReport,
        }
        let variables = json!({ "check": check.name(), "library": library, "limit": limit });
        let answer: Answer = self.query(queries::CONSISTENCY_REPORT, variables).await?;
        Ok(answer.consistency_report)
    }

    /// What the upkeep jobs found last, and when the jobs that run once
    /// for all nodes last ran.
    pub async fn maintenance(&self) -> Result<Maintenance> {
        self.query(queries::MAINTENANCE, json!({})).await
    }

    /// How the conversion of a file stands.
    pub async fn transcode_state(&self, media_file: &str) -> Result<TranscodeState> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            transcode_state: TranscodeState,
        }
        let answer: Answer = self
            .query(queries::TRANSCODE_STATE, json!({ "file": media_file }))
            .await?;
        Ok(answer.transcode_state)
    }

    /// Whether the files of an item of this kind can be asked about.
    pub fn has_media_files(item: ItemId) -> bool {
        matches!(map::split(item), Some((Kind::Movie | Kind::Episode, _)))
    }

    /// The files of a film or an episode.
    pub async fn media_files(&self, item: ItemId) -> Result<Vec<MediaFile>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Holder {
            #[serde(default)]
            media_file: Option<Vec<MediaFile>>,
        }
        let (kind, uuid) = map::split(item).ok_or(Error::NotFound(item))?;
        let (document, field) = match kind {
            Kind::Movie => (queries::MEDIA_FILES_OF_MOVIE, "movieById"),
            Kind::Episode => (queries::MEDIA_FILES_OF_EPISODE, "episodeById"),
            _ => return Err(Error::NotFound(item)),
        };
        let mut answer: Map<String, Value> = self.query(document, json!({ "id": uuid })).await?;
        let holder: Option<Holder> = serde_json::from_value(answer.remove(field).unwrap_or(Value::Null))
            .map_err(|source| Error::Decode {
                url: self.api_url().to_owned(),
                source,
            })?;
        Ok(holder
            .ok_or(Error::NotFound(item))?
            .media_file
            .unwrap_or_default())
    }

    /// How much work the server gave up on and waits to be looked at.
    pub async fn dead_letter_count(&self) -> Result<u32> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            dead_letter_count: u32,
        }
        let answer: Answer = self.query(queries::DEAD_LETTER_COUNT, json!({})).await?;
        Ok(answer.dead_letter_count)
    }

    /// Asks a node something outside GraphQL, as who is signed in.
    pub(crate) async fn admin_call<T: DeserializeOwned>(
        &self,
        post: bool,
        node: Option<&str>,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T> {
        let base = node.unwrap_or(self.api_url()).trim_end_matches('/');
        let mut url = url::Url::parse(&format!("{base}{path}"))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let url = url.to_string();
        let token = self.access_token(None).await?;
        let request = if post {
            self.http().post(&url)
        } else {
            self.http().get(&url)
        };
        let response = request.bearer_auth(&token).send().await?;
        let status = response.status();
        let text = response.text().await?;
        if status == girens_model::http::StatusCode::UNAUTHORIZED || status == girens_model::http::StatusCode::FORBIDDEN {
            return Err(Error::Unauthorized);
        }
        if !status.is_success() {
            // The server tells why in the way of RFC 9457.
            let said = serde_json::from_str::<Value>(&text).ok().and_then(|answer| {
                answer
                    .get("detail")
                    .or_else(|| answer.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            });
            return Err(match said {
                Some(said) => Error::Server(said),
                None => Error::Status { status, url },
            });
        }
        serde_json::from_str(&text).map_err(|source| Error::Decode { url, source })
    }

    /// The settings a node runs with: the one at `node`, or the one the
    /// app talks to.
    pub async fn node_config(&self, node: Option<&str>) -> Result<NodeConfig> {
        self.admin_call(false, node, "/admin/config", &[]).await
    }

    /// Follows a file from the storage to the item it became. Only the
    /// node that holds the file can look at it: when another one
    /// answered, the question goes on to that node.
    pub async fn diagnose_path(&self, about: &Diagnose) -> Result<PathDiagnosis> {
        let query = match about {
            Diagnose::Path(path) => [("path", path.as_str())],
            Diagnose::MediaFile(id) => [("mediaFileId", id.as_str())],
        };
        let first: PathDiagnosis = self
            .admin_call(false, None, "/admin/diagnostics/path", &query)
            .await?;
        if first.storage_checked {
            return Ok(first);
        }
        let Some(node) = first.serving_node_url.clone() else {
            return Ok(first);
        };
        if node.trim_end_matches('/') == self.api_url().trim_end_matches('/') {
            return Ok(first);
        }
        // What the first node knew is better than nothing.
        Ok(self
            .admin_call(false, Some(&node), "/admin/diagnostics/path", &query)
            .await
            .unwrap_or(first))
    }

    /// Has the node at `node` check which files of a directory are gone;
    /// what it finds comes with [`maintenance`](Self::maintenance) once
    /// it is done. `false` when it was checking already.
    pub async fn check_missing_files(&self, node: Option<&str>, directory: &str) -> Result<bool> {
        #[derive(Deserialize)]
        struct Started {
            #[serde(default)]
            started: bool,
        }
        let started: Started = self
            .admin_call(
                true,
                node,
                "/admin/diagnostics/missing-files",
                &[("directoryId", directory)],
            )
            .await?;
        Ok(started.started)
    }
}
