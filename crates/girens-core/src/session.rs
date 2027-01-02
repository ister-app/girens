//! Who is signed in: the accounts that are remembered, the one in use, the
//! profile of its Plex Home that is active, and the connected server.
//!
//! All methods are called on the main thread; network work is handed to
//! [`runtime`]. What is remembered between runs lives in [`store`] (who),
//! the settings (which account is in use) and the keyring (the tokens).

use std::cell::RefCell;
use std::rc::Rc;

use girens_plex::myplex::{Account, MyPlex, Resource};
use girens_ister::auth::{Provider, Tokens, WellKnown};
use girens_ister::IsterServer;
use girens_jellyfin::JellyfinServer;
use girens_model::{Error, Result};
use girens_plex::{ClientInfo, PlexServer};

use crate::backend::Server;
use crate::host::{self, Settings};
use crate::i18n::gettext;
use crate::store::{AccountKind, Profile, StoredServer};
use crate::{runtime, secrets, store, sync, task};

#[derive(Default)]
struct State {
    /// The account in use; see [`store::Account::id`].
    account_id: Option<String>,
    /// Whose sort orders and offline copies apply.
    user: Option<String>,
    /// The plex.tv session that was signed in with.
    account: Option<MyPlex>,
    /// The plex.tv session of the active profile: `account` itself, or a
    /// member of its Plex Home.
    profile: Option<MyPlex>,
    server: Option<Server>,
}

/// A sign-in to an Ister server by a page in the browser, which leaves for
/// the provider and is loaded anew when it comes back: kept as text
/// meanwhile.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct IsterPageLogin {
    address: String,
    name: String,
    openid_url: String,
    api_url: String,
    login: girens_ister::auth::PageLogin,
}

impl IsterPageLogin {
    /// The page to sign in at.
    pub fn url(&self) -> &str {
        self.login.url()
    }

    /// This sign-in as text, to keep while the page is away.
    pub fn written(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The sign-in that was kept as `text`.
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// A Jellyfin server that was found at an address.
#[derive(Debug, Clone)]
pub struct JellyfinFound {
    /// The address with its scheme, to sign in at.
    pub url: String,
    pub name: String,
    /// Whether the server lets people sign in with a code that is approved
    /// on a device that is signed in already.
    pub quick_connect: bool,
}

/// A sign-in to a Jellyfin server with a code, which waits for the code
/// to be approved elsewhere.
pub struct JellyfinCode {
    /// What the user types on the other device.
    pub code: String,
    url: String,
    pending: girens_jellyfin::auth::QuickConnect,
}

/// A sign-in to an Ister server with a code that is typed on another
/// device, asked about time after time: for a page shown as a television
/// does, which has no browser to send the user to and cannot wait itself.
pub struct IsterCode {
    /// The page with the code in it already, for a QR code.
    pub url: String,
    /// The page to go to on another device.
    pub page: String,
    /// The code to type there.
    pub code: String,
    address: String,
    well_known: WellKnown,
    provider: Provider,
    login: girens_ister::auth::DeviceLogin,
}

impl IsterCode {
    /// How long to wait before asking whether the code was used.
    pub fn interval(&self) -> std::time::Duration {
        self.login.interval()
    }
}

/// A sign-in to an Ister server that waits for the browser, of this device
/// or of another one.
#[cfg(not(target_arch = "wasm32"))]
pub struct IsterLogin {
    /// The page to sign in at.
    pub url: String,
    /// For a device without a browser: the page to go to on another
    /// device, and the code to type there. `url` then has both in one.
    pub link: Option<(String, String)>,
    address: String,
    well_known: WellKnown,
    provider: Provider,
    login: IsterWay,
}

/// How a sign-in to an Ister server comes back.
#[cfg(not(target_arch = "wasm32"))]
enum IsterWay {
    /// The browser of this device returns to a port of this program.
    Browser(girens_ister::auth::Login),
    /// The provider is asked until the user has typed the code elsewhere.
    Device(girens_ister::auth::DeviceLogin),
}

pub struct Session {
    settings: Rc<dyn Settings>,
    client: ClientInfo,
    /// Where plex.tv is; a stand-in under test.
    plex_tv: String,
    state: RefCell<State>,
}

const PLEX_TV: &str = "https://plex.tv";
/// The longest any request to an Ister server is given by itself.
#[cfg(not(target_arch = "wasm32"))]
const ISTER_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

thread_local! {
    static CURRENT: RefCell<Option<Rc<Session>>> = const { RefCell::new(None) };
}

/// Where the keyring keeps the token of a profile of an account.
fn profile_secret(account_id: &str, profile_uuid: &str) -> String {
    format!("profile:{account_id}:{profile_uuid}")
}

/// Where the keyring keeps the token a user has for a server.
fn server_secret(machine_identifier: &str, user: &str) -> String {
    format!("server:{machine_identifier}:{user}")
}

impl Session {
    /// The session of the application; views use it to reach the server.
    pub fn current() -> Rc<Self> {
        CURRENT.with(|current| {
            current
                .borrow_mut()
                .get_or_insert_with(|| Self::new(&host::settings(), PLEX_TV))
                .clone()
        })
    }

    fn new(settings: &Rc<dyn Settings>, plex_tv: &str) -> Rc<Self> {
        let mut identifier = settings.string("client-identifier");
        if identifier.is_empty() {
            identifier = crate::util::random_uuid();
            if let Err(err) = settings.set_string("client-identifier", &identifier) {
                log::warn!("Could not save the client identifier: {err}");
            }
        }
        // `GIRENS_DEBUG_DEVICE=<uuid>` has a second copy on the same data
        // be another device to the server.
        #[cfg(debug_assertions)]
        if let Ok(device) = std::env::var("GIRENS_DEBUG_DEVICE") {
            identifier = device;
        }
        let session = Rc::new(Self {
            settings: settings.clone(),
            client: ClientInfo {
                identifier,
                product: "Girens".into(),
                version: host::platform().version.clone(),
                device_name: host::platform().device_name.clone(),
            },
            plex_tv: plex_tv.to_owned(),
            state: RefCell::default(),
        });

        // Earlier versions knew one user; what they stored becomes that
        // user's.
        let server = match (session.setting("server-uuid"), session.setting("server-url")) {
            (Some(uuid), Some(url)) => Some(StoredServer { uuid, url }),
            _ => None,
        };
        let migration = store::migrate(session.setting("user-uuid").as_deref(), server.as_ref());
        if let Some(migration) = migration {
            session.set_setting("user-uuid", &migration.account);
        }
        if let Some(id) = session.setting("user-uuid") {
            session.use_account(&id);
        }
        session
    }

    /// Makes the remembered account `id` the one in use, not signed in yet.
    fn use_account(&self, id: &str) {
        let stored = store::account(id);
        *self.state.borrow_mut() = State {
            user: stored.as_ref().map(|stored| stored.user_key().to_owned()),
            account_id: stored.map(|stored| stored.id),
            ..State::default()
        };
        let active = self.account_id().unwrap_or_default();
        self.set_setting("user-uuid", &active);
    }

    /// The plex.tv details of the active profile.
    pub fn account(&self) -> Option<Account> {
        self.state
            .borrow()
            .profile
            .as_ref()
            .map(|myplex| myplex.account().clone())
    }

    /// Id of the account in use.
    pub fn account_id(&self) -> Option<String> {
        self.state.borrow().account_id.clone()
    }

    /// What is remembered about the account in use.
    pub fn stored_account(&self) -> Option<store::Account> {
        store::account(&self.account_id()?)
    }

    /// The accounts that are signed in.
    pub fn accounts(&self) -> Vec<store::Account> {
        store::accounts()
    }

    /// Key of the active user: sort orders and offline copies are kept per
    /// user.
    pub fn user_key(&self) -> Option<String> {
        self.state.borrow().user.clone()
    }

    pub fn server(&self) -> Option<Server> {
        self.state.borrow().server.clone()
    }

    /// Whether the account in use can keep copies for watching offline.
    pub fn can_download(&self) -> bool {
        match self.server() {
            Some(server) => server.supports(crate::backend::Feature::Downloads),
            None => self.account_id().is_some(),
        }
    }

    /// Identifier of the connected server, or of the one used last when
    /// there is no connection; its cache directory is named after it.
    /// What this copy of Girens is known by to the servers.
    pub fn client_identifier(&self) -> &str {
        &self.client.identifier
    }

    pub fn machine_identifier(&self) -> Option<String> {
        self.server()
            .map(|server| server.machine_identifier().to_owned())
            .or_else(|| Some(self.stored_account()?.server?.uuid))
    }

    fn setting(&self, key: &str) -> Option<String> {
        Some(self.settings.string(key)).filter(|value| !value.is_empty())
    }

    fn set_setting(&self, key: &str, value: &str) {
        if self.settings.string(key) == value {
            return;
        }
        if let Err(err) = self.settings.set_string(key, value) {
            log::warn!("Could not save {key}: {err}");
        }
    }

    async fn token(&self, key: &str) -> Option<String> {
        match secrets::lookup(key).await {
            Ok(Some(token)) => return Some(token),
            Ok(None) => {}
            Err(err) => log::warn!("Could not read from the keyring: {err}"),
        }
        // The Python version wrote tokens to its config file when no Secret
        // Service was available. Such a token moves to the keyring as soon
        // as that works, and is then removed from the file.
        let token = store::legacy_token(key)?;
        let attributes = vec![("uuid", key.to_owned())];
        match secrets::store("Girens token", attributes, token.clone()).await {
            Ok(()) => store::remove_legacy_token(key),
            Err(err) => log::warn!("Could not move a token into the keyring: {err}"),
        }
        Some(token)
    }

    /// Puts a token of the account `account_id` in the keyring under `key`
    /// and notes that it is there, for when the account signs out.
    async fn keep_token(
        account_id: &str,
        label: &'static str,
        mut attributes: Vec<(&'static str, String)>,
        key: String,
        token: String,
    ) {
        // Usually it is there already, from the last time.
        let known = matches!(secrets::lookup(&key).await, Ok(Some(stored)) if stored == token);
        if !known {
            attributes.push(("uuid", key.clone()));
            if let Err(err) = secrets::store(label, attributes, token).await {
                log::warn!("Could not store a token in the keyring: {err}");
                return;
            }
        }
        store::update_account(account_id, |stored| {
            if !stored.secrets.contains(&key) {
                stored.secrets.push(key);
            }
        });
    }

    /// Finishes handing over what earlier versions stored: the token of the
    /// server and the offline copies. Called before anything connects.
    pub async fn prepare(&self) {
        let Some(migration) = store::migrate(None, None) else {
            return;
        };
        if let Some(machine) = &migration.server {
            match secrets::lookup(machine).await {
                Ok(Some(token)) => {
                    let key = server_secret(machine, &migration.user);
                    let attributes = vec![("name", String::new()), ("url", String::new())];
                    Self::keep_token(
                        &migration.account,
                        "Girens server token",
                        attributes,
                        key,
                        token,
                    )
                    .await;
                    if let Err(err) = secrets::clear(machine).await {
                        log::warn!("Could not remove a token from the keyring: {err}");
                    }
                }
                Ok(None) => {}
                // Without keyring nothing can be moved now; try again next
                // time.
                Err(err) => {
                    log::warn!("Could not read from the keyring: {err}");
                    return;
                }
            }
            sync::adopt_downloads(machine, &migration.user);
        }
        if migration.account == migration.user {
            store::update_account(&migration.account, |stored| {
                if stored.kind == AccountKind::Plex && !stored.secrets.contains(&stored.id) {
                    stored.secrets.push(stored.id.clone());
                }
            });
        }
        store::finish_migration();
    }

    /// URL of the server that was used last, for status messages.
    pub fn stored_server_url(&self) -> Option<String> {
        Some(self.stored_account()?.server?.url)
    }

    /// Whether to ask who is watching at start, instead of continuing as
    /// the profile that was active: the user wants that, and there is more
    /// than one profile to choose from.
    pub fn asks_profile_at_start(&self) -> bool {
        self.settings.boolean("ask-profile-at-start")
            && self.stored_account().is_some_and(|stored| {
                stored.kind == AccountKind::Plex && stored.profiles.len() > 1
            })
    }

    /// Whether a profile is active. Not between signing in at start and
    /// choosing who is watching.
    pub fn has_profile(&self) -> bool {
        self.state.borrow().profile.is_some()
    }

    /// Signs in at plex.tv with the token kept for the account in use.
    /// `None` when that is not a plex.tv account, or has no token.
    async fn sign_in_stored(&self) -> Result<Option<(store::Account, MyPlex)>> {
        let Some(stored) = self
            .stored_account()
            .filter(|stored| stored.kind == AccountKind::Plex)
        else {
            return Ok(None);
        };
        let Some(token) = self.token(&stored.id).await else {
            return Ok(None);
        };
        let (client, plex_tv) = (self.client.clone(), self.plex_tv.clone());
        let account =
            runtime::run(async move { MyPlex::with_token_at(&plex_tv, &token, &client).await })
                .await?;
        Ok(Some((stored, account)))
    }

    /// Signs in to the account in use without continuing as anyone, so that
    /// a profile can be chosen with [`Self::switch_profile`]. `Ok(false)`
    /// means there is no plex.tv account to restore.
    pub async fn restore_account_to_choose(&self) -> Result<bool> {
        let Some((stored, account)) = self.sign_in_stored().await? else {
            return Ok(false);
        };
        // Someone else may have become active while plex.tv was asked;
        // this account must not end up as theirs.
        if self.account_id().as_deref() != Some(&stored.id) {
            return Ok(false);
        }
        self.remember_details(&account);
        let mut state = self.state.borrow_mut();
        state.account = Some(account);
        state.profile = None;
        state.server = None;
        Ok(true)
    }

    /// Signs in with the tokens of an earlier session: the account in use
    /// and the profile that was active. `Ok(false)` means there is no
    /// plex.tv account to restore.
    pub async fn restore_account(&self) -> Result<bool> {
        let Some((stored, account)) = self.sign_in_stored().await? else {
            return Ok(false);
        };
        let (client, plex_tv) = (self.client.clone(), self.plex_tv.clone());

        let other_profile = stored.profile.clone().filter(|uuid| *uuid != stored.id);
        let profile = match other_profile {
            None => account.clone(),
            Some(uuid) => {
                let restored = match self.token(&profile_secret(&stored.id, &uuid)).await {
                    Some(token) => {
                        runtime::run(async move {
                            MyPlex::with_token_at(&plex_tv, &token, &client).await
                        })
                        .await
                    }
                    None => Err(Error::Unauthorized),
                };
                match restored {
                    Ok(profile) => profile,
                    Err(err) if err.is_network() => return Err(err),
                    Err(err) => {
                        log::warn!("Could not continue as the profile used last: {err}");
                        // Its own profile is what the account falls back
                        // to, unless that takes a PIN nobody has given.
                        let own_is_protected = stored
                            .profiles
                            .iter()
                            .any(|profile| profile.uuid == stored.id && profile.protected);
                        if own_is_protected {
                            return Err(Error::Unauthorized);
                        }
                        store::update_account(&stored.id, |stored| stored.profile = None);
                        let mut state = self.state.borrow_mut();
                        state.user = Some(stored.id.clone());
                        // A connection made meanwhile was the other profile's.
                        state.server = None;
                        account.clone()
                    }
                }
            }
        };

        // Someone else may have become active while plex.tv was asked;
        // this account must not end up as theirs.
        if self.account_id().as_deref() != Some(&stored.id) {
            return Ok(false);
        }
        self.remember_details(&account);
        let mut state = self.state.borrow_mut();
        state.account = Some(account);
        state.profile = Some(profile);
        Ok(true)
    }

    /// Keeps the name and avatar of an account for the list of accounts.
    fn remember_details(&self, account: &MyPlex) {
        let details = account.account().clone();
        store::update_account(&details.uuid, |stored| {
            stored.name = details
                .title
                .or(details.username)
                .or(details.email)
                .unwrap_or_default();
            stored.thumb = details.thumb;
        });
    }

    pub async fn login(
        &self,
        login: String,
        password: String,
        verification_code: String,
    ) -> Result<()> {
        let client = self.client.clone();
        let myplex = runtime::run(async move {
            MyPlex::sign_in(&login, &password, Some(&verification_code), &client).await
        })
        .await?;
        self.add_account(myplex).await;
        Ok(())
    }

    /// Starts a sign-in through the browser and returns the page to open
    /// and what to wait for.
    pub async fn start_browser_login(
        &self,
    ) -> Result<(String, girens_plex::myplex::BrowserSignIn)> {
        let client = self.client.clone();
        let sign_in = runtime::run({
            let client = client.clone();
            async move { MyPlex::start_browser_sign_in(&client).await }
        })
        .await?;
        Ok((sign_in.auth_url(&client), sign_in))
    }

    /// Whether the user has approved `sign_in` by now; if so the account is
    /// signed in.
    pub async fn finish_browser_login(
        &self,
        sign_in: &girens_plex::myplex::BrowserSignIn,
    ) -> Result<bool> {
        let (client, sign_in) = (self.client.clone(), sign_in.clone());
        let checked =
            runtime::run(async move { MyPlex::check_browser_sign_in(&sign_in, &client).await });
        match checked.await? {
            Some(myplex) => {
                self.add_account(myplex).await;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Remembers an account that just signed in and makes it the one in
    /// use, as itself. Its server is still to be connected.
    async fn add_account(&self, myplex: MyPlex) {
        let details = myplex.account().clone();
        let id = details.uuid.clone();
        let mut stored = store::account(&id).unwrap_or_default();
        stored.id.clone_from(&id);
        stored.kind = AccountKind::Plex;
        stored.profile = None;
        store::save_account(&stored);
        self.remember_details(&myplex);

        self.use_account(&id);
        {
            let mut state = self.state.borrow_mut();
            state.account = Some(myplex.clone());
            state.profile = Some(myplex);
        }
        let attributes = vec![
            ("username", details.username.unwrap_or_default()),
            ("email", details.email.unwrap_or_default()),
        ];
        Self::keep_token(&id, "Girens token", attributes, id.clone(), details.auth_token)
            .await;
    }

    // Ister

    pub(crate) fn http() -> girens_model::http::Client {
        static CLIENT: std::sync::OnceLock<girens_model::http::Client> = std::sync::OnceLock::new();
        CLIENT
            .get_or_init(|| {
                let builder = girens_model::net::client_builder();
                // An Ister server makes parts of a stream when they are
                // asked for, and may be silent for as long as that takes.
                #[cfg(not(target_arch = "wasm32"))]
                let builder = builder.read_timeout(ISTER_READ_TIMEOUT);
                builder.build().unwrap_or_default()
            })
            .clone()
    }

    /// The name of the Ister server at `address`, to tell the user what was
    /// found there before signing in.
    pub async fn find_ister(&self, address: String) -> Result<String> {
        runtime::run(async move {
            let found = girens_ister::auth::discover(&Self::http(), &address).await?;
            Ok(found.name)
        })
        .await
    }

    /// Finds the Ister server at `address` and prepares signing in to it in
    /// the browser. When someone is signed in to that server already, the
    /// provider is told to ask who it is this time, so that another user can
    /// be added. An account elsewhere (plex.tv, another Ister server) is no
    /// reason to: the browser may then simply still be signed in.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn start_ister_login(&self, address: String) -> Result<IsterLogin> {
        let signed_in_at = self.ister_servers_signed_in_at();
        let pages = girens_ister::auth::Pages {
            signed_in: gettext("You are signed in. You can close this page and return to Girens."),
            failed: gettext("Signing in did not work. Return to Girens to try again."),
        };
        runtime::run(async move {
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &address).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            let ask_again =
                signed_in_at.contains(&girens_ister::machine_identifier(&well_known.api_url));
            let login = girens_ister::auth::Login::start(provider.clone(), ask_again, pages).await?;
            Ok(IsterLogin {
                url: login.url.clone(),
                link: None,
                address,
                well_known,
                provider,
                login: IsterWay::Browser(login),
            })
        })
        .await
    }

    /// Like [`Self::start_ister_login`], for a device without a browser,
    /// like a television: the user signs in on another device, with the
    /// code in [`IsterLogin::link`].
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn start_ister_device_login(&self, address: String) -> Result<IsterLogin> {
        runtime::run(async move {
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &address).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            let login = girens_ister::auth::DeviceLogin::start(&http, provider.clone()).await?;
            Ok(IsterLogin {
                url: login.url.clone(),
                link: Some((login.page.clone(), login.code.clone())),
                address,
                well_known,
                provider,
                login: IsterWay::Device(login),
            })
        })
        .await
    }

    /// Asks the provider of the Ister server at `address` for a code to
    /// sign in with on another device. Show [`IsterCode::page`] and
    /// [`IsterCode::code`], and ask [`Self::check_ister_code`] every
    /// [`IsterCode::interval`] whether it was used.
    pub async fn start_ister_code(&self, address: String) -> Result<IsterCode> {
        runtime::run(async move {
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &address).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            let login = girens_ister::auth::DeviceLogin::start(&http, provider.clone()).await?;
            Ok(IsterCode {
                url: login.url.clone(),
                page: login.page.clone(),
                code: login.code.clone(),
                address,
                well_known,
                provider,
                login,
            })
        })
        .await
    }

    /// Whether the code was used: then the account is signed in and
    /// remembered, and `None` is given. Otherwise the sign-in is given
    /// back, to ask again later. An error means the code is no longer good.
    pub async fn check_ister_code(&self, pending: IsterCode) -> Result<Option<IsterCode>> {
        let IsterCode {
            url,
            page,
            code,
            address,
            well_known,
            provider,
            mut login,
        } = pending;
        let (login, answer) = runtime::run(async move {
            let answer = login.check(&Self::http()).await;
            (login, answer)
        })
        .await;
        match answer? {
            Some(tokens) => {
                self.remember_ister(address, well_known, provider, tokens).await?;
                Ok(None)
            }
            None => Ok(Some(IsterCode {
                url,
                page,
                code,
                address,
                well_known,
                provider,
                login,
            })),
        }
    }

    /// The Ister servers someone is signed in to.
    fn ister_servers_signed_in_at(&self) -> Vec<String> {
        self.accounts()
            .into_iter()
            .filter(|account| account.kind == AccountKind::Ister)
            .filter_map(|account| account.server.map(|server| server.uuid))
            .collect()
    }

    /// Like [`Self::start_ister_login`], for a page in the browser:
    /// `redirect` is the address of the page, where the provider sends the
    /// browser back to. Keep what this gives, go to its
    /// [`IsterPageLogin::url`], and hand both to
    /// [`Self::finish_ister_page_login`] when the page is loaded again.
    pub async fn start_ister_page_login(
        &self,
        address: String,
        redirect: String,
    ) -> Result<IsterPageLogin> {
        let signed_in_at = self.ister_servers_signed_in_at();
        runtime::run(async move {
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &address).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            let ask_again =
                signed_in_at.contains(&girens_ister::machine_identifier(&well_known.api_url));
            let login = girens_ister::auth::PageLogin::start(provider, ask_again, &redirect)?;
            Ok(IsterPageLogin {
                address,
                name: well_known.name,
                openid_url: well_known.openid_url,
                api_url: well_known.api_url,
                login,
            })
        })
        .await
    }

    /// Reads what the provider sent the browser back with, at `returned`,
    /// then connects and remembers the account. `Some` is an address to go
    /// to instead: the provider is asked once more, and `pending` (changed)
    /// is to be kept again first.
    pub async fn finish_ister_page_login(
        &self,
        pending: &mut IsterPageLogin,
        returned: String,
    ) -> Result<Option<String>> {
        let mut login = pending.login.clone();
        let (login, answer) = runtime::run(async move {
            let answer = login.finish(&Self::http(), &returned).await;
            (login, answer)
        })
        .await;
        pending.login = login;
        let tokens = match answer? {
            girens_ister::auth::PageAnswer::Tokens(tokens) => tokens,
            girens_ister::auth::PageAnswer::Go(address) => return Ok(Some(address)),
        };
        let well_known = WellKnown {
            name: pending.name.clone(),
            openid_url: pending.openid_url.clone(),
            api_url: pending.api_url.clone(),
        };
        let provider = pending.login.provider().clone();
        self.remember_ister(pending.address.clone(), well_known, provider, tokens)
            .await?;
        Ok(None)
    }

    /// Waits until the user has signed in in the browser, then connects and
    /// remembers the account. Dropping the future gives up the sign-in.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn finish_ister_login(&self, pending: IsterLogin) -> Result<()> {
        let IsterLogin {
            address,
            well_known,
            provider,
            login,
            ..
        } = pending;
        let tokens = runtime::run(async move {
            match login {
                IsterWay::Browser(login) => login.finish(&Self::http()).await,
                IsterWay::Device(login) => login.finish(&Self::http()).await,
            }
        })
        .await?;
        self.remember_ister(address, well_known, provider, tokens).await
    }

    /// Connects to the Ister server someone just signed in to, and
    /// remembers the account.
    pub(crate) async fn remember_ister(
        &self,
        address: String,
        well_known: WellKnown,
        provider: Provider,
        tokens: Tokens,
    ) -> Result<()> {
        let server = self
            .open_ister(well_known, provider.clone(), tokens, None)
            .await?;

        let user = server.user().clone();
        let id = store::ister_account_id(server.machine_identifier(), &user.id);
        let mut stored = store::account(&id).unwrap_or_default();
        stored.id.clone_from(&id);
        stored.kind = AccountKind::Ister;
        stored.name = user.name;
        stored.email = user.email;
        stored.profile = None;
        stored.server = Some(StoredServer {
            uuid: server.machine_identifier().to_owned(),
            url: address,
        });
        store::save_account(&stored);
        self.use_account(&id);
        self.set_ister_server(&id, server).await;
        self.forget_replaced_ister(&stored, &provider).await;
        Ok(())
    }

    /// Forgets the accounts that `current`, who just signed in, takes the
    /// place of. A server that was set up anew gives everyone another id, so
    /// the same person would be listed once more after every such time. An
    /// account goes only when it is at the same server, has the same email
    /// address, and the provider refuses its token.
    async fn forget_replaced_ister(&self, current: &store::Account, provider: &Provider) {
        let Some(email) = current.email.as_deref().filter(|email| !email.is_empty()) else {
            return;
        };
        let machine = |account: &store::Account| {
            account.server.as_ref().map(|server| server.uuid.clone())
        };
        let same_person = self.accounts().into_iter().filter(|account| {
            account.kind == AccountKind::Ister
                && account.id != current.id
                && machine(account) == machine(current)
                && account
                    .email
                    .as_deref()
                    .is_some_and(|other| other.eq_ignore_ascii_case(email))
        });
        for account in same_person {
            // Without a token there is nothing to tell that it ran out.
            let Some(refresh) = self.token(&account.id).await else {
                continue;
            };
            let provider = provider.clone();
            let answer = runtime::run(async move {
                girens_ister::auth::refresh(&Self::http(), &provider, &refresh).await
            })
            .await;
            match answer {
                Err(Error::Unauthorized) => self.remove_account(&account.id).await,
                // It still works, and the token asked with may be used up.
                Ok(tokens) => Self::keep_ister_token(&account.id, tokens.refresh).await,
                Err(err) => log::warn!("Could not tell whether an account still works: {err}"),
            }
        }
    }

    /// Connects to an Ister server. `account` is whose refresh token to
    /// replace in the keyring when the provider hands out a new one; a
    /// sign-in does not know that yet and keeps the token itself.
    async fn open_ister(
        &self,
        well_known: WellKnown,
        provider: Provider,
        tokens: Tokens,
        account: Option<String>,
    ) -> Result<IsterServer> {
        // The keeper is called from the network threads; the keyring is used
        // from the main loop.
        let main = task::main_handle();
        let keeper: girens_ister::TokenKeeper = std::sync::Arc::new(move |token: &str| {
            let (Some(account), token) = (account.clone(), token.to_owned()) else {
                return;
            };
            main.invoke(move || {
                task::spawn_local(async move {
                    Self::keep_ister_token(&account, token).await;
                });
            });
        });
        // Titles in the languages of the user, most wanted first.
        let languages = host::platform()
            .languages
            .iter()
            .filter_map(|name| name.split(['_', '.', '@']).next())
            .filter(|language| language.len() == 2 || language.len() == 3)
            .map(str::to_owned)
            .fold(Vec::new(), |mut seen: Vec<String>, language| {
                if !seen.contains(&language) {
                    seen.push(language);
                }
                seen
            });
        let labels = girens_ister::Labels {
            season: gettext("Season {}"),
            episode: gettext("Episode {}"),
            track: gettext("Track {}"),
            chapter: gettext("Chapter {}"),
            unknown: gettext("Unknown"),
            // Subtitles that are pictures rather than text; {} is their name.
            pictures: gettext("{} (pictures)"),
            language: std::sync::Arc::new(crate::i18n::language_name),
        };
        let device = self.client.identifier.clone();
        runtime::run(async move {
            IsterServer::connect(
                Self::http(),
                well_known,
                provider,
                tokens,
                girens_ister::Player {
                    languages,
                    labels,
                    device,
                },
                keeper,
            )
            .await
        })
        .await
    }

    async fn keep_ister_token(account_id: &str, token: String) {
        let attributes = vec![("kind", "ister".to_owned())];
        Self::keep_token(
            account_id,
            "Girens Ister token",
            attributes,
            account_id.to_owned(),
            token,
        )
        .await;
    }

    async fn set_ister_server(&self, account_id: &str, server: IsterServer) {
        let token = runtime::run({
            let server = server.clone();
            async move { server.refresh_token().await }
        })
        .await;
        self.state.borrow_mut().server = Some(server.into());
        Self::keep_ister_token(account_id, token).await;
    }

    /// Continues the session of an Ister account with the token kept from
    /// last time. [`Error::Unauthorized`] means it ran out: sign in again.
    async fn connect_stored_ister(&self, stored: store::Account) -> Result<bool> {
        let Some(server) = stored.server.clone() else {
            return Ok(false);
        };
        let Some(refresh) = self.token(&stored.id).await else {
            return Err(Error::Unauthorized);
        };
        let (well_known, provider, tokens) = runtime::run(async move {
            // The server of this computer runs only when the app starts it.
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            if crate::local_server::is_address(&server.url) && crate::local_server::program().is_some() {
                crate::local_server::start().await?;
            }
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &server.url).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            let tokens = girens_ister::auth::refresh(&http, &provider, &refresh).await?;
            Ok::<_, Error>((well_known, provider, tokens))
        })
        .await?;
        let connected = self
            .open_ister(well_known, provider, tokens, Some(stored.id.clone()))
            .await?;
        // Someone else may have become active while this was under way.
        if self.account_id().as_deref() != Some(&stored.id) {
            return Ok(false);
        }
        // Not known yet of an account from before it was kept.
        let email = connected.user().email.clone();
        if stored.email != email {
            store::update_account(&stored.id, |account| account.email = email);
        }
        self.set_ister_server(&stored.id, connected).await;
        Ok(true)
    }

    /// Signs the Ister session of `stored` out at its provider, as far as
    /// that can be reached.
    async fn end_ister_session(&self, stored: &store::Account) {
        let (Some(server), Some(refresh)) = (stored.server.clone(), self.token(&stored.id).await)
        else {
            return;
        };
        let ended = runtime::run(async move {
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &server.url).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            girens_ister::auth::revoke(&http, &provider, &refresh).await
        })
        .await;
        if let Err(err) = ended {
            log::warn!("Could not sign out at the provider: {err}");
        }
    }

    // Jellyfin

    fn jellyfin_http() -> girens_model::http::Client {
        static CLIENT: std::sync::OnceLock<girens_model::http::Client> = std::sync::OnceLock::new();
        CLIENT
            .get_or_init(|| girens_model::net::client_builder().build().unwrap_or_default())
            .clone()
    }

    fn jellyfin_client(&self) -> girens_jellyfin::ClientInfo {
        girens_jellyfin::ClientInfo {
            identifier: self.client.identifier.clone(),
            product: self.client.product.clone(),
            version: self.client.version.clone(),
            device_name: self.client.device_name.clone(),
        }
    }

    /// The Jellyfin server at `address`, to tell the user what was found
    /// there and how one signs in to it.
    pub async fn find_jellyfin(&self, address: String) -> Result<JellyfinFound> {
        let client = self.jellyfin_client();
        runtime::run(async move {
            let http = Self::jellyfin_http();
            let found = girens_jellyfin::auth::discover(&http, &client, &address).await?;
            let quick_connect =
                girens_jellyfin::auth::quick_connect_enabled(&http, &client, &found.url).await;
            Ok(JellyfinFound {
                name: found.server_name.unwrap_or_default(),
                url: found.url,
                quick_connect,
            })
        })
        .await
    }

    /// Signs in to the Jellyfin server at `address` with a name and a
    /// password, and remembers the account. [`Error::Unauthorized`] means
    /// the server does not know that pair.
    pub async fn sign_in_jellyfin(
        &self,
        address: String,
        name: String,
        password: String,
    ) -> Result<()> {
        let client = self.jellyfin_client();
        let (url, signed_in) = runtime::run(async move {
            let http = Self::jellyfin_http();
            let found = girens_jellyfin::auth::discover(&http, &client, &address).await?;
            let signed_in =
                girens_jellyfin::auth::sign_in(&http, &client, &found.url, &name, &password)
                    .await?;
            Ok::<_, Error>((found.url, signed_in))
        })
        .await?;
        self.remember_jellyfin(url, signed_in.token).await
    }

    /// Asks the Jellyfin server at `address` for a code to sign in with.
    /// Show [`JellyfinCode::code`] and ask [`Self::check_jellyfin_code`]
    /// every few seconds whether it was approved.
    pub async fn start_jellyfin_code(&self, address: String) -> Result<JellyfinCode> {
        let client = self.jellyfin_client();
        runtime::run(async move {
            let http = Self::jellyfin_http();
            let found = girens_jellyfin::auth::discover(&http, &client, &address).await?;
            let pending =
                girens_jellyfin::auth::QuickConnect::start(&http, &client, &found.url).await?;
            Ok(JellyfinCode {
                code: pending.code.clone(),
                url: found.url,
                pending,
            })
        })
        .await
    }

    /// Whether the code was approved: then the account is signed in and
    /// remembered. An error means the code is no longer good.
    pub async fn check_jellyfin_code(&self, code: &JellyfinCode) -> Result<bool> {
        let client = self.jellyfin_client();
        let pending = code.pending.clone();
        let signed_in = runtime::run(async move {
            pending.check(&Self::jellyfin_http(), &client).await
        })
        .await?;
        match signed_in {
            Some(signed_in) => {
                self.remember_jellyfin(code.url.clone(), signed_in.token).await?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn open_jellyfin(&self, url: String, token: String) -> Result<JellyfinServer> {
        let client = self.jellyfin_client();
        runtime::run(async move {
            JellyfinServer::connect(Self::jellyfin_http(), client, &url, &token).await
        })
        .await
    }

    /// Connects to the Jellyfin server someone just signed in to, and
    /// remembers the account.
    async fn remember_jellyfin(&self, url: String, token: String) -> Result<()> {
        let server = self.open_jellyfin(url.clone(), token.clone()).await?;
        let user = server.user().clone();
        let id = store::jellyfin_account_id(server.machine_identifier(), &user.id);
        let mut stored = store::account(&id).unwrap_or_default();
        stored.id.clone_from(&id);
        stored.kind = AccountKind::Jellyfin;
        stored.name = user.name;
        stored.profile = None;
        stored.server = Some(StoredServer {
            uuid: server.machine_identifier().to_owned(),
            url,
        });
        store::save_account(&stored);
        self.use_account(&id);
        self.state.borrow_mut().server = Some(server.into());
        let attributes = vec![("kind", "jellyfin".to_owned())];
        Self::keep_token(&id, "Girens Jellyfin token", attributes, id.clone(), token).await;
        Ok(())
    }

    /// Continues the session of a Jellyfin account with the token kept
    /// from last time. [`Error::Unauthorized`] means the server no longer
    /// takes it: sign in again.
    async fn connect_stored_jellyfin(&self, stored: store::Account) -> Result<bool> {
        let Some(server) = stored.server.clone() else {
            return Ok(false);
        };
        let Some(token) = self.token(&stored.id).await else {
            return Err(Error::Unauthorized);
        };
        let connected = self.open_jellyfin(server.url, token).await?;
        // Someone else may have become active while this was under way.
        if self.account_id().as_deref() != Some(&stored.id) {
            return Ok(false);
        }
        self.state.borrow_mut().server = Some(connected.into());
        Ok(true)
    }

    /// Ends the session of `stored` on its Jellyfin server, as far as that
    /// can be reached.
    async fn end_jellyfin_session(&self, stored: &store::Account) {
        let (Some(server), Some(token)) = (stored.server.clone(), self.token(&stored.id).await)
        else {
            return;
        };
        let client = self.jellyfin_client();
        let ended = runtime::run(async move {
            girens_jellyfin::auth::sign_out(&Self::jellyfin_http(), &client, &server.url, &token)
                .await
        })
        .await;
        if let Err(err) = ended {
            log::warn!("Could not sign out at the server: {err}");
        }
    }

    /// Connects to the server the account in use used last. `Ok(false)`
    /// means there is none, or the active user has no token for it.
    pub async fn connect_stored_server(&self) -> Result<bool> {
        if let Some(stored) = self
            .stored_account()
            .filter(|stored| stored.kind == AccountKind::Ister)
        {
            return self.connect_stored_ister(stored).await;
        }
        if let Some(stored) = self
            .stored_account()
            .filter(|stored| stored.kind == AccountKind::Jellyfin)
        {
            return self.connect_stored_jellyfin(stored).await;
        }
        let (Some(server), Some(user)) = (
            self.stored_account().and_then(|stored| stored.server),
            self.user_key(),
        ) else {
            return Ok(false);
        };
        let Some(token) = self.token(&server_secret(&server.uuid, &user)).await else {
            return Ok(false);
        };
        let client = self.client.clone();
        let connected =
            runtime::run(async move { PlexServer::connect(&server.url, &token, &client).await })
                .await?;
        // Someone else may have become active while this was under way.
        if self.user_key().as_deref() != Some(&user) {
            return Ok(false);
        }
        self.set_server(connected).await;
        Ok(true)
    }

    /// Signs in to a server by address, without a plex.tv account. The
    /// server is remembered as an account of its own.
    pub async fn connect_url(&self, url: String, token: String) -> Result<()> {
        let client = self.client.clone();
        let url = with_scheme(&url);
        let server =
            runtime::run(async move { PlexServer::connect(&url, &token, &client).await }).await?;
        let id = store::server_account_id(server.machine_identifier());
        let mut stored = store::account(&id).unwrap_or_default();
        stored.id.clone_from(&id);
        stored.kind = AccountKind::Server;
        stored.name = server
            .friendly_name()
            .map(str::to_owned)
            .or_else(|| server.base_url().host_str().map(str::to_owned))
            .unwrap_or_default();
        store::save_account(&stored);
        self.use_account(&id);
        self.set_server(server).await;
        Ok(())
    }

    /// The servers the active profile can use; none without plex.tv account.
    pub async fn servers(&self) -> Result<Vec<Resource>> {
        let Some(myplex) = self.state.borrow().profile.clone() else {
            return Ok(Vec::new());
        };
        runtime::run(async move { myplex.servers().await }).await
    }

    pub async fn connect_resource(&self, resource: &Resource) -> Result<()> {
        let Some(myplex) = self.state.borrow().profile.clone() else {
            return Err(Error::Unauthorized);
        };
        let resource = resource.clone();
        let server = runtime::run(async move { myplex.connect(&resource).await }).await?;
        self.set_server(server).await;
        Ok(())
    }

    async fn set_server(&self, server: PlexServer) {
        let (Some(account_id), Some(user)) = (self.account_id(), self.user_key()) else {
            return;
        };
        let url = server.base_url().as_str().trim_end_matches('/').to_owned();
        let machine = server.machine_identifier().to_owned();
        store::update_account(&account_id, |stored| {
            stored.server = Some(StoredServer {
                uuid: machine.clone(),
                url: url.clone(),
            });
        });
        let attributes = vec![
            (
                "name",
                server.friendly_name().unwrap_or_default().to_owned(),
            ),
            ("url", url),
        ];
        let token = server.token().to_owned();
        self.state.borrow_mut().server = Some(server.into());
        let key = server_secret(&machine, &user);
        Self::keep_token(&account_id, "Girens server token", attributes, key, token)
            .await;
    }

    /// The profiles of the Plex Home of the account in use: from plex.tv,
    /// or as they were listed last when that cannot be reached. Empty for
    /// an account that is a server.
    pub async fn profiles(&self) -> Vec<Profile> {
        let Some(stored) = self.stored_account() else {
            return Vec::new();
        };
        let Some(account) = self.state.borrow().account.clone() else {
            return stored.profiles;
        };
        match runtime::run(async move { account.home_users().await }).await {
            Ok(users) => {
                let profiles: Vec<Profile> = users
                    .into_iter()
                    .map(|user| Profile {
                        uuid: user.uuid,
                        title: user.title,
                        thumb: user.thumb,
                        protected: user.protected,
                        restricted: user.restricted,
                        admin: user.admin,
                    })
                    .collect();
                store::update_account(&stored.id, |stored| {
                    stored.profiles.clone_from(&profiles);
                });
                profiles
            }
            Err(err) => {
                log::warn!("Could not list the profiles of the Plex Home: {err}");
                stored.profiles
            }
        }
    }

    /// Continues as another profile of the Plex Home. `pin` is needed for a
    /// protected one; [`Error::WrongPin`] when it is not right. The server
    /// is still to be connected afterwards, as that profile.
    pub async fn switch_profile(&self, profile: &Profile, pin: Option<String>) -> Result<()> {
        let Some(account) = self.state.borrow().account.clone() else {
            return Err(Error::Unauthorized);
        };
        let id = account.account().uuid.clone();
        let own = profile.uuid == id;
        let session = if own && !profile.protected {
            account
        } else {
            let uuid = profile.uuid.clone();
            runtime::run(async move { account.switch_user(&uuid, pin.as_deref()).await }).await?
        };
        let token = session.account().auth_token.clone();
        store::update_account(&id, |stored| {
            stored.profile = (!own).then(|| profile.uuid.clone());
        });
        {
            let mut state = self.state.borrow_mut();
            state.user = Some(profile.uuid.clone());
            state.profile = Some(session);
            state.server = None;
        }
        if !own {
            let key = profile_secret(&id, &profile.uuid);
            Self::keep_token(&id, "Girens profile token", Vec::new(), key, token)
                .await;
        }
        Ok(())
    }

    /// Makes another remembered account the one in use. It is to be
    /// restored and connected afterwards, as at start.
    pub fn switch_account(&self, id: &str) {
        self.use_account(id);
    }

    /// Signs the account `id` out: forgets it, its tokens and what was kept
    /// for its users, and the pictures of a server that nobody uses then. When it was in use, another account takes its place
    /// if there is one.
    pub async fn remove_account(&self, id: &str) {
        let Some(stored) = store::account(id) else {
            return;
        };
        if stored.kind == AccountKind::Ister {
            self.end_ister_session(&stored).await;
        }
        if stored.kind == AccountKind::Jellyfin {
            self.end_jellyfin_session(&stored).await;
        }
        let mut keys = stored.secrets.clone();
        // Also when the list of tokens was never written.
        keys.push(stored.id.clone());
        keys.dedup();
        for key in keys {
            if let Err(err) = secrets::clear(&key).await {
                log::warn!("Could not remove a token from the keyring: {err}");
            }
        }
        let before = store::known_servers();
        let gone = store::remove_account(id);
        sync::forget_users(&gone);
        // The pictures of a server nobody here uses any more.
        let still = store::known_servers();
        for server in before.iter().filter(|server| !still.contains(server)) {
            crate::covers::forget_server(server);
        }
        if self.account_id().as_deref() == Some(id) {
            let next = store::accounts().into_iter().next();
            self.use_account(next.map(|next| next.id).as_deref().unwrap_or_default());
        }
    }
}

/// The address of a Plex server as typed, as a URL: an address without
/// `http://` or `https://` is taken to be plain HTTP, which is what a
/// server on the local network speaks.
fn with_scheme(address: &str) -> String {
    let address = address.trim();
    let lower = address.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        address.to_owned()
    } else {
        format!("http://{address}")
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;

    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[test]
    fn a_server_address_without_a_scheme_is_plain_http() {
        assert_eq!(with_scheme("192.168.1.10:32400"), "http://192.168.1.10:32400");
        assert_eq!(with_scheme(" nas:32400 "), "http://nas:32400");
        assert_eq!(with_scheme("http://nas:32400"), "http://nas:32400");
        assert_eq!(with_scheme("HTTPS://plex.example.org"), "HTTPS://plex.example.org");
    }

    fn fixture(name: &str) -> String {
        let file = format!(
            "{}/../girens-plex/tests/fixtures/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(&file).unwrap_or_else(|err| panic!("{file}: {err}"))
    }

    fn json(status: u16, body: String) -> ResponseTemplate {
        ResponseTemplate::new(status).set_body_raw(body, "application/json")
    }

    /// The settings of Girens, kept in memory.
    fn settings() -> Rc<dyn Settings> {
        host::MemorySettings::new()
    }

    /// Runs `test` with a config file and a keyring of its own.
    fn run<F: Future<Output = ()>>(name: &str, test: impl FnOnce() -> F) {
        let file = std::env::temp_dir().join(format!(
            "girens-session-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&file);
        store::use_test_file(Some(file.clone()));
        secrets::TEST_KEYRING.with_borrow_mut(|keyring| keyring.clear());
        task::block_on(test());
        store::use_test_file(None);
        let _ = std::fs::remove_file(file);
    }

    fn keyring() -> Vec<String> {
        let mut keys: Vec<String> =
            secrets::TEST_KEYRING.with_borrow(|keyring| keyring.keys().cloned().collect());
        keys.sort();
        keys
    }

    fn secret(key: &str) -> Option<String> {
        secrets::TEST_KEYRING.with_borrow(|keyring| keyring.get(key).cloned())
    }

    /// A Plex Media Server that accepts `token`. It is never dropped:
    /// wiremock cannot shut a server down from within the main loop the
    /// tests run in.
    async fn media_server(machine: &str, token: &'static str) -> &'static MockServer {
        let root = fixture("server_root").replace("machineIdentifier-04409eeb", machine);
        runtime::run(async move {
            let mock = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/"))
                .and(header("x-plex-token", token))
                .respond_with(json(200, root))
                .mount(&mock)
                .await;
            Mock::given(method("GET"))
                .and(path("/"))
                .respond_with(ResponseTemplate::new(401))
                .with_priority(10)
                .mount(&mock)
                .await;
            &*Box::leak(Box::new(mock))
        })
        .await
    }

    /// A plex.tv with the account `uuid-1`, whose Home also has `uuid-2`
    /// (with PIN 1234) and the managed `uuid-3`.
    async fn plex_tv() -> &'static MockServer {
        let user = fixture("plextv_user");
        let home = fixture("plextv_home_users");
        let switched = fixture("plextv_switch");
        runtime::run(async move {
            let mock = MockServer::start().await;
            for (token, body) in [("account-token", &user), ("profile-token", &switched)] {
                Mock::given(method("GET"))
                    .and(path("/api/v2/user"))
                    .and(header("x-plex-token", token))
                    .respond_with(json(200, body.clone()))
                    .mount(&mock)
                    .await;
            }
            Mock::given(method("GET"))
                .and(path("/api/v2/user"))
                .respond_with(ResponseTemplate::new(401))
                .with_priority(10)
                .mount(&mock)
                .await;
            Mock::given(method("GET"))
                .and(path("/api/v2/home/users"))
                .respond_with(json(200, home))
                .mount(&mock)
                .await;
            Mock::given(method("POST"))
                .and(path("/api/v2/home/users/uuid-3/switch"))
                .respond_with(json(201, switched.clone()))
                .mount(&mock)
                .await;
            Mock::given(method("POST"))
                .and(path("/api/v2/home/users/uuid-2/switch"))
                .and(query_param("pin", "1234"))
                .respond_with(json(201, switched.replace("uuid-3", "uuid-2")))
                .mount(&mock)
                .await;
            Mock::given(method("POST"))
                .and(path("/api/v2/home/users/uuid-2/switch"))
                .respond_with(ResponseTemplate::new(403))
                .with_priority(10)
                .mount(&mock)
                .await;
            &*Box::leak(Box::new(mock))
        })
        .await
    }

    /// What an earlier run left behind for a signed-in plex.tv account.
    async fn signed_in(settings: &Rc<dyn Settings>) {
        store::save_account(&store::Account {
            id: "uuid-1".into(),
            ..store::Account::default()
        });
        settings.set_string("user-uuid", "uuid-1").unwrap();
        let attributes = vec![("uuid", "uuid-1".to_owned())];
        secrets::store("Girens token", attributes, "account-token".into())
            .await
            .unwrap();
    }

    #[test]
    fn servers_by_address_are_accounts_to_switch_between_and_sign_out() {
        run("servers", || async {
            let first = media_server("first", "token-1").await;
            let second = media_server("second", "token-2").await;
            let session = Session::new(&settings(), PLEX_TV);
            assert!(session.account_id().is_none());

            assert!(matches!(
                session.connect_url(first.uri(), "wrong".into()).await,
                Err(Error::Unauthorized)
            ));
            assert!(session.accounts().is_empty());

            session
                .connect_url(first.uri(), "token-1".into())
                .await
                .unwrap();
            assert_eq!(session.account_id().as_deref(), Some("server:first"));
            assert_eq!(session.user_key().as_deref(), Some("server:first"));
            assert_eq!(session.machine_identifier().as_deref(), Some("first"));

            // A second one does not replace the first.
            session
                .connect_url(second.uri(), "token-2".into())
                .await
                .unwrap();
            assert_eq!(session.account_id().as_deref(), Some("server:second"));
            assert_eq!(session.accounts().len(), 2);
            assert_eq!(
                keyring(),
                ["server:first:server:first", "server:second:server:second"]
            );

            // Back to the first, as at start: nothing connected yet.
            session.switch_account("server:first");
            assert!(session.server().is_none());
            assert_eq!(session.user_key().as_deref(), Some("server:first"));
            assert!(!session.restore_account().await.unwrap());
            assert!(session.connect_stored_server().await.unwrap());
            assert_eq!(session.machine_identifier().as_deref(), Some("first"));

            // Signing out the one in use leaves the other, which takes over.
            store::add_sync_entry(
                "server:first",
                "first",
                &store::SyncEntry {
                    rating_key: 1.into(),
                    converted: false,
                    only_unwatched: false,
                    max_items: None,
                    height: None,
                },
            );
            let picture = |server: &str| {
                let dir = crate::host::cache_dir_of(server);
                std::fs::create_dir_all(&dir).unwrap();
                let file = dir.join("thumb_1~cfb0996a5d550ef5@160x240");
                std::fs::write(&file, b"x").unwrap();
                file
            };
            let (of_first, of_second) = (picture("first"), picture("second"));
            session.remove_account("server:first").await;
            // Its pictures go with it; those of the other server stay.
            assert!(!of_first.exists());
            assert!(of_second.exists());
            assert_eq!(session.account_id().as_deref(), Some("server:second"));
            assert!(session.server().is_none());
            assert_eq!(keyring(), ["server:second:server:second"]);
            assert!(store::sync_entries("server:first", "first").is_empty());
            assert!(session.connect_stored_server().await.unwrap());
            assert_eq!(session.machine_identifier().as_deref(), Some("second"));

            // Signing out the last one leaves nobody.
            session.remove_account("server:second").await;
            assert!(session.account_id().is_none());
            assert!(!of_second.exists());
            assert!(session.user_key().is_none());
            assert!(session.server().is_none());
            assert!(session.accounts().is_empty());
            assert!(keyring().is_empty());
            assert!(!session.connect_stored_server().await.unwrap());
        });
    }

    #[test]
    fn a_profile_of_the_home_takes_over_and_is_continued_next_time() {
        run("profiles", || async {
            let plex_tv = plex_tv().await;
            let settings = settings();
            signed_in(&settings).await;

            let session = Session::new(&settings, &plex_tv.uri());
            assert_eq!(session.user_key().as_deref(), Some("uuid-1"));
            assert!(!session.has_profile());
            assert!(session.restore_account().await.unwrap());
            assert_eq!(session.account().unwrap().uuid, "uuid-1");
            assert_eq!(session.stored_account().unwrap().name, "title-1");

            let profiles = session.profiles().await;
            assert_eq!(profiles.len(), 3);
            assert_eq!(session.stored_account().unwrap().profiles, profiles);

            // A wrong PIN changes nothing.
            let wrong = session.switch_profile(&profiles[1], Some("0000".into())).await;
            assert!(matches!(wrong, Err(Error::WrongPin)));
            assert_eq!(session.user_key().as_deref(), Some("uuid-1"));
            assert_eq!(session.account().unwrap().uuid, "uuid-1");

            session.switch_profile(&profiles[2], None).await.unwrap();
            assert_eq!(session.user_key().as_deref(), Some("uuid-3"));
            assert_eq!(session.account().unwrap().uuid, "uuid-3");
            assert_eq!(session.account_id().as_deref(), Some("uuid-1"));
            assert_eq!(
                secret("profile:uuid-1:uuid-3").as_deref(),
                Some("profile-token")
            );

            // The next run continues as that profile.
            let next = Session::new(&settings, &plex_tv.uri());
            assert_eq!(next.user_key().as_deref(), Some("uuid-3"));
            assert!(next.restore_account().await.unwrap());
            assert_eq!(next.account().unwrap().uuid, "uuid-3");

            // And back to the account itself, which needs no PIN here.
            next.switch_profile(&profiles[0], None).await.unwrap();
            assert_eq!(next.user_key().as_deref(), Some("uuid-1"));
            assert_eq!(next.stored_account().unwrap().profile, None);

            // With the right PIN the protected profile opens.
            next.switch_profile(&profiles[1], Some("1234".into()))
                .await
                .unwrap();
            assert_eq!(next.user_key().as_deref(), Some("uuid-2"));

            // Signing out removes every token of the account.
            next.remove_account("uuid-1").await;
            assert!(keyring().is_empty());
            assert!(next.account().is_none());
            assert!(next.account_id().is_none());
        });
    }

    #[test]
    fn a_profile_that_cannot_be_continued_falls_back_to_the_account() {
        run("fallback", || async {
            let plex_tv = plex_tv().await;
            let settings = settings();
            signed_in(&settings).await;
            let session = Session::new(&settings, &plex_tv.uri());
            session.restore_account().await.unwrap();
            let profiles = session.profiles().await;
            session.switch_profile(&profiles[2], None).await.unwrap();

            // Its token is gone, e.g. removed from the keyring.
            secrets::clear("profile:uuid-1:uuid-3").await.unwrap();
            let next = Session::new(&settings, &plex_tv.uri());
            assert!(next.restore_account().await.unwrap());
            assert_eq!(next.user_key().as_deref(), Some("uuid-1"));
            assert_eq!(next.account().unwrap().uuid, "uuid-1");
            assert_eq!(next.stored_account().unwrap().profile, None);

            // Not when the account itself is behind a PIN: then nobody is
            // let in without signing in again.
            next.switch_profile(&profiles[2], None).await.unwrap();
            secrets::clear("profile:uuid-1:uuid-3").await.unwrap();
            store::update_account("uuid-1", |stored| stored.profiles[0].protected = true);
            let locked = Session::new(&settings, &plex_tv.uri());
            assert!(matches!(
                locked.restore_account().await,
                Err(Error::Unauthorized)
            ));
            assert!(locked.account().is_none());
        });
    }

    #[test]
    fn asking_who_is_watching_signs_in_without_a_profile() {
        run("choose", || async {
            let plex_tv = plex_tv().await;
            let settings = settings();
            signed_in(&settings).await;
            let session = Session::new(&settings, &plex_tv.uri());
            // Not asked for a single profile, or when the user does not
            // want it.
            settings.set_boolean("ask-profile-at-start", true).unwrap();
            assert!(!session.asks_profile_at_start());
            session.restore_account().await.unwrap();
            let profiles = session.profiles().await;
            assert!(session.asks_profile_at_start());
            settings.set_boolean("ask-profile-at-start", false).unwrap();
            assert!(!session.asks_profile_at_start());

            let next = Session::new(&settings, &plex_tv.uri());
            assert!(next.restore_account_to_choose().await.unwrap());
            assert!(!next.has_profile());
            assert!(next.account().is_none());
            next.switch_profile(&profiles[2], None).await.unwrap();
            assert!(next.has_profile());
            assert_eq!(next.user_key().as_deref(), Some("uuid-3"));
        });
    }

    #[test]
    fn what_a_single_user_version_stored_is_handed_over() {
        run("migration", || async {
            let server = media_server("machine", "server-token").await;
            let settings = settings();
            settings.set_string("user-uuid", "uuid-1").unwrap();
            settings.set_string("server-uuid", "machine").unwrap();
            settings.set_string("server-url", &server.uri()).unwrap();
            for (key, token) in [("uuid-1", "account-token"), ("machine", "server-token")] {
                let attributes = vec![("uuid", key.to_owned())];
                secrets::store("Girens token", attributes, token.into())
                    .await
                    .unwrap();
            }

            let session = Session::new(&settings, PLEX_TV);
            assert_eq!(session.account_id().as_deref(), Some("uuid-1"));
            // Until the keyring is done the server cannot be connected.
            assert!(!session.connect_stored_server().await.unwrap());
            session.prepare().await;
            assert_eq!(keyring(), ["server:machine:uuid-1", "uuid-1"]);
            assert!(session.connect_stored_server().await.unwrap());
            assert_eq!(session.machine_identifier().as_deref(), Some("machine"));

            // Once.
            assert!(store::migrate(None, None).is_none());
            let mut secrets = session.stored_account().unwrap().secrets;
            secrets.sort();
            assert_eq!(secrets, ["server:machine:uuid-1", "uuid-1"]);
        });
    }
    /// An Ister server and the provider it signs in at, in one. The
    /// provider gives `refresh-1` for the code of a sign-in and the next
    /// number for every refresh token.
    async fn ister() -> &'static MockServer {
        runtime::run(async move {
            let mock = MockServer::start().await;
            let uri = mock.uri();
            Mock::given(method("GET"))
                .and(path("/.well-known/ister"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_string(format!("Home\n{uri}/openid\n{uri}/api\n")),
                )
                .mount(&mock)
                .await;
            Mock::given(method("GET"))
                .and(path("/openid"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "authorization_endpoint": format!("{uri}/auth"),
                    "token_endpoint": format!("{uri}/token"),
                    "revocation_endpoint": format!("{uri}/revoke"),
                })))
                .mount(&mock)
                .await;
            Mock::given(method("POST"))
                .and(path("/token"))
                .respond_with(|request: &wiremock::Request| {
                    let form = String::from_utf8_lossy(&request.body).into_owned();
                    let number = form
                        .split('&')
                        .find_map(|pair| pair.strip_prefix("refresh_token=refresh-"))
                        .and_then(|number| number.parse::<u32>().ok());
                    let next = match number {
                        Some(number) => number + 1,
                        None if form.contains("grant_type=authorization_code") => 1,
                        None => return ResponseTemplate::new(400),
                    };
                    ResponseTemplate::new(200).set_body_json(serde_json::json!({
                        "access_token": format!("access-{next}"),
                        "refresh_token": format!("refresh-{next}"),
                        "expires_in": 300,
                    }))
                })
                .mount(&mock)
                .await;
            Mock::given(method("POST"))
                .and(path("/revoke"))
                .respond_with(ResponseTemplate::new(200))
                .mount(&mock)
                .await;
            Mock::given(method("POST"))
                .and(path("/api/graphql"))
                .respond_with(|request: &wiremock::Request| {
                    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
                    let operation = body["query"]
                        .as_str()
                        .unwrap()
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .nth(1)
                        .unwrap()
                        .to_owned();
                    let file = format!(
                        "{}/../girens-ister/tests/fixtures/{operation}.json",
                        env!("CARGO_MANIFEST_DIR")
                    );
                    ResponseTemplate::new(200)
                        .set_body_raw(std::fs::read_to_string(file).unwrap(), "application/json")
                })
                .mount(&mock)
                .await;
            &*Box::leak(Box::new(mock))
        })
        .await
    }

    /// Does what the browser does once the user has signed in at the
    /// provider: returns to the port the sign-in listens on.
    async fn sign_in_in_the_browser(page: &str) {
        let page = girens_model::http::Url::parse(page).unwrap();
        let asked = |name: &str| {
            page.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
                .unwrap()
        };
        let back = format!(
            "{}/?code=the-code&state={}",
            asked("redirect_uri").replace("localhost", "127.0.0.1"),
            asked("state")
        );
        runtime::run(async move {
            girens_model::http::get(back).await.unwrap();
        })
        .await;
    }

    #[test]
    fn an_ister_account_signs_in_continues_and_signs_out() {
        run("ister", || async {
            let server = ister().await;
            let settings = settings();
            let session = Session::new(&settings, "http://127.0.0.1:1");

            // An account elsewhere is no reason for the provider to ask again.
            store::save_account(&store::Account {
                id: "ister:another.example_api:someone".into(),
                kind: AccountKind::Ister,
                server: Some(StoredServer {
                    uuid: "another.example_api".into(),
                    url: "another.example".into(),
                }),
                ..Default::default()
            });
            session.use_account("ister:another.example_api:someone");
            let pending = session.start_ister_login(server.uri()).await.unwrap();
            assert!(!pending.url.contains("prompt="));
            store::remove_account("ister:another.example_api:someone");
            let page = pending.url.clone();
            let (signed_in, ()) = tokio::join!(
                session.finish_ister_login(pending),
                sign_in_in_the_browser(&page)
            );
            signed_in.unwrap();

            let machine = session.machine_identifier().unwrap();
            assert!(machine.starts_with("ister_127.0.0.1_"));
            let id = format!("ister:{machine}:bff9d7c2-d8bb-458c-a04f-033e6ce2cf62");
            assert_eq!(session.account_id().as_deref(), Some(id.as_str()));
            assert_eq!(session.user_key().as_deref(), Some(id.as_str()));
            let stored = session.stored_account().unwrap();
            assert_eq!(stored.kind, AccountKind::Ister);
            assert_eq!(stored.name, "Ister Admin");
            assert_eq!(stored.server.unwrap().url, server.uri());
            assert!(session.server().is_some());
            assert!(session.can_download());
            // Only the token that continues the session is kept.
            assert_eq!(keyring(), std::slice::from_ref(&id));
            assert_eq!(secret(&id).as_deref(), Some("refresh-1"));

            // The next start continues with it, and keeps what replaces it.
            let restarted = Session::new(&settings, "http://127.0.0.1:1");
            assert!(restarted.server().is_none());
            assert!(!restarted.restore_account().await.unwrap());
            assert!(restarted.connect_stored_server().await.unwrap());
            assert!(restarted.server().is_some());
            assert_eq!(secret(&id).as_deref(), Some("refresh-2"));

            // A session that ran out asks to sign in again, and a second
            // sign-in to the same server has the provider ask who it is.
            secrets::TEST_KEYRING
                .with_borrow_mut(|keyring| keyring.insert(id.clone(), "long gone".into()));
            let expired = Session::new(&settings, "http://127.0.0.1:1");
            assert!(matches!(
                expired.connect_stored_server().await,
                Err(Error::Unauthorized)
            ));
            let again = expired.start_ister_login(server.uri()).await.unwrap();
            assert!(again.url.contains("prompt=login"));

            expired.remove_account(&id).await;
            assert!(keyring().is_empty());
            assert!(expired.accounts().is_empty());
            assert_eq!(expired.account_id(), None);
            let revoked = runtime::run(async move { server.received_requests().await })
                .await
                .unwrap()
                .iter()
                .filter(|request| request.url.path() == "/revoke")
                .count();
            assert_eq!(revoked, 1);
        });
    }

    #[test]
    fn signing_in_to_an_ister_server_set_up_anew_replaces_the_old_account() {
        run("ister-anew", || async {
            let server = ister().await;
            let settings = settings();
            let session = Session::new(&settings, "http://127.0.0.1:1");
            let machine = girens_ister::machine_identifier(&format!("{}/api", server.uri()));
            let mut ids = Vec::new();
            for (user, at, email, token) in [
                ("gone", machine.as_str(), Some("Ister@example.com"), Some("long gone")),
                ("works", &machine, Some("ister@example.com"), Some("refresh-7")),
                ("no-token", &machine, Some("ister@example.com"), None),
                ("someone-else", &machine, Some("other@example.com"), Some("long gone")),
                ("no-email", &machine, None, Some("long gone")),
                ("elsewhere", "ister_else", Some("ister@example.com"), Some("long gone")),
            ] {
                let id = store::ister_account_id(at, user);
                store::save_account(&store::Account {
                    id: id.clone(),
                    kind: AccountKind::Ister,
                    email: email.map(str::to_owned),
                    server: Some(StoredServer {
                        uuid: at.to_owned(),
                        url: server.uri(),
                    }),
                    ..Default::default()
                });
                if let Some(token) = token {
                    secrets::TEST_KEYRING
                        .with_borrow_mut(|keyring| keyring.insert(id.clone(), token.into()));
                }
                ids.push(id);
            }
            let gone = ids.remove(0);

            let pending = session.start_ister_login(server.uri()).await.unwrap();
            let page = pending.url.clone();
            let (signed_in, ()) = tokio::join!(
                session.finish_ister_login(pending),
                sign_in_in_the_browser(&page)
            );
            signed_in.unwrap();

            let current = session.account_id().unwrap();
            assert_eq!(
                store::account(&current).unwrap().email.as_deref(),
                Some("ister@example.com")
            );
            assert!(store::account(&gone).is_none());
            assert_eq!(secret(&gone), None);
            for id in &ids {
                assert!(store::account(id).is_some(), "{id} is to stay");
            }
            assert_eq!(session.accounts().len(), ids.len() + 1);
            // The token that was tried is replaced by the one it gave.
            assert_eq!(secret(&ids[0]).as_deref(), Some("refresh-8"));

            // An account from before the address was kept learns it.
            store::update_account(&current, |account| account.email = None);
            let restarted = Session::new(&settings, "http://127.0.0.1:1");
            assert!(restarted.connect_stored_server().await.unwrap());
            assert_eq!(
                store::account(&current).unwrap().email.as_deref(),
                Some("ister@example.com")
            );
        });
    }
}
