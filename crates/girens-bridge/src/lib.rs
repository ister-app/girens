//! girens-core for interfaces in Swift, C# and other languages.
//!
//! The core is used from one thread and hands out what cannot leave it.
//! This crate gives it a thread of its own and takes calls from any other:
//! every call goes to that thread, and comes back with a copy of what was
//! asked for. The bindings are written by UniFFI.
//!
//! An application starts one [`Bridge`], handing in where it keeps its
//! settings and tokens ([`host`]) and who hears what happens
//! ([`Listener`]).

uniffi::setup_scaffolding!();

#[cfg(target_os = "android")]
mod android;
mod downloads;
mod devices;
mod error;
mod history;
mod shelf;
pub mod host;
mod account;
mod admin;
mod books;
mod library;
mod photos;
mod player;
mod remote;
mod session;
mod texts;
mod types;

use std::cell::RefCell;
use std::future::Future;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use girens_core::backend::Server;
use girens_core::session::Session;
use girens_core::task::{self, MainHandle};

pub use admin::{
    AdminLibrary, AdminUser, NodeWork, ServerActivity, ServerDetails, ServerFailure, ServerNode, ServerQueue,
    ServerTranscode, ServerWork,
};
pub use books::{
    BookFile, BookFormat, BookInfo, ComicLibrary, ComicSeries, ComicSeriesPage, EpubBook, EpubChapter,
    EpubEntry,
};
pub use account::{AccountSettings, ControlScope, SharePerson, SharingSettings, VisibleScope};
pub use downloads::{DownloadEvent, Kept};
pub use error::{BridgeError, HostError};
pub use host::{Config, Device, KeyStore, SettingsStore};
pub use player::{
    Chapter, PlayerEvent, PlayerState, Skippable, Start, Stream, SubtitlePicture,
    SubtitlePictures, Version,
};
pub use photos::{
    Photo, PhotoAlbum, PhotoConfig, PhotoFilter, PhotoFolder, PhotoInfo, PhotoKind, PhotoMonth,
    PhotoPlace, PhotoScope,
};
pub use remote::{RemoteControl, RemoteDevice, RemoteSession, RemoteState};
pub use types::*;

/// Something that happened without being asked for.
// An event lives for one call, and its shape is what other languages see:
// a box around the large ones would only be in the way.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, uniffi::Enum)]
pub enum Event {
    /// A sentence to show the user, in the language of the user.
    Message { text: String },
    /// Something failed; time to check whether the server is still there.
    Failure,
    /// The player reports something.
    Player { event: PlayerEvent },
    /// The run that fetches copies for offline use reports something.
    Downloads { event: DownloadEvent },
    /// What plays elsewhere, or which other players there are, changed.
    RemoteChanged,
}

/// Who hears what happens. Called from the thread of the core: hand what
/// touches the interface over to its own thread, and do not wait there for
/// a call to the bridge.
#[uniffi::export(with_foreign)]
pub trait Listener: Send + Sync {
    fn event(&self, event: Event);
}

/// What the bridge keeps on the thread of the core.
#[derive(Default)]
struct State {
    settings: Option<Rc<host::StoredSettings>>,
    player: Option<girens_core::player::Player>,
    /// The servers plex.tv listed last, with their tokens.
    servers: Vec<girens_plex::myplex::Resource>,
    plex_login: Option<girens_plex::myplex::BrowserSignIn>,
    ister_login: Option<girens_core::session::IsterLogin>,
    /// What waits for the browser of an Ister sign-in.
    waiting: Option<task::JoinHandle>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

static STARTED: AtomicBool = AtomicBool::new(false);
static DEVICE: OnceLock<Arc<dyn Device>> = OnceLock::new();

fn free_space(existing: &Path) -> Option<u64> {
    DEVICE
        .get()?
        .free_space(existing.to_string_lossy().into_owned())
}

/// The core, for one application. There is one per process.
#[derive(uniffi::Object)]
pub struct Bridge {
    main: MainHandle,
}

#[uniffi::export]
impl Bridge {
    /// Starts the core on a thread of its own. Fails when it was started
    /// before in this process.
    #[uniffi::constructor]
    pub fn start(
        config: Config,
        settings: Arc<dyn SettingsStore>,
        keys: Arc<dyn KeyStore>,
        device: Arc<dyn Device>,
        listener: Arc<dyn Listener>,
    ) -> Result<Arc<Self>, BridgeError> {
        if STARTED.swap(true, Ordering::SeqCst) {
            return Err(BridgeError::Stopped {
                message: "the core was started before".into(),
            });
        }
        let _ = DEVICE.set(device);
        // Before the core says anything: its messages in the language of the user.
        if let Some(texts) = texts::Texts::for_languages(&config.languages) {
            girens_core::i18n::set_translator(texts);
        }
        // The apps on the bridge have a reader.
        girens_ister::books::show_books_to_read(true);
        girens_core::host::set_platform(girens_core::host::Platform {
            config_dir: config.config_dir.into(),
            cache_dir: config.cache_dir.into(),
            version: config.version,
            device_name: config.device_name,
            // The core reads them as the system writes them: `nl_NL`.
            languages: config
                .languages
                .iter()
                .map(|language| language.replace('-', "_"))
                .collect(),
            free_space,
        });

        let (ready, started) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new().name("girens-core".into());
        thread
            .spawn(move || {
                #[cfg(target_os = "android")]
                android::attach_core_thread();
                task::block_on(async move {
                    let settings = host::StoredSettings::new(settings);
                    STATE.with_borrow_mut(|state| state.settings = Some(settings.clone()));
                    girens_core::host::set_settings(settings);
                    girens_core::secrets::set_keyring(Rc::new(host::StoredKeys(keys)));
                    let hears = listener.clone();
                    girens_core::notify::set_presenter(move |text| {
                        hears.event(Event::Message {
                            text: text.to_owned(),
                        });
                    });
                    girens_core::notify::connect_failure({
                        let listener = listener.clone();
                        move || listener.event(Event::Failure)
                    });
                    downloads::start(listener.clone());
                    player::start(listener);
                    let _ = ready.send(task::main_handle());
                    // The thread lives as long as the process.
                    std::future::pending::<()>().await;
                });
            })
            .map_err(BridgeError::failed)?;
        let main = started.recv().map_err(BridgeError::failed)?;
        Ok(Arc::new(Self { main }))
    }

    /// The value of a setting, as text: `true` or `false` for a switch, the
    /// digits of a number. See [`SettingsStore`] for the names.
    pub async fn setting(&self, key: String) -> Result<String, BridgeError> {
        self.on_core(move || async move { Ok(settings().text(&key)) })
            .await
    }

    /// Changes a setting; what depends on it follows at once.
    pub async fn set_setting(&self, key: String, value: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            settings().set_text(&key, &value);
            Ok(())
        })
        .await
    }
}

#[uniffi::export]
impl Bridge {
    /// For when the application closes: tells the server where playback
    /// stopped, and the players that play along that it is over. Waits a
    /// few seconds at most.
    pub async fn shutdown(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            if let Some(link) = girens_core::remote::Link::current() {
                link.farewell().await;
            }
            player::player().shutdown().await;
            Ok(())
        })
        .await
    }
}

/// Clears away what belongs to whoever was active, on the thread of the
/// core: playback, the tie to other players and a run of downloads. For
/// when another server, profile or account takes over.
fn reset_for_user_change() {
    // The play queue and a conversion belong to the session that started
    // them.
    player::player().stop();
    if let Some(link) = girens_core::remote::Link::current() {
        link.detach();
    }
    let sync = girens_core::sync::Sync::current();
    sync.cancel();
    sync.forget();
}

impl Bridge {
    /// Does `work` on the thread of the core and brings back what it gives.
    async fn on_core<T, Work, Doing>(&self, work: Work) -> Result<T, BridgeError>
    where
        T: Send + 'static,
        Work: FnOnce() -> Doing + Send + 'static,
        Doing: Future<Output = Result<T, BridgeError>> + 'static,
    {
        let (done, answer) = tokio::sync::oneshot::channel();
        self.main.invoke(move || {
            task::spawn_local(async move {
                let _ = done.send(work().await);
            });
        });
        // Nobody answers when the thread of the core is gone.
        answer.await.unwrap_or_else(|_| {
            Err(BridgeError::Stopped {
                message: "the core has stopped".into(),
            })
        })
    }

    /// Like [`Self::on_core`], for work that is of no use once nobody waits
    /// for it: that stops it.
    async fn on_core_while_wanted<T, Work, Doing>(&self, work: Work) -> Result<Option<T>, BridgeError>
    where
        T: Send + 'static,
        Work: FnOnce() -> Doing + Send + 'static,
        Doing: Future<Output = Result<Option<T>, BridgeError>> + 'static,
    {
        // Dropped together with the call.
        let (_wanted, mut unwanted) = tokio::sync::oneshot::channel::<()>();
        self.on_core(move || async move {
            tokio::select! {
                answer = work() => answer,
                _ = &mut unwanted => Ok(None),
            }
        })
        .await
    }

    /// Asks the connected server, off the thread of the core.
    async fn ask<T, Ask, Asking>(&self, ask: Ask) -> Result<T, BridgeError>
    where
        T: Send + 'static,
        Ask: FnOnce(Server) -> Asking + Send + 'static,
        Asking: Future<Output = girens_model::Result<T>> + Send + 'static,
    {
        self.on_core(move || async move {
            let server = server()?;
            Ok(girens_core::runtime::run(ask(server)).await?)
        })
        .await
    }
}

/// The settings, on the thread of the core.
fn settings() -> Rc<host::StoredSettings> {
    STATE
        .with_borrow(|state| state.settings.clone())
        .expect("the settings are there before the first call")
}

/// The connected server, on the thread of the core.
fn server() -> Result<Server, BridgeError> {
    Session::current()
        .server()
        .ok_or_else(BridgeError::not_connected)
}
