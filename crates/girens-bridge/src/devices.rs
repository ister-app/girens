//! The devices the user signed in on, on an Ister server, and where the
//! server got what it knows: for the settings of an app.

use girens_core::runtime::MaybeSend;
use std::future::Future;

use girens_ister::IsterServer;

use crate::error::BridgeError;
use crate::{server, Bridge};

/// A device the user plays on.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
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
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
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
    pub(crate) async fn ister<T, Ask, Asking>(&self, ask: Ask) -> Result<T, BridgeError>
    where
        T: MaybeSend + 'static,
        Ask: FnOnce(IsterServer) -> Asking + MaybeSend + 'static,
        Asking: Future<Output = girens_model::Result<T>> + MaybeSend + 'static,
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

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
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

    /// The podcasts the directory of the server has for some words.
    pub async fn find_podcasts(&self, term: String) -> Result<Vec<FoundPodcast>, BridgeError> {
        self.ister(move |server| async move {
            Ok(server
                .search_podcast_directory(&term)
                .await?
                .into_iter()
                .map(|found| FoundPodcast {
                    name: found.name,
                    author: found.author,
                    feed_url: found.feed_url,
                    artwork_url: found.artwork_url,
                })
                .collect())
        })
        .await
    }

    /// Has the server follow the podcast at `feed_url`; the id of the
    /// podcast it became, to open it.
    pub async fn follow_podcast(&self, feed_url: String) -> Result<String, BridgeError> {
        self.ister(move |server| async move { Ok(server.subscribe_podcast(&feed_url).await?.to_string()) })
            .await
    }

    /// Lists the episodes of a podcast with the newest or the oldest
    /// first from now on, on every player of the user.
    pub async fn set_podcast_order(&self, podcast: String, newest_first: bool) -> Result<(), BridgeError> {
        self.ister(move |server| async move {
            server
                .set_podcast_order(girens_model::ItemId::new(&podcast), newest_first)
                .await
        })
        .await
    }

    /// Stops following a podcast: the server forgets it and its episodes.
    pub async fn unfollow_podcast(&self, podcast: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.unsubscribe_podcast(girens_model::ItemId::new(&podcast)).await })
            .await
    }
}

/// A picture that could be the cover or the background of an item.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ArtworkChoice {
    /// What to choose it by.
    pub key: String,
    /// Where it is: one the server has is named as the cover of an item
    /// is, to fetch as such; another is an address on the web.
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
    pub language: Option<String>,
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Whether the artwork of this item can be chosen, by who runs an
    /// Ister server.
    pub fn has_artwork(&self, item: String) -> bool {
        IsterServer::has_artwork(girens_model::ItemId::new(&item))
    }

    /// The pictures there are for the cover, or the background, of an item.
    pub async fn artwork(&self, item: String, background: bool) -> Result<Vec<ArtworkChoice>, BridgeError> {
        self.ister(move |server| async move {
            Ok(server
                .artwork(girens_model::ItemId::new(&item), background)
                .await?
                .into_iter()
                .map(|one| ArtworkChoice {
                    key: one.key,
                    url: one.url,
                    stored: one.stored,
                    selected: one.selected,
                    added: one.added,
                    width: one.width,
                    height: one.height,
                    language: one.language,
                })
                .collect())
        })
        .await
    }

    /// Has the picture with this key show for the item.
    pub async fn choose_artwork(&self, item: String, background: bool, key: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move {
            server
                .choose_artwork(girens_model::ItemId::new(&item), background, &key)
                .await
        })
        .await
    }

    /// Has the picture in `bytes` show for the item: a JPEG, PNG or WebP
    /// of at most 20 MB, with `mime` saying which (`image/jpeg`, …).
    pub async fn upload_artwork(
        &self,
        item: String,
        background: bool,
        mime: String,
        bytes: Vec<u8>,
    ) -> Result<(), BridgeError> {
        self.ister(move |server| async move {
            server
                .upload_artwork(girens_model::ItemId::new(&item), background, &mime, bytes)
                .await
        })
        .await
    }

    /// Whether a picture for this item can be taken out of its video: a
    /// film or an episode.
    pub fn has_frame_artwork(&self, item: String) -> bool {
        IsterServer::has_frame_artwork(girens_model::ItemId::new(&item))
    }

    /// Has what the video of the item shows at `position_ms` show for it.
    pub async fn frame_artwork(&self, item: String, background: bool, position_ms: u64) -> Result<(), BridgeError> {
        self.ister(move |server| async move {
            server
                .frame_artwork(girens_model::ItemId::new(&item), background, None, position_ms)
                .await
        })
        .await
    }

    /// Removes a picture who runs the server added, see
    /// [`ArtworkChoice::added`].
    pub async fn delete_artwork(&self, key: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.delete_artwork(&key).await }).await
    }

    /// Leaves the choice of the picture to the server again.
    pub async fn reset_artwork(&self, item: String, background: bool) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.reset_artwork(girens_model::ItemId::new(&item), background).await })
            .await
    }
}

/// A podcast the directory knows, to follow by its feed.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct FoundPodcast {
    pub name: Option<String>,
    pub author: Option<String>,
    pub feed_url: String,
    /// Where its picture is, on the web.
    pub artwork_url: Option<String>,
}
