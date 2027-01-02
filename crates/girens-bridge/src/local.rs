//! The Ister server that comes with the app on a computer, for someone who
//! has no server: starting it, setting it up and its settings.
//!
//! The calls exist everywhere the bridge does, so that one interface serves
//! an app for a computer and for a phone; only on a computer do they do
//! something.

use crate::error::BridgeError;
use crate::Bridge;

/// The server of this computer as far as the app knows it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LocalServer {
    pub address: String,
    /// Whether nobody has an account there yet: the first one is to be made.
    pub needs_setup: bool,
}

/// A library of the server of this computer.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LocalLibrary {
    pub name: String,
    /// `MOVIE`, `SHOW`, `MUSIC`, `BOOK`, `PODCAST`, `COMIC`, `GAME` or `PHOTO`.
    pub kind: String,
    /// The folders on this computer that hold what is in it.
    pub folders: Vec<String>,
}

/// What the administrator of the server of this computer chooses.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LocalServerSettings {
    /// What the apps show as the name of the server.
    pub name: Option<String>,
    /// Whether other devices in the house may reach the server.
    pub on_network: bool,
    /// Where those devices reach it, like `http://192.168.1.5:8080`.
    pub address: Option<String>,
    /// The API read access token of themoviedb.org.
    pub tmdb_api_key: Option<String>,
    pub libraries: Vec<LocalLibrary>,
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod desktop {
    use girens_core::local_server::{Library, Settings};

    use super::{LocalLibrary, LocalServerSettings};

    impl From<Settings> for LocalServerSettings {
        fn from(settings: Settings) -> Self {
            Self {
                name: settings.name,
                on_network: settings.on_network,
                address: settings.address,
                tmdb_api_key: settings.tmdb_api_key,
                libraries: settings
                    .libraries
                    .into_iter()
                    .map(|library| LocalLibrary { name: library.name, kind: library.kind, folders: library.folders })
                    .collect(),
            }
        }
    }

    impl From<LocalServerSettings> for Settings {
        fn from(settings: LocalServerSettings) -> Self {
            Self {
                name: settings.name,
                on_network: settings.on_network,
                address: settings.address,
                tmdb_api_key: settings.tmdb_api_key,
                libraries: settings
                    .libraries
                    .into_iter()
                    .map(|library| Library { name: library.name, kind: library.kind, folders: library.folders })
                    .collect(),
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn not_here() -> BridgeError {
    BridgeError::failed("only an app on a computer runs a server")
}

#[uniffi::export]
impl Bridge {
    /// Whether the server of this computer runs now. While it does, an app
    /// stays in the background when its window is closed, with an icon in
    /// the system tray or the menu bar.
    pub fn local_server_running(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return girens_core::local_server::is_running();
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        false
    }

    /// Whether this app came with a server to run on this computer: whether
    /// to offer "I have no server" where someone signs in.
    pub fn has_local_server(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return girens_core::local_server::program().is_some();
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        false
    }

    /// Starts the server of this computer and waits until it answers, which
    /// takes a while the first time. Tells whether it is still to be set up.
    pub async fn start_local_server(&self) -> Result<LocalServer, BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async {
                let started = girens_core::session::Session::current().start_local_server().await?;
                Ok(LocalServer { address: started.address, needs_setup: started.needs_setup })
            })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Err(not_here())
    }

    /// Makes the first account of the server of this computer, its
    /// administrator, and signs in with it. `name` is what others see; the
    /// user name when empty.
    pub async fn set_up_local_server(
        &self,
        username: String,
        password: String,
        name: String,
    ) -> Result<(), BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async {
                girens_core::session::Session::current().set_up_local_server(username, password, name).await?;
                Ok(())
            })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (username, password, name);
            Err(not_here())
        }
    }

    /// Whether the connected server is the one this app runs on this
    /// computer: whether to show its settings.
    pub async fn is_on_local_server(&self) -> Result<bool, BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self.on_core(|| async { Ok(girens_core::session::Session::current().is_on_local_server()) }).await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Ok(false)
    }

    /// What was chosen for the server of this computer. Its administrator only.
    pub async fn local_server_settings(&self) -> Result<LocalServerSettings, BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async { Ok(girens_core::session::Session::current().local_server_settings().await?.into()) })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        Err(not_here())
    }

    /// Saves the settings and waits until the server runs with them, a few
    /// seconds in which it does not answer. What cannot be is refused with
    /// the reason in words for the user.
    pub async fn save_local_server_settings(&self, settings: LocalServerSettings) -> Result<(), BridgeError> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return self
            .on_core(|| async {
                girens_core::session::Session::current().save_local_server_settings(settings.into()).await?;
                Ok(())
            })
            .await;
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = settings;
            Err(not_here())
        }
    }

    /// Where other devices in the house reach the server of this computer,
    /// like `http://192.168.1.5:8080`: what to save as the `address` of the
    /// settings when it is on the network, and what to show for those
    /// devices to sign in at. Nothing without a network, or before the
    /// server ran for the first time.
    pub fn local_server_network_address(&self) -> Option<String> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return girens_core::local_server::network_address();
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        None
    }

    /// Stops the server of this computer and waits until it has: call it
    /// when the app closes. Without it the server still stops, when it
    /// notices that the app is gone.
    pub fn stop_local_server(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        girens_core::local_server::stop();
    }
}
