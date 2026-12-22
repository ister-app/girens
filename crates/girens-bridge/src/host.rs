//! What the application hands in: where it keeps settings and tokens, and
//! who hears what happens.
//!
//! The application implements these in its own language. They are called
//! from threads of the bridge, never from the thread of the interface, and
//! may take their time.

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use girens_core::host::Settings;
use girens_core::secrets::Keyring;

use crate::error::HostError;

/// What is fixed for a run of the application.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Config {
    /// The folder for the accounts and what belongs to them.
    pub config_dir: String,
    /// The folder for pictures and copies for offline use.
    pub cache_dir: String,
    /// The version of the application, as servers are told.
    pub version: String,
    /// The name servers show for this device.
    pub device_name: String,
    /// The languages of the user, most wanted first (`nl-NL`, `en`, …).
    pub languages: Vec<String>,
}

/// Where the preferences of the user are kept, as text by the names of the
/// keys in `data/nl.g4d.Girens.gschema.xml`. Nothing else may write them:
/// the interface changes a preference with `Bridge::set_setting`.
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export(with_foreign))]
pub trait SettingsStore: Send + Sync {
    /// What was written for `key`; `None` when nothing was.
    fn read(&self, key: String) -> Option<String>;
    fn write(&self, key: String, value: String);
}

/// The keyring of the platform (Keychain, Credential Manager), where the
/// tokens of accounts and servers are kept.
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export(with_foreign))]
pub trait KeyStore: Send + Sync {
    fn lookup(&self, key: String) -> Result<Option<String>, HostError>;
    /// Keeps `token` under `key`; `label` is what the user sees when
    /// looking into the keyring.
    fn store(&self, key: String, label: String, token: String) -> Result<(), HostError>;
    fn clear(&self, key: String) -> Result<(), HostError>;
}

/// What the device can tell.
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export(with_foreign))]
pub trait Device: Send + Sync {
    /// Free bytes on the disk that holds the existing folder `path`; `None`
    /// when that cannot be told.
    fn free_space(&self, path: String) -> Option<u64>;
}

/// The settings with their defaults, as the GNOME application declares
/// them: other interfaces start from the same.
const SCHEMA: &str = include_str!("../../../data/nl.g4d.Girens.gschema.xml");

/// The default of every key in [`SCHEMA`], as text.
pub(crate) fn defaults() -> HashMap<String, String> {
    let mut defaults = HashMap::new();
    let mut rest = SCHEMA;
    while let Some(at) = rest.find("<key ") {
        rest = &rest[at..];
        let (Some(tag_end), Some(key_end)) = (rest.find('>'), rest.find("</key>")) else {
            break;
        };
        let (tag, body) = (&rest[..tag_end], &rest[tag_end..key_end]);
        let name = tag
            .split_once("name=\"")
            .and_then(|(_, name)| name.split_once('"'))
            .map(|(name, _)| name);
        let default = body
            .split_once("<default>")
            .and_then(|(_, default)| default.split_once("</default>"))
            .map(|(default, _)| default.trim().trim_matches('"'));
        if let (Some(name), Some(default)) = (name, default) {
            defaults.insert(name.to_owned(), default.to_owned());
        }
        rest = &rest[key_end + "</key>".len()..];
    }
    defaults
}

/// What hears that a setting changed.
type Changed = Rc<dyn Fn(&str)>;

/// The settings of the application as the core reads them. Lives on the
/// thread of the core.
pub(crate) struct StoredSettings {
    store: Arc<dyn SettingsStore>,
    defaults: HashMap<String, String>,
    listeners: RefCell<Vec<Changed>>,
}

impl StoredSettings {
    pub(crate) fn new(store: Arc<dyn SettingsStore>) -> Rc<Self> {
        Rc::new(Self {
            store,
            defaults: defaults(),
            listeners: RefCell::default(),
        })
    }

    /// The value of `key` as text: what was written, or else its default.
    pub(crate) fn text(&self, key: &str) -> String {
        self.store
            .read(key.to_owned())
            .or_else(|| self.defaults.get(key).cloned())
            .unwrap_or_default()
    }

    pub(crate) fn set_text(&self, key: &str, value: &str) {
        if self.text(key) == value {
            return;
        }
        self.store.write(key.to_owned(), value.to_owned());
        // Not borrowed while they run: a listener may connect another.
        let listeners = self.listeners.borrow().clone();
        for listener in listeners {
            listener(key);
        }
    }
}

impl Settings for StoredSettings {
    fn string(&self, key: &str) -> String {
        self.text(key)
    }

    fn set_string(&self, key: &str, value: &str) -> Result<(), String> {
        self.set_text(key, value);
        Ok(())
    }

    fn boolean(&self, key: &str) -> bool {
        self.text(key) == "true"
    }

    fn set_boolean(&self, key: &str, value: bool) -> Result<(), String> {
        self.set_text(key, if value { "true" } else { "false" });
        Ok(())
    }

    fn int(&self, key: &str) -> i32 {
        self.text(key).parse().unwrap_or(0)
    }

    fn set_int(&self, key: &str, value: i32) -> Result<(), String> {
        self.set_text(key, &value.to_string());
        Ok(())
    }

    fn connect_changed(&self, callback: Box<dyn Fn(&str)>) {
        self.listeners.borrow_mut().push(callback.into());
    }
}

type Answer<T> = Pin<Box<dyn Future<Output = Result<T, String>>>>;

/// The keyring of the application as the core uses it: asked from a thread
/// that may wait, so that a slow keyring does not hold up the core.
pub(crate) struct StoredKeys(pub(crate) Arc<dyn KeyStore>);

impl StoredKeys {
    fn ask<T: Send + 'static>(
        &self,
        ask: impl FnOnce(&dyn KeyStore) -> Result<T, HostError> + Send + 'static,
    ) -> Answer<T> {
        let store = self.0.clone();
        Box::pin(async move {
            girens_core::runtime::blocking(move || ask(&*store))
                .await
                .map_err(|err| err.to_string())
        })
    }
}

impl Keyring for StoredKeys {
    fn lookup(&self, uuid: &str) -> Answer<Option<String>> {
        let key = uuid.to_owned();
        self.ask(move |store| store.lookup(key))
    }

    fn store(
        &self,
        label: &'static str,
        attributes: Vec<(&'static str, String)>,
        token: String,
    ) -> Answer<()> {
        // The other attributes only help someone who reads a GNOME keyring.
        let key = attributes
            .into_iter()
            .find(|(name, _)| *name == "uuid")
            .map(|(_, key)| key);
        self.ask(move |store| match key {
            Some(key) => store.store(key, label.to_owned(), token),
            None => Err(HostError::Failed {
                reason: "a token is stored by its uuid".into(),
            }),
        })
    }

    fn clear(&self, uuid: &str) -> Answer<()> {
        let key = uuid.to_owned();
        self.ask(move |store| store.clear(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_its_default() {
        let defaults = defaults();
        assert_eq!(defaults.len(), SCHEMA.matches("<key ").count());
        assert_eq!(defaults["volume-level"], "75");
        assert_eq!(defaults["transcode-media-to-resolution"], "1920x1080");
        assert_eq!(defaults["play-media-direct"], "false");
        assert_eq!(defaults["color-scheme"], "auto");
        assert_eq!(defaults["user-uuid"], "");
    }
}
