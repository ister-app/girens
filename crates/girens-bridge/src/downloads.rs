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
