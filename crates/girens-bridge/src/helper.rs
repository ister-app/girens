//! This computer helping an Ister cluster transcode, and the computers of a
//! cluster for who runs it.
//!
//! Adding a computer exists only where the app runs on one; seeing the
//! computers of a cluster and letting them in works from every device.

use crate::error::BridgeError;
use crate::Bridge;

/// Where this computer stands with the connected cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HelperStanding {
    /// Not added to the connected cluster.
    NotAdded,
    /// Added; the helper has not heard from the cluster yet.
    Starting,
    /// An administrator of the cluster has not let it in yet.
    Waiting,
    /// Part of the cluster, with nothing to do.
    Ready,
    /// Transcoding for the cluster.
    Working,
    /// The cluster does not answer.
    Unreachable,
    /// Taken out of the cluster by somebody there.
    Removed,
}

/// A computer that was added to the cluster.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ClusterComputer {
    pub id: String,
    pub name: String,
    /// What it runs on, as it said itself, like `linux`.
    pub platform: Option<String>,
    /// The name of who added it.
    pub added_by_name: Option<String>,
    /// Whether an administrator let it in. Until then it gets no work.
    pub approved: bool,
    /// Whether it is asking the server for work right now.
    pub connected: bool,
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
impl From<girens_core::helper::Standing> for HelperStanding {
    fn from(standing: girens_core::helper::Standing) -> Self {
        use girens_core::helper::Standing;
        match standing {
            Standing::NotAdded => Self::NotAdded,
            Standing::Starting => Self::Starting,
            Standing::Waiting => Self::Waiting,
            Standing::Ready => Self::Ready,
            Standing::Working => Self::Working,
            Standing::Unreachable => Self::Unreachable,
            Standing::Removed => Self::Removed,
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn not_here() -> BridgeError {
    BridgeError::failed("a computer is added from an app on that computer")
}

#[uniffi::export]
impl Bridge {
    /// Whether to offer adding this computer to the connected server: the
    /// app runs on a computer and came with the program for it, and the
    /// server is an Ister cluster (not the server of this computer itself).
    pub async fn can_help_transcode(&self) -> Result<bool, BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self.on_core(|| async { Ok(girens_core::session::Session::current().can_help_transcode()) }).await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Ok(false)
    }

    /// Where this computer stands with the connected cluster. Cheap: ask it
    /// every few seconds while it is shown.
    pub async fn helper_standing(&self) -> Result<HelperStanding, BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self.on_core(|| async { Ok(girens_core::session::Session::current().helper_standing().into()) }).await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Ok(HelperStanding::NotAdded)
    }

    /// Adds this computer to the connected cluster and starts transcoding
    /// for it. For somebody who is no administrator there, that begins once
    /// an administrator lets the computer in.
    pub async fn help_transcode(&self) -> Result<(), BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async {
                girens_core::session::Session::current().help_transcode().await?;
                Ok(())
            })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Err(not_here())
    }

    /// Takes this computer out of the connected cluster again.
    pub async fn stop_helping_transcode(&self) -> Result<(), BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async {
                girens_core::session::Session::current().stop_helping_transcode().await?;
                Ok(())
            })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Err(not_here())
    }

    /// Goes on helping the connected cluster when this computer was added
    /// to it before: call it once the app is connected to a server.
    pub async fn resume_helping_transcode(&self) -> Result<(), BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async {
                girens_core::session::Session::current().resume_helping_transcode();
                Ok(())
            })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Ok(())
    }

    /// Whether the program that helps a cluster transcode runs now; see
    /// `local_server_running`.
    pub fn helper_running(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return girens_core::helper::is_running();
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        false
    }

    /// Stops helping and waits until that is done: call it when the app
    /// closes. The computer stays part of the cluster.
    pub fn stop_helper(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        girens_core::helper::stop();
    }

    /// The computers of the connected cluster: all of them for an
    /// administrator, one's own for anybody else.
    pub async fn cluster_computers(&self) -> Result<Vec<ClusterComputer>, BridgeError> {
        let computers = self.admin(|ister| async move { ister.computers().await }).await?;
        Ok(computers
            .into_iter()
            .map(|computer| ClusterComputer {
                id: computer.id,
                name: computer.name,
                platform: computer.platform,
                added_by_name: computer.added_by_name,
                approved: computer.approved,
                connected: computer.connected,
            })
            .collect())
    }

    /// Lets a computer in. Administrators only.
    pub async fn approve_cluster_computer(&self, id: String) -> Result<(), BridgeError> {
        self.admin(|ister| async move { ister.approve_computer(&id).await }).await
    }

    /// Takes a computer out of the cluster: one's own, or any as administrator.
    pub async fn remove_cluster_computer(&self, id: String) -> Result<(), BridgeError> {
        self.admin(|ister| async move { ister.remove_computer(&id).await }).await
    }
}
