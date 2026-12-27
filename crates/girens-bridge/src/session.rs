//! Who is signed in, and to which server.
//!
//! At start an application calls [`Bridge::prepare`], then
//! [`Bridge::restore_account`] and [`Bridge::connect_stored_server`]; what
//! these answer tells whether to show the library, a choice of servers or
//! the page to sign in at.

use girens_core::backend::Feature;
use girens_core::session::Session;
use girens_core::store;
use girens_core::task;
#[cfg(not(target_arch = "wasm32"))]
use girens_model::ItemId;

use crate::types::{
    Account, AccountKind, BrowserLogin, JellyfinFound, Profile, ServerChoice, ServerInfo,
};
use crate::{reset_for_user_change, server, Bridge, BridgeError, STATE};

fn account(stored: &store::Account, active: Option<&str>) -> Account {
    Account {
        id: stored.id.clone(),
        kind: match stored.kind {
            store::AccountKind::Plex => AccountKind::Plex,
            store::AccountKind::Server => AccountKind::Server,
            store::AccountKind::Ister => AccountKind::Ister,
            store::AccountKind::Jellyfin => AccountKind::Jellyfin,
        },
        name: stored.name.clone(),
        thumb: stored.thumb.clone(),
        profile_id: stored.profile.clone(),
        server_url: stored.server.as_ref().map(|server| server.url.clone()),
        server_id: stored.server.as_ref().map(|server| server.uuid.clone()),
        active: active == Some(stored.id.as_str()),
    }
}

/// What follows every connection: the copies of the user are looked up,
/// what was watched without the server is told, and old covers go.
pub(crate) fn after_connect() {
    let session = Session::current();
    let (Some(server), Some(user)) = (session.server(), session.user_key()) else {
        return;
    };
    girens_core::covers::tidy(&server);
    girens_core::sync::Sync::current().rescan(server.machine_identifier(), &user);
    if let Some(link) = girens_core::remote::Link::current() {
        link.attach();
    }
    task::spawn_local(async move { girens_core::sync::push_progress(&server, &user).await });
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Hands over what earlier versions stored. Call it first, once.
    pub async fn prepare(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            Session::current().prepare().await;
            Ok(())
        })
        .await
    }

    /// The accounts that are signed in on this device.
    pub async fn accounts(&self) -> Result<Vec<Account>, BridgeError> {
        self.on_core(|| async {
            let session = Session::current();
            let active = session.account_id();
            let accounts = session.accounts();
            Ok(accounts
                .iter()
                .map(|stored| account(stored, active.as_deref()))
                .collect())
        })
        .await
    }

    /// Whether the account `id` can be reached now: its server answers, or
    /// plex.tv does for an account of plex.tv. Any answer counts, also one
    /// that refuses.
    pub async fn account_reachable(&self, id: String) -> Result<bool, BridgeError> {
        self.on_core(move || async move {
            let accounts = Session::current().accounts();
            let Some(stored) = accounts.iter().find(|stored| stored.id == id) else {
                return Ok(false);
            };
            let url = match &stored.server {
                // An address is kept as the user typed it.
                Some(server) => girens_ister::auth::with_scheme(&server.url),
                None => "https://plex.tv/api/v2/ping".to_owned(),
            };
            let Ok(client) = girens_model::net::client_builder().build() else {
                return Ok(false);
            };
            // Requests are made where the network is waited for.
            let answer = girens_core::runtime::run(async move {
                client
                    .get(url)
                    .timeout(std::time::Duration::from_secs(6))
                    .send()
                    .await
            });
            if let Err(err) = answer.await.as_ref() {
                log::info!("An account does not answer: {err}");
                return Ok(false);
            }
            Ok(true)
        })
        .await
    }

    /// Signs in at plex.tv with what was kept of the last time, as the
    /// profile that was active. `false`: the account in use is not one of
    /// plex.tv, or there is none.
    pub async fn restore_account(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async { Ok(Session::current().restore_account().await?) })
            .await
    }

    /// Like [`Self::restore_account`], but as nobody yet: follow it with
    /// [`Self::switch_profile`]. For when [`Self::asks_profile_at_start`].
    pub async fn restore_account_to_choose(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async { Ok(Session::current().restore_account_to_choose().await?) })
            .await
    }

    /// Whether to ask who is watching at start: the user wants that, and
    /// there is more than one profile.
    pub async fn asks_profile_at_start(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async { Ok(Session::current().asks_profile_at_start()) })
            .await
    }

    /// Connects to the server the account in use used last. `false`: there
    /// is none, or the active user has no token for it.
    pub async fn connect_stored_server(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async {
            let connected = Session::current().connect_stored_server().await?;
            if connected {
                after_connect();
            }
            Ok(connected)
        })
        .await
    }

    /// Signs in to a Plex server by its address and a token, and remembers
    /// that as an account.
    pub async fn connect_url(&self, url: String, token: String) -> Result<(), BridgeError> {
        self.on_core(|| async {
            reset_for_user_change();
            Session::current().connect_url(url, token).await?;
            after_connect();
            Ok(())
        })
        .await
    }

    /// The servers the active profile can use; none without plex.tv.
    pub async fn servers(&self) -> Result<Vec<ServerChoice>, BridgeError> {
        self.on_core(|| async {
            let servers = Session::current().servers().await?;
            let choices = servers
                .iter()
                .map(|server| ServerChoice {
                    id: server.client_identifier.clone(),
                    name: server.name.clone(),
                    owned: server.owned,
                })
                .collect();
            STATE.with_borrow_mut(|state| state.servers = servers);
            Ok(choices)
        })
        .await
    }

    /// Connects to one of [`Self::servers`].
    pub async fn connect_server(&self, id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let known = STATE.with_borrow(|state| {
                state
                    .servers
                    .iter()
                    .find(|server| server.client_identifier == id)
                    .cloned()
            });
            let Some(resource) = known else {
                return Err(BridgeError::NotFound {
                    message: format!("no server {id} was listed"),
                });
            };
            reset_for_user_change();
            Session::current().connect_resource(&resource).await?;
            after_connect();
            Ok(())
        })
        .await
    }

    /// The server that is connected, if any.
    pub async fn server(&self) -> Result<Option<ServerInfo>, BridgeError> {
        self.on_core(|| async {
            Ok(Session::current().server().map(|server| ServerInfo {
                id: server.machine_identifier().to_owned(),
                name: server.friendly_name().map(str::to_owned),
                host: server.host(),
                can_download: server.supports(Feature::Downloads),
                // The Chromecasts on the network are listed there too, whatever
                // the server; a browser cannot reach them.
                can_remote: cfg!(not(target_arch = "wasm32")) || server.supports(Feature::Remote),
                can_choose_resolution: server.supports(Feature::TranscodeResolution),
                can_smart_playlists: server.supports(Feature::SmartPlaylists),
                has_account_settings: server.as_ister().is_some(),
                has_devices: server.as_ister().is_some(),
            }))
        })
        .await
    }

    /// Starts a sign-in at plex.tv through the browser. Open the page,
    /// then ask [`Self::finish_plex_login`] every few seconds.
    pub async fn start_plex_login(&self) -> Result<BrowserLogin, BridgeError> {
        self.on_core(|| async {
            let (url, sign_in) = Session::current().start_browser_login().await?;
            let login = BrowserLogin {
                url,
                link_code: Some(sign_in.link_code().to_owned()),
                link_page: Some(girens_plex::myplex::LINK_PAGE.to_owned()),
            };
            STATE.with_borrow_mut(|state| state.plex_login = Some(sign_in));
            Ok(login)
        })
        .await
    }

    /// Whether the user has approved the sign-in at plex.tv by now; if so,
    /// the account is signed in and in use.
    pub async fn finish_plex_login(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async {
            let Some(sign_in) = STATE.with_borrow(|state| state.plex_login.clone()) else {
                return Err(BridgeError::NotConnected {
                    message: "no sign-in at plex.tv was started".into(),
                });
            };
            let signed_in = Session::current().finish_browser_login(&sign_in).await?;
            if signed_in {
                STATE.with_borrow_mut(|state| state.plex_login = None);
            }
            Ok(signed_in)
        })
        .await
    }

    /// Signs in at plex.tv with a username or e-mail address and a
    /// password; `verification_code` is that of the authenticator of an
    /// account with two-factor authentication, and empty otherwise. The
    /// account is in use afterwards.
    pub async fn plex_password_login(
        &self,
        login: String,
        password: String,
        verification_code: String,
    ) -> Result<(), BridgeError> {
        self.on_core(|| async {
            Session::current()
                .login(login, password, verification_code)
                .await?;
            Ok(())
        })
        .await
    }

    /// The name of the Ister server at `address`, to tell the user what was
    /// found there before signing in.
    pub async fn find_ister(&self, address: String) -> Result<String, BridgeError> {
        self.on_core(|| async { Ok(Session::current().find_ister(address).await?) })
            .await
    }

    /// Prepares signing in to the Ister server at `address` in the browser.
    /// Open the page and call [`Self::finish_ister_login`], which waits.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn start_ister_login(&self, address: String) -> Result<BrowserLogin, BridgeError> {
        self.on_core(|| async {
            let pending = Session::current().start_ister_login(address).await?;
            let login = BrowserLogin {
                url: pending.url.clone(),
                link_code: None,
                link_page: None,
            };
            STATE.with_borrow_mut(|state| state.ister_login = Some(pending));
            Ok(login)
        })
        .await
    }

    /// Like [`Self::start_ister_login`], for a device without a browser,
    /// like a television: show the code and the page to type it at on
    /// another device (and the address as a QR code, which has the code in
    /// it), and call [`Self::finish_ister_login`], which waits.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn start_ister_device_login(&self, address: String) -> Result<BrowserLogin, BridgeError> {
        self.on_core(|| async {
            let pending = Session::current().start_ister_device_login(address).await?;
            let (link_page, link_code) = pending.link.clone().unzip();
            let login = BrowserLogin {
                url: pending.url.clone(),
                link_code,
                link_page,
            };
            STATE.with_borrow_mut(|state| state.ister_login = Some(pending));
            Ok(login)
        })
        .await
    }

    /// Waits until the user has signed in to the Ister server in the
    /// browser, then connects to it. [`Self::cancel_login`] ends the wait.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn finish_ister_login(&self) -> Result<(), BridgeError> {
        let (done, answer) = tokio::sync::oneshot::channel();
        self.main.invoke(move || {
            let Some(pending) = STATE.with_borrow_mut(|state| state.ister_login.take()) else {
                let _ = done.send(Err(BridgeError::NotConnected {
                    message: "no sign-in to an Ister server was started".into(),
                }));
                return;
            };
            let waiting = task::spawn_local(async move {
                reset_for_user_change();
                let finished = Session::current().finish_ister_login(pending).await;
                STATE.with_borrow_mut(|state| state.waiting = None);
                if finished.is_ok() {
                    after_connect();
                }
                let _ = done.send(finished.map_err(BridgeError::from));
            });
            STATE.with_borrow_mut(|state| state.waiting = Some(waiting));
        });
        answer.await.unwrap_or_else(|_| {
            Err(BridgeError::Stopped {
                message: "the sign-in was given up".into(),
            })
        })
    }

    /// The Jellyfin server at `address`, to tell the user what was found
    /// there and whether it takes a code to sign in with.
    pub async fn find_jellyfin(&self, address: String) -> Result<JellyfinFound, BridgeError> {
        self.on_core(|| async {
            let found = Session::current().find_jellyfin(address).await?;
            Ok(JellyfinFound {
                url: found.url,
                name: found.name,
                quick_connect: found.quick_connect,
            })
        })
        .await
    }

    /// Signs in to the Jellyfin server at `address` with a name and a
    /// password, and connects to it. `Unauthorized` means the server does
    /// not know that pair.
    pub async fn jellyfin_login(
        &self,
        address: String,
        name: String,
        password: String,
    ) -> Result<(), BridgeError> {
        self.on_core(|| async {
            let session = Session::current();
            // Before anything is stopped for it: is the pair any good?
            session.sign_in_jellyfin(address, name, password).await?;
            reset_for_user_change();
            after_connect();
            Ok(())
        })
        .await
    }

    /// Asks the Jellyfin server at `address` for a code to sign in with
    /// (Quick Connect). Show it, and ask [`Self::finish_jellyfin_code`]
    /// every few seconds whether it was approved on another device.
    pub async fn start_jellyfin_code(&self, address: String) -> Result<String, BridgeError> {
        self.on_core(|| async {
            let pending = Session::current().start_jellyfin_code(address).await?;
            let code = pending.code.clone();
            STATE.with_borrow_mut(|state| state.jellyfin_code = Some(pending));
            Ok(code)
        })
        .await
    }

    /// Whether the code of [`Self::start_jellyfin_code`] was approved by
    /// now; if so, the account is signed in and connected. An error means
    /// the code is no longer good: start again.
    pub async fn finish_jellyfin_code(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async {
            let Some(pending) = STATE.with_borrow_mut(|state| state.jellyfin_code.take()) else {
                return Err(BridgeError::NotConnected {
                    message: "no sign-in with a code was started".into(),
                });
            };
            let signed_in = Session::current().check_jellyfin_code(&pending).await?;
            if signed_in {
                reset_for_user_change();
                after_connect();
            } else {
                // Unless it was given up meanwhile.
                STATE.with_borrow_mut(|state| state.jellyfin_code = Some(pending));
            }
            Ok(signed_in)
        })
        .await
    }

    /// Gives up a sign-in that waits for the browser.
    pub async fn cancel_login(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            let waiting = STATE.with_borrow_mut(|state| {
                state.plex_login = None;
                state.ister_code = None;
                state.jellyfin_code = None;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    state.ister_login = None;
                }
                state.waiting.take()
            });
            if let Some(waiting) = waiting {
                waiting.abort();
            }
            Ok(())
        })
        .await
    }

    /// The profiles of the Plex Home of the account in use; none for an
    /// account that has no profiles.
    pub async fn profiles(&self) -> Result<Vec<Profile>, BridgeError> {
        self.on_core(|| async {
            let profiles = Session::current().profiles().await;
            Ok(profiles.iter().map(Profile::from).collect())
        })
        .await
    }

    /// Continues as another profile of the Plex Home; `pin` for one that
    /// is protected. The server is to be connected again after it.
    pub async fn switch_profile(&self, id: String, pin: Option<String>) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let session = Session::current();
            let profiles = session.profiles().await;
            let Some(profile) = profiles.iter().find(|profile| profile.uuid == id) else {
                return Err(BridgeError::NotFound {
                    message: format!("no profile {id}"),
                });
            };
            reset_for_user_change();
            Ok(session.switch_profile(profile, pin).await?)
        })
        .await
    }

    /// Makes another account the one in use, not signed in yet: follow it
    /// with what an application does at start.
    pub async fn switch_account(&self, id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            reset_for_user_change();
            Session::current().switch_account(&id);
            Ok(())
        })
        .await
    }

    /// Signs an account out: forgets it, its tokens and what was kept for
    /// its users.
    pub async fn remove_account(&self, id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let session = Session::current();
            if session.account_id().as_deref() == Some(id.as_str()) {
                reset_for_user_change();
            }
            session.remove_account(&id).await;
            Ok(())
        })
        .await
    }

    /// The file with the picture `picture` (the `cover` or `art` of an
    /// item) of the item `item`, downloaded when it was not there yet, in
    /// a size that fits `width` by `height` pixels on screen: a little
    /// larger at most, so that it is sharp without fetching more than is
    /// shown. `None` when it cannot be had; the reason is logged. Giving up
    /// on the call stops the download.
    pub async fn cover(
        &self,
        item: String,
        picture: String,
        width: u32,
        height: u32,
    ) -> Result<Option<String>, BridgeError> {
        // In a browser the address is the answer: the browser fetches
        // pictures, and keeps them.
        #[cfg(target_arch = "wasm32")]
        return self
            .on_core(move || async move {
                let _ = item;
                Ok(server().ok().map(|server| {
                    let size = girens_core::covers::fitting(width, height);
                    server.image_url(&picture, size.0, size.1)
                }))
            })
            .await;
        #[cfg(not(target_arch = "wasm32"))]
        self.on_core_while_wanted(move || async move {
            use girens_core::covers;
            let Ok(server) = server() else {
                // Without a server there is what was fetched before, of the
                // one that was used last.
                let kept = Session::current().machine_identifier().and_then(|machine| {
                    covers::kept(&girens_core::host::cache_dir_of(&machine), ItemId::new(&item), &picture)
                });
                return Ok(kept.map(|file| file.to_string_lossy().into_owned()));
            };
            let size = covers::fitting(width, height);
            let file = covers::target_sized(&server, ItemId::new(&item), &picture, size);
            if let Err(err) = covers::fetch_sized(&server, &picture, size, &file).await {
                log::warn!("Could not download the image for {item}: {err}");
                return Ok(None);
            }
            Ok(Some(file.to_string_lossy().into_owned()))
        })
        .await
    }
}
