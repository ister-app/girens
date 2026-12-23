//! What only someone who runs the server may see and do: which libraries
//! there are and who sees them, who uses the server, having it look at
//! its files again, and what it is busy with.

use girens_model::{Error, ItemId, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use girens_model::time::Duration;

use crate::live::{Subscription, Update};
use crate::map::{self, Kind};
use crate::queries;
use crate::server::IsterServer;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: String,
    pub name: String,
    /// `MOVIE`, `SHOW`, `MUSIC` and so on.
    #[serde(rename = "type")]
    pub kind: String,
    /// Whether everybody sees it; otherwise only who was let in.
    #[serde(default)]
    pub visible_to_all: bool,
}

/// Someone who signed in to the server at least once.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    #[serde(default)]
    pub is_admin: bool,
    /// The libraries not everybody sees that this user was let into.
    #[serde(default)]
    pub granted_libraries: Vec<Library>,
}

/// A computer that holds files of the server and hands them out.
#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub url: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub nodes: Vec<Node>,
}

/// Something a node is working on.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Processing {
    pub queue: String,
    pub event_type: String,
    pub started_at: String,
    /// The file or the title that is worked on, once known.
    pub subject: Option<String>,
    /// Which part of the work: `probe`, `crop` and the like.
    pub step: Option<String>,
    /// The show, film, album or library it belongs to.
    pub context: Option<String>,
}

/// The connections a node has to the database.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbPool {
    pub max: u32,
    pub active: u32,
    pub idle: u32,
    /// Above zero when every connection was taken and something waited.
    pub waiting: u32,
    /// The most of each since the report before.
    pub peak_active: u32,
    pub peak_waiting: u32,
}

/// What a node tells of itself. A node from before 6.6 leaves out the
/// build, FFmpeg and the pool.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    pub hostname: Option<String>,
    pub started_at: Option<String>,
    pub version: Option<String>,
    /// `-1` when the node could not tell.
    pub ffmpeg_major_version: Option<i32>,
    pub db_pool: Option<DbPool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeActivity {
    pub node_name: String,
    pub processing: Option<Vec<Processing>>,
    /// How much the node did, and how much of it failed, since it started.
    pub processed_count: Option<u32>,
    pub failed_count: Option<u32>,
    pub node_info: Option<NodeInfo>,
}

/// Work that waits its turn.
#[derive(Debug, Clone, Deserialize)]
pub struct Queue {
    pub queue: String,
    pub depth: u32,
    pub consumers: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub node_name: String,
    pub queue: String,
    pub event_type: Option<String>,
    pub error_message: Option<String>,
    pub occurred_at: String,
}

/// A file that is being converted for someone who plays it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcode {
    pub node_name: String,
    pub media_file_id: Option<String>,
    pub title: Option<String>,
    /// What it is made into, such as `video_720p`.
    pub quality: String,
    /// Made ahead rather than for someone who waits.
    #[serde(default)]
    pub background: bool,
    pub context: Option<String>,
    /// The piece it began at, the last one it made and how many it made.
    pub start_segment: Option<u32>,
    pub last_segment: Option<u32>,
    pub segments: Option<u32>,
}

/// How full the converter of a node is.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capacity {
    pub node_name: String,
    /// How many files may be converted at once, and how many are.
    pub file_slots: u32,
    pub file_slots_in_use: u32,
    pub pass_threads: u32,
    /// Conversions that were asked for and wait for room.
    pub passes_waiting: u32,
}

/// A conversion that is over.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndedTranscode {
    pub node_name: String,
    pub media_file_id: String,
    pub title: Option<String>,
    pub quality: String,
    #[serde(default)]
    pub background: bool,
    pub start_segment: Option<u32>,
    pub first_segment: Option<u32>,
    pub last_segment: Option<u32>,
    pub segments: Option<u32>,
    pub started_at: String,
    pub ended_at: String,
    /// `FINISHED`, `STOPPED`, `PREEMPTED` or `FAILED`.
    pub outcome: String,
    /// What stopped it; nothing when it ran to its end.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    #[serde(default)]
    pub nodes: Vec<NodeActivity>,
    #[serde(default)]
    pub queue_stats: Vec<Queue>,
    /// The newest first.
    #[serde(default)]
    pub recent_failures: Vec<Failure>,
    #[serde(default)]
    pub transcodes: Vec<Transcode>,
    #[serde(default)]
    pub transcode_capacity: Vec<Capacity>,
    /// The newest first.
    #[serde(default)]
    pub ended_transcodes: Vec<EndedTranscode>,
}

/// Something that changed in what the server is busy with.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    /// `NODE_ACTIVITY`, `QUEUE_STATS`, `FAILURE` or `TRANSCODE_ACTIVITY`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(flatten)]
    pub node: NodeActivity,
    pub queue_stats: Option<Vec<Queue>>,
    pub failure: Option<Failure>,
    pub transcodes: Option<Vec<Transcode>>,
    pub transcode_capacity: Option<Capacity>,
    pub ended_transcodes: Option<Vec<EndedTranscode>>,
}

/// How many failures and ended conversions are kept, as the server does.
const KEPT: usize = 100;

impl Activity {
    /// Brings what was known up to date with something that changed.
    pub fn apply(&mut self, event: ActivityEvent) {
        let name = event.node.node_name.clone();
        match event.kind.as_str() {
            "NODE_ACTIVITY" => match self.nodes.iter_mut().find(|node| node.node_name == name) {
                Some(node) => *node = event.node,
                None => {
                    self.nodes.push(event.node);
                    self.nodes.sort_by(|a, b| a.node_name.cmp(&b.node_name));
                }
            },
            "QUEUE_STATS" => self.queue_stats = event.queue_stats.unwrap_or_default(),
            "FAILURE" => {
                if let Some(failure) = event.failure {
                    self.recent_failures.insert(0, failure);
                    self.recent_failures.truncate(KEPT);
                }
            }
            "TRANSCODE_ACTIVITY" => {
                // What a node tells replaces what it told before.
                self.transcodes.retain(|one| one.node_name != name);
                self.transcodes.extend(event.transcodes.unwrap_or_default());
                if let Some(capacity) = event.transcode_capacity {
                    self.transcode_capacity.retain(|one| one.node_name != name);
                    self.transcode_capacity.push(capacity);
                    self.transcode_capacity.sort_by(|a, b| a.node_name.cmp(&b.node_name));
                }
                if let Some(ended) = event.ended_transcodes {
                    self.ended_transcodes.retain(|one| one.node_name != name);
                    self.ended_transcodes.extend(ended);
                    // The times are written alike, so they sort as text.
                    self.ended_transcodes.sort_by(|a, b| b.ended_at.cmp(&a.ended_at));
                    self.ended_transcodes.truncate(KEPT);
                }
            }
            // Something a later server tells; not known here.
            _ => {}
        }
    }
}

/// What the server is busy with, kept up to date for as long as this is
/// held.
pub struct ActivityWatch {
    server: IsterServer,
    changes: Subscription<ActivityEvent>,
    known: Option<Activity>,
}

/// How long changes are gathered before they are told: a server that
/// scans tells of many in a second.
const SETTLE: Duration = Duration::from_millis(400);

impl ActivityWatch {
    async fn take(&mut self, update: Update<ActivityEvent>) -> Result<()> {
        match update {
            // Open, or open again: what was told meanwhile is missed.
            Update::Resumed => self.known = Some(self.server.activity().await?),
            Update::Item(event) => {
                if let Some(known) = self.known.as_mut() {
                    known.apply(event);
                }
            }
        }
        Ok(())
    }

    /// What the server is busy with now: the first time as soon as it is
    /// known, after that whenever something changed. `None` when the
    /// server stopped telling. Needs the runtime the requests run on.
    pub async fn next(&mut self) -> Option<Result<Activity>> {
        loop {
            let update = self.changes.next().await?;
            let known = self.known.is_some();
            if let Err(err) = self.take(update).await {
                return Some(Err(err));
            }
            if known {
                girens_model::time::sleep(SETTLE).await;
            }
            while let Some(update) = self.changes.waiting() {
                if let Err(err) = self.take(update).await {
                    return Some(Err(err));
                }
            }
            if let Some(known) = &self.known {
                return Some(Ok(known.clone()));
            }
        }
    }
}

impl IsterServer {
    /// Whether the user runs the server. A server that cannot tell has no
    /// admins as far as this goes.
    pub async fn is_admin(&self) -> Result<bool> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Me {
            #[serde(default)]
            is_admin: bool,
        }
        #[derive(Deserialize)]
        struct Answer {
            me: Me,
        }
        let answer: Answer = self.query(queries::AM_ADMIN, json!({})).await?;
        Ok(answer.me.is_admin)
    }

    /// The libraries, with who sees them.
    pub async fn admin_libraries(&self) -> Result<Vec<Library>> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            libraries: Vec<Library>,
        }
        let answer: Answer = self.query(queries::ADMIN_LIBRARIES, json!({})).await?;
        Ok(answer.libraries)
    }

    pub async fn set_library_visible_to_all(&self, library: &str, visible: bool) -> Result<()> {
        let variables = json!({ "library": library, "visible": visible });
        let _: Value = self.query(queries::SET_LIBRARY_VISIBLE_TO_ALL, variables).await?;
        Ok(())
    }

    /// Everybody who signed in to the server.
    pub async fn users(&self) -> Result<Vec<User>> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            users: Vec<User>,
        }
        let answer: Answer = self.query(queries::ADMIN_USERS, json!({})).await?;
        Ok(answer.users)
    }

    /// Lets a user into a library not everybody sees, or out of it.
    pub async fn set_user_library_access(&self, user: &str, library: &str, granted: bool) -> Result<()> {
        let variables = json!({ "user": user, "library": library, "granted": granted });
        let _: Value = self.query(queries::SET_USER_LIBRARY_ACCESS, variables).await?;
        Ok(())
    }

    /// Has the server look for new and changed files, in one library or in
    /// all of them.
    pub async fn scan_libraries(&self, library: Option<&str>) -> Result<()> {
        let _: Value = self
            .query(queries::SCAN_LIBRARIES, json!({ "library": library }))
            .await?;
        Ok(())
    }

    /// Has the server fetch the descriptions and pictures that are
    /// missing, of one library or of all. What is there stays.
    pub async fn fetch_missing_metadata(&self, library: Option<&str>) -> Result<()> {
        let variables = json!({ "mode": "MISSING", "library": library });
        let _: Value = self.query(queries::REFRESH_METADATA, variables).await?;
        Ok(())
    }

    /// Whether the server can fetch anew what it tells of this item alone.
    pub fn has_refresh(item: ItemId) -> bool {
        refresh_of(item).is_some()
    }

    /// Has the server throw away and fetch anew what it tells of one item
    /// and its pictures; of a show that is all its episodes too, of an
    /// artist their albums.
    pub async fn refresh_item(&self, item: ItemId) -> Result<()> {
        let (document, uuid) = refresh_of(item).ok_or(Error::NotFound(item))?;
        let _: Value = self.query(document, json!({ "id": uuid })).await?;
        Ok(())
    }

    /// Has the server look for new episodes of every podcast.
    pub async fn refresh_podcasts(&self) -> Result<()> {
        let _: Value = self.query(queries::REFRESH_PODCASTS, json!({})).await?;
        Ok(())
    }

    /// The folders the photos are in, with who each belongs to.
    pub async fn photo_roots(&self) -> Result<Vec<PhotoRoot>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_roots: Vec<PhotoRoot>,
        }
        let answer: Answer = self.query(queries::PHOTO_ROOTS, json!({})).await?;
        Ok(answer.photo_roots)
    }

    /// Gives a folder of photos to one user, to everybody, or to nobody.
    pub async fn set_photo_root_owner(&self, root: &str, owner: &RootOwner) -> Result<PhotoRoot> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            set_photo_root_owner: PhotoRoot,
        }
        let variables = match owner {
            RootOwner::User(user) => json!({ "root": root, "user": user, "all": false }),
            RootOwner::Everybody => json!({ "root": root, "user": null, "all": true }),
            RootOwner::Nobody => json!({ "root": root, "user": null, "all": false }),
        };
        let answer: Answer = self.query(queries::SET_PHOTO_ROOT_OWNER, variables).await?;
        Ok(answer.set_photo_root_owner)
    }

    /// Has the server make anew what its search looks in.
    pub async fn rebuild_search_index(&self) -> Result<()> {
        let _: Value = self.query(queries::REBUILD_SEARCH_INDEX, json!({})).await?;
        Ok(())
    }

    /// What the server is called and the nodes it is made of.
    pub async fn server_info(&self) -> Result<ServerInfo> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            get_server_info: ServerInfo,
        }
        let answer: Answer = self.query(queries::SERVER_INFO, json!({})).await?;
        Ok(answer.get_server_info)
    }

    /// What the server is busy with right now.
    pub async fn activity(&self) -> Result<Activity> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            server_activity_snapshot: Activity,
        }
        let document = if self.knows_diagnostics().await {
            queries::SERVER_ACTIVITY
        } else {
            queries::SERVER_ACTIVITY_PLAIN
        };
        let answer: Answer = self.query(document, json!({})).await?;
        Ok(answer.server_activity_snapshot)
    }

    /// [`activity`](Self::activity), again with every change.
    pub async fn watch_activity(&self) -> ActivityWatch {
        let document = if self.knows_diagnostics().await {
            queries::SERVER_ACTIVITY_CHANGES
        } else {
            queries::SERVER_ACTIVITY_CHANGES_PLAIN
        };
        ActivityWatch {
            server: self.clone(),
            changes: self.channel().subscribe(document, json!({})),
            known: None,
        }
    }

    /// Where the server got what it tells about films, music and books:
    /// to name them, as they ask.
    pub async fn attributions(&self) -> Result<Vec<Attribution>> {
        #[derive(Deserialize)]
        struct Answer {
            attributions: Vec<Attribution>,
        }
        let answer: Answer = self.query(queries::ATTRIBUTIONS, json!({})).await?;
        Ok(answer.attributions)
    }
}

/// The call that fetches an item anew, with what the server knows it by.
fn refresh_of(item: ItemId) -> Option<(&'static str, &'static str)> {
    let (kind, uuid) = map::split(item)?;
    let document = match kind {
        Kind::Movie => queries::REFRESH_MOVIE,
        Kind::Show => queries::REFRESH_SHOW,
        Kind::Episode => queries::REFRESH_EPISODE,
        Kind::Artist => queries::REFRESH_PERSON,
        Kind::Album => queries::REFRESH_ALBUM,
        Kind::Track => queries::REFRESH_TRACK,
        _ => return None,
    };
    Some((document, uuid))
}

/// Who a folder of photos is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootOwner {
    /// The user with this id.
    User(String),
    Everybody,
    Nobody,
}

/// Somebody who uses the server, as far as others are told.
#[derive(Debug, Clone, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: Option<String>,
}

/// A folder at the top of a library of photos.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoRoot {
    pub id: String,
    /// Empty for the photos that are in no folder.
    pub name: String,
    pub owner: Option<Person>,
    pub visible_to_all: bool,
    /// The album the folder is of; such a folder cannot be given away.
    pub album_name: Option<String>,
    pub photo_count: u32,
    pub directory: RootDirectory,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RootDirectory {
    pub name: String,
    pub library: RootLibrary,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RootLibrary {
    pub name: String,
}

/// A source of descriptions or pictures the server uses.
#[derive(Debug, Clone, Deserialize)]
pub struct Attribution {
    pub name: String,
    pub url: Option<String>,
    /// What the source wants said about its use.
    pub notice: Option<String>,
    /// The licence of what it gave, where that matters.
    pub license: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(value: Value) -> ActivityEvent {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn what_a_node_tells_replaces_what_it_told_before() {
        let mut activity: Activity = serde_json::from_value(json!({
            "nodes": [{ "nodeName": "a", "processedCount": 1 }],
            "transcodes": [
                { "nodeName": "a", "quality": "video_720p" },
                { "nodeName": "b", "quality": "video_1080p" },
            ],
            "endedTranscodes": [{
                "nodeName": "b", "mediaFileId": "1", "quality": "video_720p",
                "startedAt": "2026-01-01T10:00:00Z", "endedAt": "2026-01-01T10:05:00Z", "outcome": "FINISHED",
            }],
        }))
        .unwrap();
        activity.apply(event(json!({ "type": "NODE_ACTIVITY", "nodeName": "a", "processedCount": 2 })));
        activity.apply(event(json!({ "type": "NODE_ACTIVITY", "nodeName": "0", "processedCount": 7 })));
        assert_eq!(
            activity.nodes.iter().map(|node| (node.node_name.as_str(), node.processed_count)).collect::<Vec<_>>(),
            [("0", Some(7)), ("a", Some(2))]
        );
        activity.apply(event(json!({
            "type": "TRANSCODE_ACTIVITY", "nodeName": "a", "transcodes": [],
            "transcodeCapacity": { "nodeName": "a", "fileSlots": 2, "fileSlotsInUse": 0, "passThreads": 4, "passesWaiting": 0 },
            "endedTranscodes": [{
                "nodeName": "a", "mediaFileId": "2", "quality": "video_720p",
                "startedAt": "2026-01-01T10:00:00Z", "endedAt": "2026-01-01T10:06:00Z",
                "outcome": "STOPPED", "reason": "the viewer left",
            }],
        })));
        assert_eq!(activity.transcodes.len(), 1);
        assert_eq!(activity.transcodes[0].node_name, "b");
        assert_eq!(activity.transcode_capacity[0].file_slots, 2);
        // The newest first, whichever node it ended on.
        assert_eq!(
            activity.ended_transcodes.iter().map(|one| one.media_file_id.as_str()).collect::<Vec<_>>(),
            ["2", "1"]
        );
        activity.apply(event(json!({
            "type": "FAILURE", "nodeName": "a",
            "failure": { "nodeName": "a", "queue": "q", "occurredAt": "now" },
        })));
        activity.apply(event(json!({ "type": "SOMETHING_NEW", "nodeName": "a" })));
        assert_eq!(activity.recent_failures.len(), 1);
    }
}
