//! Copies for watching without the server: what the user wants to keep on
//! this device, and the run that fetches it.

use girens_core::session::Session;
use girens_core::store::SyncEntry;
use girens_core::sync::{self, Sync};
use girens_model::ItemId;

use crate::types::{items, Item};
use crate::{Bridge, BridgeError, Event, Listener};

/// Something the user wants to keep on this device: an item, or what a
/// show, artist, album or playlist holds.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Kept {
    pub id: String,
    /// A version the server makes smaller, instead of the file as it is.
    pub converted: bool,
    /// Only what was not watched yet, which goes again once it is.
    pub only_unwatched: bool,
    /// At most so many items.
    pub max_items: Option<u32>,
    /// With `converted`, how high the video of the copy is: 720 or 480.
    /// None leaves it to the server.
    pub height: Option<u32>,
}

/// What the run that fetches the copies reports.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Enum)]
pub enum DownloadEvent {
    /// A run started or ended.
    Busy { busy: bool },
    Started { item: Item },
    /// The download of an item ended, with or without a copy.
    Ended { item: Item },
    /// How far the download of an item is, from 0 to 1; `None` when its
    /// size is not known.
    Progress { id: String, fraction: Option<f64> },
    /// What the user wants to keep changed.
    ListChanged,
    /// A run would have something to do: an episode was watched of a
    /// series the next ones are kept of, or a track was played that the
    /// music cache has no copy of. Start one when the network allows.
    Wanted,
}

/// The tracks played last, kept on this device without being asked for.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MusicCache {
    pub enabled: bool,
    /// At most so many tracks.
    pub max_tracks: u32,
    /// At most so many bytes, with what the user asked to keep counted in.
    pub max_bytes: u64,
    /// Copies the server makes smaller, instead of the files as they are.
    pub converted: bool,
}

/// How much the music cache holds.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CacheUsage {
    pub tracks: u32,
    pub bytes: u64,
    /// The tracks it holds: they are among [`Bridge::offline_items`], and
    /// a page that lists what the user chose to keep leaves them out.
    pub ids: Vec<String>,
}

/// Has `listener` hear about the downloads, on the thread of the core.
pub(crate) fn start(listener: std::sync::Arc<dyn Listener>) {
    Sync::current().connect(move |event| {
        let event = match event {
            sync::Event::Busy(busy) => DownloadEvent::Busy { busy: *busy },
            sync::Event::Downloading(item, true) => DownloadEvent::Started {
                item: Item::from(&**item),
            },
            sync::Event::Downloading(item, false) => DownloadEvent::Ended {
                item: Item::from(&**item),
            },
            sync::Event::Progress(id, fraction) => DownloadEvent::Progress {
                id: id.to_string(),
                fraction: *fraction,
            },
            sync::Event::EntriesChanged => DownloadEvent::ListChanged,
            sync::Event::Wanted => DownloadEvent::Wanted,
        };
        listener.event(Event::Downloads { event });
    });
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// What the active user wants to keep of the server in use.
    pub async fn kept(&self) -> Result<Vec<Kept>, BridgeError> {
        self.on_core(|| async {
            let entries = Sync::current().entries();
            Ok(entries
                .into_iter()
                .map(|entry| Kept {
                    id: entry.rating_key.to_string(),
                    converted: entry.converted,
                    only_unwatched: entry.only_unwatched,
                    max_items: entry.max_items,
                    height: entry.height,
                })
                .collect())
        })
        .await
    }

    /// Keeps something on this device from now on, or changes how; a run
    /// starts by itself.
    pub async fn keep(&self, kept: Kept) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            Sync::current().add(SyncEntry {
                rating_key: ItemId::new(&kept.id),
                converted: kept.converted,
                only_unwatched: kept.only_unwatched,
                max_items: kept.max_items,
                height: kept.height,
            });
            Ok(())
        })
        .await
    }

    /// No longer keeps something; its copies go with the next run.
    pub async fn stop_keeping(&self, id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            Sync::current().remove(ItemId::new(&id));
            Ok(())
        })
        .await
    }

    /// Fetches what is missing and removes the copies nobody wants any
    /// more. Does nothing while a run is going.
    pub async fn run_downloads(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            Sync::current().run();
            Ok(())
        })
        .await
    }

    /// How the active user wants the music of the server in use cached.
    pub async fn music_cache(&self) -> Result<MusicCache, BridgeError> {
        self.on_core(|| async {
            let session = Session::current();
            let cache = match (session.user_key(), session.machine_identifier()) {
                (Some(user), Some(machine)) => girens_core::store::music_cache(&user, &machine),
                _ => Default::default(),
            };
            Ok(MusicCache {
                enabled: cache.enabled,
                max_tracks: cache.max_tracks,
                max_bytes: cache.max_bytes,
                converted: cache.converted,
            })
        })
        .await
    }

    /// Changes how the music is cached. A run brings the cache in line:
    /// start one when the network allows.
    pub async fn set_music_cache(&self, cache: MusicCache) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let session = Session::current();
            if let (Some(user), Some(machine)) = (session.user_key(), session.machine_identifier()) {
                girens_core::store::set_music_cache(
                    &user,
                    &machine,
                    &girens_core::store::MusicCache {
                        enabled: cache.enabled,
                        max_tracks: cache.max_tracks,
                        max_bytes: cache.max_bytes,
                        converted: cache.converted,
                    },
                );
            }
            Ok(())
        })
        .await
    }

    /// How much the music cache holds now.
    pub async fn music_cache_usage(&self) -> Result<CacheUsage, BridgeError> {
        self.on_core(|| async {
            let cached = sync::cached();
            Ok(CacheUsage {
                tracks: cached.len() as u32,
                bytes: cached.iter().map(|(_, bytes)| bytes).sum(),
                ids: cached.iter().map(|(key, _)| key.to_string()).collect(),
            })
        })
        .await
    }

    /// Empties the music cache: what was played is forgotten, and a run
    /// that starts by itself takes the copies away.
    pub async fn clear_music_cache(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            Sync::current().clear_cache();
            Ok(())
        })
        .await
    }

    /// Ends the run; what was fetched so far stays for the next.
    pub async fn cancel_downloads(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            Sync::current().cancel();
            Ok(())
        })
        .await
    }

    pub async fn downloads_busy(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async { Ok(Sync::current().is_busy()) }).await
    }

    /// The items the active user has a copy of, with how far the user is in
    /// them. Works without the server, for the one that was used last.
    pub async fn offline_items(&self) -> Result<Vec<Item>, BridgeError> {
        self.on_core(|| async { Ok(items(&offline())) }).await
    }

    /// Whether the active user has a copy of the item.
    pub async fn is_downloaded(&self, id: String) -> Result<bool, BridgeError> {
        self.on_core(move || async move { Ok(Sync::current().is_downloaded(ItemId::new(&id))) })
            .await
    }

    /// Where the copy the active user has of an item is on this device: a
    /// file, or the folder of a stream, with the list it starts at in it.
    /// None when there is no copy. For an interface that hands the copy on
    /// to something that plays without it, like a watch.
    pub async fn copy_path(&self, id: String) -> Result<Option<String>, BridgeError> {
        self.on_core(move || async move {
            let session = Session::current();
            let (Some(machine), Some(user)) = (session.machine_identifier(), session.user_key()) else {
                return Ok(None);
            };
            Ok(sync::local_file(&machine, &user, ItemId::new(&id)).map(|path| path.display().to_string()))
        })
        .await
    }

    /// Notes how far the active user got in a copy that played where this
    /// device did not see it, like on a watch, and tells the server when
    /// there is one. `duration_ms` tells when it was heard to the end.
    /// Does nothing for an item the user has no copy of.
    pub async fn copy_played(
        &self,
        id: String,
        position_ms: u64,
        duration_ms: Option<u64>,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let session = Session::current();
            let (Some(machine), Some(user)) = (session.machine_identifier(), session.user_key()) else {
                return Ok(());
            };
            let noted = sync::record_progress(&machine, &user, ItemId::new(&id), position_ms, duration_ms);
            if let (Some(_), Some(server)) = (noted, session.server()) {
                girens_core::task::spawn_local(async move { sync::push_progress(&server, &user).await });
            }
            Ok(())
        })
        .await
    }

    /// Plays the copy of an item, and the copies that follow it in
    /// [`Self::offline_items`] after it. Works without the server.
    pub async fn play_offline(&self, id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let items = offline();
            let Some(index) = items.iter().position(|item| item.rating_key.as_str() == id) else {
                return Err(BridgeError::NotFound {
                    message: format!("there is no copy of {id}"),
                });
            };
            crate::player::player().play_local(items[index..].to_vec());
            Ok(())
        })
        .await
    }
}

/// The copies of the active user, on the thread of the core.
fn offline() -> Vec<girens_model::model::Item> {
    let session = Session::current();
    match (session.machine_identifier(), session.user_key()) {
        (Some(machine), Some(user)) => sync::offline_items(&machine, &user),
        _ => Vec::new(),
    }
}
