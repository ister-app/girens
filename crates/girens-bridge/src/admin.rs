//! Running an Ister server from the app: its libraries and who sees them,
//! its users, having it look at its files again and what it is busy with.
//! Only for who is an admin of the server; the server refuses anyone else.

use girens_core::runtime::MaybeSend;
use std::future::Future;

use girens_ister::admin as wire;
use girens_ister::IsterServer;

use crate::diagnostics::{line, sections, ReportLine, ReportSection};
use crate::error::BridgeError;
use crate::{server, Bridge};

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct AdminLibrary {
    pub id: String,
    pub title: String,
    /// `MOVIE`, `SHOW`, `MUSIC` and so on.
    pub kind: String,
    /// Whether everybody sees it; otherwise only who was let in.
    pub for_all: bool,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct AdminUser {
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub admin: bool,
    /// The ids of the libraries not everybody sees that this user was let
    /// into.
    pub libraries: Vec<String>,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerNode {
    pub id: String,
    pub name: String,
    pub url: String,
    pub version: String,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerDetails {
    pub name: String,
    pub url: String,
    pub nodes: Vec<ServerNode>,
}

/// Something a node is working on.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerWork {
    /// The file or the title that is worked on, once known.
    pub subject: Option<String>,
    /// Which part of the work: `probe`, `crop` and the like.
    pub step: Option<String>,
    /// The show, film, album or library it belongs to.
    pub context: Option<String>,
    /// What kind of work it is, as the server names it.
    pub kind: String,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct NodeWork {
    pub node: String,
    pub working_on: Vec<ServerWork>,
    pub done: Option<u32>,
    pub failed: Option<u32>,
    /// The build, FFmpeg and database connections of the node, when it
    /// tells; its tone says whether they need a look.
    pub about: Option<ReportLine>,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerQueue {
    pub name: String,
    pub waiting: u32,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerFailure {
    pub node: String,
    pub kind: Option<String>,
    pub message: Option<String>,
    pub at: String,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerTranscode {
    pub node: String,
    pub title: Option<String>,
    pub quality: String,
    /// Made ahead rather than for someone who waits.
    pub background: bool,
    /// How far it is, when the server tells.
    pub progress: Option<String>,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerActivity {
    pub nodes: Vec<NodeWork>,
    /// The queues something waits in.
    pub queues: Vec<ServerQueue>,
    /// The newest first.
    pub failures: Vec<ServerFailure>,
    pub transcodes: Vec<ServerTranscode>,
    /// How full the converters are and how the last conversions ended;
    /// nothing from a server that does not tell.
    pub more: Vec<ReportSection>,
}

impl Bridge {
    /// Asks the connected server as its admin, off the thread of the core.
    pub(crate) async fn admin<T, Ask, Asking>(&self, ask: Ask) -> Result<T, BridgeError>
    where
        T: MaybeSend + 'static,
        Ask: FnOnce(IsterServer) -> Asking + MaybeSend + 'static,
        Asking: Future<Output = girens_model::Result<T>> + MaybeSend + 'static,
    {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server is not run from here"));
            };
            Ok(girens_core::runtime::run(ask(ister)).await?)
        })
        .await
    }
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Whether the user runs the connected server and the app can show
    /// what goes with that. Never on a Plex server.
    pub async fn is_admin(&self) -> Result<bool, BridgeError> {
        let ister = self
            .on_core(|| async { Ok(server()?.as_ister().is_some()) })
            .await?;
        if !ister {
            return Ok(false);
        }
        self.admin(|server| async move { server.is_admin().await }).await
    }

    pub async fn admin_libraries(&self) -> Result<Vec<AdminLibrary>, BridgeError> {
        self.admin(|server| async move {
            Ok(server
                .admin_libraries()
                .await?
                .into_iter()
                .map(|library| AdminLibrary {
                    id: library.id,
                    title: library.name,
                    kind: library.kind,
                    for_all: library.visible_to_all,
                })
                .collect())
        })
        .await
    }

    /// Shows a library to everybody, or only to who is let in.
    pub async fn set_library_for_all(&self, library: String, for_all: bool) -> Result<(), BridgeError> {
        self.admin(move |server| async move {
            server.set_library_visible_to_all(&library, for_all).await
        })
        .await
    }

    /// Everybody who signed in to the server.
    pub async fn admin_users(&self) -> Result<Vec<AdminUser>, BridgeError> {
        self.admin(|server| async move {
            Ok(server
                .users()
                .await?
                .into_iter()
                .map(|user| AdminUser {
                    id: user.id,
                    name: user.name,
                    email: user.email,
                    admin: user.is_admin,
                    libraries: user
                        .granted_libraries
                        .into_iter()
                        .map(|library| library.id)
                        .collect(),
                })
                .collect())
        })
        .await
    }

    /// Lets a user into a library not everybody sees, or out of it.
    pub async fn set_user_library_access(
        &self,
        user: String,
        library: String,
        granted: bool,
    ) -> Result<(), BridgeError> {
        self.admin(move |server| async move {
            server.set_user_library_access(&user, &library, granted).await
        })
        .await
    }

    /// Has the server look for new and changed files, in one library or
    /// in all of them.
    pub async fn scan_libraries(&self, library: Option<String>) -> Result<(), BridgeError> {
        self.admin(move |server| async move { server.scan_libraries(library.as_deref()).await })
            .await
    }

    /// Has the server fetch the descriptions and pictures that are
    /// missing, of one library or of all.
    pub async fn fetch_missing_metadata(&self, library: Option<String>) -> Result<(), BridgeError> {
        self.admin(move |server| async move {
            server.fetch_missing_metadata(library.as_deref()).await
        })
        .await
    }

    /// Has the server make anew what its search looks in.
    pub async fn rebuild_search_index(&self) -> Result<(), BridgeError> {
        self.admin(|server| async move { server.rebuild_search_index().await })
            .await
    }

    /// What the server is called and the nodes it is made of.
    pub async fn server_details(&self) -> Result<ServerDetails, BridgeError> {
        self.admin(|server| async move {
            let info = server.server_info().await?;
            Ok(ServerDetails {
                name: info.name,
                url: info.url,
                nodes: info
                    .nodes
                    .into_iter()
                    .map(|node| ServerNode {
                        id: node.id,
                        name: node.name,
                        url: node.url,
                        version: node.version,
                    })
                    .collect(),
            })
        })
        .await
    }

    /// What the server is busy with right now. To keep it up to date,
    /// see `watch_server_activity`.
    pub async fn server_activity(&self) -> Result<ServerActivity, BridgeError> {
        self.admin(|server| async move { Ok(activity(server.activity().await?)) })
            .await
    }
}

pub(crate) fn activity(activity: wire::Activity) -> ServerActivity {
    let more = sections(girens_core::diagnostics::activity_report(&activity));
    ServerActivity {
        more,
        nodes: activity
            .nodes
            .into_iter()
            .map(|node| NodeWork {
                node: node.node_name,
                working_on: node
                    .processing
                    .unwrap_or_default()
                    .into_iter()
                    .map(|work| ServerWork {
                        subject: work.subject,
                        step: work.step,
                        context: work.context,
                        kind: work.event_type,
                    })
                    .collect(),
                done: node.processed_count,
                failed: node.failed_count,
                about: node
                    .node_info
                    .as_ref()
                    .and_then(girens_core::diagnostics::node_about)
                    .map(line),
            })
            .collect(),
        queues: activity
            .queue_stats
            .into_iter()
            .filter(|queue| queue.depth > 0)
            .map(|queue| ServerQueue {
                name: queue.queue,
                waiting: queue.depth,
            })
            .collect(),
        failures: activity
            .recent_failures
            .into_iter()
            .map(|failure| ServerFailure {
                node: failure.node_name,
                kind: failure.event_type,
                message: failure.error_message,
                at: failure.occurred_at,
            })
            .collect(),
        transcodes: activity
            .transcodes
            .into_iter()
            .map(|transcode| ServerTranscode {
                progress: girens_core::diagnostics::transcode_progress(&transcode),
                node: transcode.node_name,
                title: transcode.title.or(transcode.context),
                quality: transcode.quality,
                background: transcode.background,
            })
            .collect(),
    }
}
