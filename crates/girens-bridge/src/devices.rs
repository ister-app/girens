//! The devices the user signed in on, on an Ister server, and where the
//! server got what it knows: for the settings of an app.

use std::future::Future;

use girens_ister::IsterServer;

use crate::error::BridgeError;
use crate::{server, Bridge};

/// A device the user plays on.
#[derive(Debug, Clone, uniffi::Record)]
pub struct KnownDevice {
    pub id: String,
    pub name: String,
    /// `ANDROID`, `LINUX` and so on.
    pub platform: String,
    /// Whether it is on now, and can be told to play.
    pub online: bool,
    /// Whether it is this device.
    pub own: bool,
    /// When it was last on, in seconds since 1970.
    pub last_seen: Option<i64>,
}

/// A source of descriptions or pictures the server uses.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Attribution {
    pub name: String,
    pub url: Option<String>,
    /// What the source wants said about its use.
    pub notice: Option<String>,
    pub license: Option<String>,
}

impl Bridge {
    /// Asks the connected Ister server, off the thread of the core.
    async fn ister<T, Ask, Asking>(&self, ask: Ask) -> Result<T, BridgeError>
    where
        T: Send + 'static,
        Ask: FnOnce(IsterServer) -> Asking + Send + 'static,
        Asking: Future<Output = girens_model::Result<T>> + Send + 'static,
    {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server does not keep that"));
            };
            Ok(girens_core::runtime::run(ask(ister)).await?)
        })
        .await
    }
}

#[uniffi::export]
impl Bridge {
    /// The devices the user signed in on, the one seen last first.
    pub async fn my_devices(&self) -> Result<Vec<KnownDevice>, BridgeError> {
        self.ister(|server| async move {
            let own = server.device_id().map(str::to_owned);
            Ok(server
                .devices()
                .await?
                .into_iter()
                .map(|device| KnownDevice {
                    own: Some(&device.id) == own.as_ref(),
                    last_seen: device
                        .last_seen_at
                        .as_deref()
                        .and_then(girens_core::util::unix_seconds),
                    id: device.id,
                    name: device.name,
                    platform: device.platform,
                    online: device.online,
                })
                .collect())
        })
        .await
    }

    pub async fn rename_device(&self, device: String, name: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.rename_device(&device, &name).await })
            .await
    }

    /// Forgets a device: it is no longer listed, until it signs in again.
    pub async fn remove_device(&self, device: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.remove_device(&device).await })
            .await
    }

    /// Where the server got what it tells about films, music and books.
    pub async fn attributions(&self) -> Result<Vec<Attribution>, BridgeError> {
        self.ister(|server| async move {
            Ok(server
                .attributions()
                .await?
                .into_iter()
                .map(|one| Attribution {
                    name: one.name,
                    url: one.url,
                    notice: one.notice,
                    license: one.license,
                })
                .collect())
        })
        .await
    }
}
