//! What only someone who runs the server may see and do: which libraries
//! there are and who sees them, who uses the server, having it look at
//! its files again, and what it is busy with.

use girens_model::Result;
use serde::Deserialize;
use serde_json::{json, Value};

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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeActivity {
    pub node_name: String,
    pub processing: Option<Vec<Processing>>,
    /// How much the node did, and how much of it failed, since it started.
    pub processed_count: Option<u32>,
    pub failed_count: Option<u32>,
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
    pub title: Option<String>,
    /// What it is made into, such as `video_720p`.
    pub quality: String,
    /// Made ahead rather than for someone who waits.
    #[serde(default)]
    pub background: bool,
    pub context: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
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
        let answer: Answer = self.query(queries::SERVER_ACTIVITY, json!({})).await?;
        Ok(answer.server_activity_snapshot)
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
