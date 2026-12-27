//! The bridge in a browser.
//!
//! There the core lives in the page itself, on the one thread it has, and
//! JavaScript calls it through wasm-bindgen. The page hands in a [`Host`]:
//! where it keeps settings, tokens and the accounts, who hears what
//! happens, and what plays (see `girens_core::player::engine`).

use std::rc::Rc;
use std::sync::Arc;

use girens_core::player::engine::{self, Told, Value};
use girens_core::session::{IsterPageLogin, Session};
use serde::de::DeserializeOwned;
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::error::HostError;
use crate::host::{Config, KeyStore, SettingsStore};
use crate::{Bridge, BridgeError, Event, Listener};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** What a property of the player is set to. */
export type PlayerValue = boolean | number | string;

/**
 * What plays in the page, spoken to in the words of mpv: `pause`,
 * `playback-time` and `time-pos` (seconds), `duration`, `speed`, `volume`
 * (0–100), `mute`, `aid`, `sid`, `loop-file`, `track-list/count` and
 * `track-list/<n>/type|id|ff-index|title`; the commands `loadfile <url>`,
 * `stop` and `sub-add <url> <flags> <title>`. What it does not know it
 * lets pass. `start` is set before `loadfile`, to the seconds at which
 * what is loaded starts (as text) or to `none`.
 */
export interface PagePlayer {
    set(name: string, value: PlayerValue): void;
    get(name: string): PlayerValue | undefined;
    command(name: string, args: string[]): void;
}

/** What the player of the page tells, with `Bridge.playerTold`. */
export type PlayerTold =
    | { type: "property"; name: "time-pos" | "pause" | "eof-reached" | "track-list/count"; value: PlayerValue }
    | { type: "playbackRestart" }
    | { type: "endFile" }
    | { type: "failed"; reason: string };

/** What the page hands in when it starts the bridge. */
export interface Host {
    /** What was written for a setting; nothing when nothing was. */
    readSetting(key: string): string | undefined;
    writeSetting(key: string, value: string): void;
    /** The tokens of accounts and servers. */
    lookupKey(key: string): string | undefined;
    storeKey(key: string, label: string, token: string): void;
    clearKey(key: string): void;
    /** Text the core keeps by a name, as a program does in a file. */
    readKept(name: string): string | undefined;
    writeKept(name: string, text: string): void;
    /** Something happened without being asked for. */
    event(event: Event): void;
    player: PagePlayer;
}

/** Why a call did not do what was asked. */
export interface BridgeFailure extends Error {
    kind: "unauthorized" | "wrongPin" | "notFound" | "network" | "notConnected" | "failed" | "stopped";
}
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Host")]
    pub type Host;
    #[wasm_bindgen(method, js_name = readSetting)]
    fn read_setting(this: &Host, key: &str) -> Option<String>;
    #[wasm_bindgen(method, js_name = writeSetting)]
    fn write_setting(this: &Host, key: &str, value: &str);
    #[wasm_bindgen(method, catch, js_name = lookupKey)]
    fn lookup_key(this: &Host, key: &str) -> Result<Option<String>, JsValue>;
    #[wasm_bindgen(method, catch, js_name = storeKey)]
    fn store_key(this: &Host, key: &str, label: &str, token: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch, js_name = clearKey)]
    fn clear_key(this: &Host, key: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(method, js_name = readKept)]
    fn read_kept(this: &Host, name: &str) -> Option<String>;
    #[wasm_bindgen(method, catch, js_name = writeKept)]
    fn write_kept(this: &Host, name: &str, text: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(method)]
    fn event(this: &Host, event: JsValue);
    #[wasm_bindgen(method, getter)]
    fn player(this: &Host) -> PagePlayer;

    #[wasm_bindgen(typescript_type = "PagePlayer")]
    pub type PagePlayer;
    #[wasm_bindgen(method)]
    fn set(this: &PagePlayer, name: &str, value: JsValue);
    #[wasm_bindgen(method)]
    fn get(this: &PagePlayer, name: &str) -> JsValue;
    #[wasm_bindgen(method, catch)]
    fn command(this: &PagePlayer, name: &str, args: Vec<String>) -> Result<(), JsValue>;
}

/// A value of the page among what may go to other threads. A page has one
/// thread, so nothing ever does.
struct InPage<T>(T);

// SAFETY: wasm32 in a browser runs on the one thread of the page; nothing
// is ever sent to, or shared with, another.
unsafe impl<T> Send for InPage<T> {}
unsafe impl<T> Sync for InPage<T> {}

/// What JavaScript threw, as text.
fn thrown(value: JsValue) -> String {
    value
        .dyn_ref::<js_sys::Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| value.as_string())
        .unwrap_or_else(|| "the page failed".to_owned())
}

/// Reads an argument that JavaScript handed over.
pub(crate) fn from_js<T: DeserializeOwned>(value: JsValue, name: &str) -> Result<T, JsValue> {
    serde_wasm_bindgen::from_value(value)
        .map_err(|err| js_sys::Error::new(&format!("{name}: {err}")).into())
}

/// Hands something over to JavaScript: a record as an object, a list as an
/// array, nothing as `undefined`.
pub(crate) fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
    value
        .serialize(&serializer)
        .map_err(|err| js_sys::Error::new(&err.to_string()).into())
}

/// An error as JavaScript throws it: an `Error` that tells its kind.
pub(crate) fn error_to_js(error: BridgeError) -> JsValue {
    let kind = match &error {
        BridgeError::Unauthorized { .. } => "unauthorized",
        BridgeError::WrongPin { .. } => "wrongPin",
        BridgeError::NotFound { .. } => "notFound",
        BridgeError::Network { .. } => "network",
        BridgeError::NotConnected { .. } => "notConnected",
        BridgeError::Failed { .. } => "failed",
        BridgeError::Stopped { .. } => "stopped",
    };
    let thrown = js_sys::Error::new(error.message());
    let _ = js_sys::Reflect::set(&thrown, &"kind".into(), &kind.into());
    thrown.into()
}

struct PageSettings(InPage<Host>);

impl SettingsStore for PageSettings {
    fn read(&self, key: String) -> Option<String> {
        self.0 .0.read_setting(&key)
    }

    fn write(&self, key: String, value: String) {
        self.0 .0.write_setting(&key, &value);
    }
}

struct PageKeys(InPage<Host>);

impl KeyStore for PageKeys {
    fn lookup(&self, key: String) -> Result<Option<String>, HostError> {
        self.0 .0.lookup_key(&key).map_err(failed)
    }

    fn store(&self, key: String, label: String, token: String) -> Result<(), HostError> {
        self.0 .0.store_key(&key, &label, &token).map_err(failed)
    }

    fn clear(&self, key: String) -> Result<(), HostError> {
        self.0 .0.clear_key(&key).map_err(failed)
    }
}

fn failed(value: JsValue) -> HostError {
    HostError::Failed {
        reason: thrown(value),
    }
}

struct PageListener(InPage<Host>);

impl Listener for PageListener {
    fn event(&self, event: Event) {
        match to_js(&event) {
            Ok(event) => self.0 .0.event(event),
            Err(err) => log::warn!("Could not tell the page what happened: {}", thrown(err)),
        }
    }
}

struct PageKept(Host);

impl girens_core::host::Kept for PageKept {
    fn read(&self, name: &str) -> Option<String> {
        self.0.read_kept(name)
    }

    fn write(&self, name: &str, text: &str) -> Result<(), String> {
        self.0.write_kept(name, text).map_err(thrown)
    }
}

fn value_to_js(value: Value) -> JsValue {
    match value {
        Value::Flag(flag) => flag.into(),
        Value::Int(number) => (number as f64).into(),
        Value::Double(number) => number.into(),
        Value::Text(text) => text.into(),
    }
}

fn value_from_js(value: &JsValue) -> Option<Value> {
    if let Some(flag) = value.as_bool() {
        Some(Value::Flag(flag))
    } else if let Some(number) = value.as_f64() {
        Some(Value::Double(number))
    } else {
        value.as_string().map(Value::Text)
    }
}

struct Playing(PagePlayer);

impl engine::Page for Playing {
    fn set(&self, name: &str, value: Value) {
        self.0.set(name, value_to_js(value));
    }

    fn get(&self, name: &str) -> Option<Value> {
        value_from_js(&self.0.get(name))
    }

    fn command(&self, name: &str, args: &[&str]) -> Result<(), String> {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect();
        self.0.command(name, args).map_err(thrown)
    }
}

/// What [`WebBridge::player_told`] takes.
#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ToldByPage {
    Property { name: String, value: serde_json::Value },
    PlaybackRestart,
    EndFile,
    Failed { reason: String },
}

/// The name the page keeps a sign-in to an Ister server under while the
/// browser is at the provider.
const ISTER_LOGIN: &str = "ister-login";

/// The core, as JavaScript knows it.
#[wasm_bindgen(js_name = Bridge)]
pub struct WebBridge(pub(crate) Arc<Bridge>);

#[wasm_bindgen(js_class = Bridge)]
impl WebBridge {
    /// Starts the core in the page. Fails when it was started before.
    #[wasm_bindgen(js_name = start)]
    pub fn start(
        #[wasm_bindgen(unchecked_param_type = "Config")] config: JsValue,
        host: Host,
    ) -> Result<WebBridge, JsValue> {
        console_error_panic_hook::set_once();
        let _ = console_log::init_with_level(if cfg!(debug_assertions) {
            log::Level::Debug
        } else {
            log::Level::Info
        });
        let config: Config = from_js(config, "config")?;
        // One object of the page, under each of the names the core asks by.
        let again = || -> Host { JsValue::from(&host).unchecked_into() };
        girens_core::host::set_kept(Rc::new(PageKept(again())));
        engine::set_page(Rc::new(Playing(host.player())));
        let bridge = Bridge::start_in_page(
            config,
            Arc::new(PageSettings(InPage(again()))),
            Arc::new(PageKeys(InPage(again()))),
            Arc::new(PageListener(InPage(again()))),
        )
        .map_err(error_to_js)?;
        Ok(WebBridge(bridge))
    }

    /// What plays in the page tells that something happened.
    #[wasm_bindgen(js_name = playerTold)]
    pub fn player_told(
        &self,
        #[wasm_bindgen(unchecked_param_type = "PlayerTold")] told: JsValue,
    ) -> Result<(), JsValue> {
        let told = match from_js::<ToldByPage>(told, "told")? {
            ToldByPage::Property { name, value } => {
                let value = match value {
                    serde_json::Value::Bool(flag) => Value::Flag(flag),
                    serde_json::Value::Number(number) => Value::Double(number.as_f64().unwrap_or(0.0)),
                    serde_json::Value::String(text) => Value::Text(text),
                    _ => return Ok(()),
                };
                Told::Property { name, value }
            }
            ToldByPage::PlaybackRestart => Told::PlaybackRestart,
            ToldByPage::EndFile => Told::EndFile,
            ToldByPage::Failed { reason } => Told::Failed(reason),
        };
        engine::tell(told);
        Ok(())
    }
}

#[girens_bridge_macros::web]
impl Bridge {
    /// Asks for a code to sign in to the Ister server at `address` with,
    /// on another device: for a page that shows as a television does,
    /// which has no browser to send the user to. Show the code and the
    /// page to type it at (`url` has the code in it, for a QR code), and
    /// ask [`Self::finish_ister_code`] until it says so.
    pub async fn start_ister_code(&self, address: String) -> Result<crate::BrowserLogin, BridgeError> {
        self.on_core(|| async {
            let pending = Session::current().start_ister_code(address).await?;
            let login = crate::BrowserLogin {
                url: pending.url.clone(),
                link_code: Some(pending.code.clone()),
                link_page: Some(pending.page.clone()),
            };
            crate::STATE.with_borrow_mut(|state| state.ister_code = Some(pending));
            Ok(login)
        })
        .await
    }

    /// Waits as long as the provider asks between two questions, then
    /// tells whether the code of [`Self::start_ister_code`] was used by
    /// now; if so, the account is signed in and connected. Ask again
    /// while it is not. An error means the code is no longer good, or the
    /// sign-in was given up: start again.
    pub async fn finish_ister_code(&self) -> Result<bool, BridgeError> {
        self.on_core(|| async {
            let gone = || BridgeError::Stopped {
                message: "the sign-in was given up".into(),
            };
            let wait = crate::STATE
                .with_borrow(|state| state.ister_code.as_ref().map(|code| code.interval()))
                .ok_or_else(|| BridgeError::NotConnected {
                    message: "no sign-in with a code was started".into(),
                })?;
            girens_model::time::sleep(wait).await;
            // Unless it was given up meanwhile.
            let pending = crate::STATE
                .with_borrow_mut(|state| state.ister_code.take())
                .ok_or_else(gone)?;
            match Session::current().check_ister_code(pending).await? {
                None => {
                    crate::reset_for_user_change();
                    crate::session::after_connect();
                    Ok(true)
                }
                Some(pending) => {
                    crate::STATE.with_borrow_mut(|state| state.ister_code = Some(pending));
                    Ok(false)
                }
            }
        })
        .await
    }

    /// Finds the Ister server at `address` and gives the page to sign in
    /// at: go there. The provider sends the browser back to `redirect`,
    /// the address of this page; when it is loaded again, hand the address
    /// it was loaded at to [`Self::finish_ister_page_login`].
    pub async fn start_ister_page_login(
        &self,
        address: String,
        redirect: String,
    ) -> Result<String, BridgeError> {
        self.on_core(|| async {
            let pending = Session::current()
                .start_ister_page_login(address, redirect)
                .await?;
            girens_core::host::kept()
                .write(ISTER_LOGIN, &pending.written())
                .map_err(BridgeError::failed)?;
            Ok(pending.url().to_owned())
        })
        .await
    }

    /// Whether the page was loaded at `address` by the provider of an
    /// Ister server, after a sign-in that was started here.
    pub fn is_ister_page_login(&self, address: String) -> bool {
        girens_ister::auth::PageLogin::is_answer(&address)
            && girens_core::host::kept()
                .read(ISTER_LOGIN)
                .is_some_and(|text| !text.is_empty())
    }

    /// Finishes the sign-in the browser came back from at `returned`:
    /// connects and remembers the account. An address that is given is
    /// one to go to instead, to ask the provider once more.
    pub async fn finish_ister_page_login(
        &self,
        returned: String,
    ) -> Result<Option<String>, BridgeError> {
        self.on_core(|| async {
            let kept = girens_core::host::kept();
            let Some(mut pending) = kept
                .read(ISTER_LOGIN)
                .and_then(|text| IsterPageLogin::read(&text))
            else {
                return Err(BridgeError::NotConnected {
                    message: "no sign-in to an Ister server was started".into(),
                });
            };
            crate::reset_for_user_change();
            let finished = Session::current()
                .finish_ister_page_login(&mut pending, returned)
                .await;
            // Asked once more, or over: either way not this one again.
            let left = match &finished {
                Ok(Some(_)) => pending.written(),
                _ => String::new(),
            };
            let _ = kept.write(ISTER_LOGIN, &left);
            let go = finished?;
            if go.is_none() {
                crate::session::after_connect();
            }
            Ok(go)
        })
        .await
    }
}
