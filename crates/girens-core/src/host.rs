//! What the application tells the core about the platform it runs on: where
//! files go, who the device is, and how settings are kept.
//!
//! The other things an application hands in are beside what uses them: the
//! main loop in [`crate::task`], the keyring in [`crate::secrets`], the
//! translations in [`crate::i18n`] and how messages are shown in
//! [`crate::notify`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

/// What is fixed for a run of the application.
#[derive(Debug, Clone)]
pub struct Platform {
    /// Where the accounts and what belongs to them are kept.
    pub config_dir: PathBuf,
    /// Where pictures and copies for offline use are kept, per server.
    pub cache_dir: PathBuf,
    /// The version of the application, as servers are told.
    pub version: String,
    /// The name servers show for this device.
    pub device_name: String,
    /// The languages of the user, most wanted first, as the system names
    /// them (`nl_NL.UTF-8`, `nl`, …).
    pub languages: Vec<String>,
    /// Free bytes on the file system that holds an existing folder.
    pub free_space: fn(&Path) -> Option<u64>,
}

static PLATFORM: OnceLock<Platform> = OnceLock::new();

/// Tells the core about the platform. Called once, before anything else of
/// the core is used; a later call changes nothing.
pub fn set_platform(platform: Platform) {
    let _ = PLATFORM.set(platform);
}

pub fn platform() -> &'static Platform {
    #[cfg(test)]
    if true {
        return PLATFORM.get_or_init(|| Platform {
            config_dir: std::env::temp_dir().join("girens-core-test-config"),
            cache_dir: std::env::temp_dir().join("girens-core-test-cache"),
            version: env!("CARGO_PKG_VERSION").into(),
            device_name: "test".into(),
            languages: Vec::new(),
            free_space: |_| None,
        });
    }
    PLATFORM
        .get()
        .expect("host::set_platform was not called before the core was used")
}

/// See [`Platform::config_dir`].
pub fn config_dir() -> PathBuf {
    platform().config_dir.clone()
}

/// See [`Platform::cache_dir`].
pub fn cache_dir() -> PathBuf {
    platform().cache_dir.clone()
}

/// Directory with everything cached for the server with this identifier.
pub fn cache_dir_of(machine_identifier: &str) -> PathBuf {
    cache_dir().join(machine_identifier)
}

/// Where a page in a browser keeps what a program keeps in files: text,
/// by a name.
#[cfg(target_arch = "wasm32")]
pub trait Kept {
    fn read(&self, name: &str) -> Option<String>;
    fn write(&self, name: &str, text: &str) -> Result<(), String>;
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static KEPT: RefCell<Option<Rc<dyn Kept>>> = const { RefCell::new(None) };
}

/// Hands in where the page keeps text.
#[cfg(target_arch = "wasm32")]
pub fn set_kept(kept: Rc<dyn Kept>) {
    KEPT.set(Some(kept));
}

/// What the page keeps.
#[cfg(target_arch = "wasm32")]
pub fn kept() -> Rc<dyn Kept> {
    KEPT.with_borrow(|kept| {
        kept.clone()
            .expect("host::set_kept was not called before the core was used")
    })
}

/// The preferences of the user, by the names of the keys in
/// `data/nl.g4d.Girens.gschema.xml`. Used from the main thread.
pub trait Settings {
    fn string(&self, key: &str) -> String;
    fn set_string(&self, key: &str, value: &str) -> Result<(), String>;
    fn boolean(&self, key: &str) -> bool;
    fn set_boolean(&self, key: &str, value: bool) -> Result<(), String>;
    fn int(&self, key: &str) -> i32;
    fn set_int(&self, key: &str, value: i32) -> Result<(), String>;
    /// Calls `callback` with the name of every key that changes, whoever
    /// changes it.
    fn connect_changed(&self, callback: Box<dyn Fn(&str)>);
}

thread_local! {
    static SETTINGS: RefCell<Option<Rc<dyn Settings>>> = const { RefCell::new(None) };
}

/// Hands in the settings of the application, on the main thread.
pub fn set_settings(settings: Rc<dyn Settings>) {
    SETTINGS.set(Some(settings));
}

/// The settings of the application.
pub fn settings() -> Rc<dyn Settings> {
    SETTINGS.with_borrow(|settings| {
        settings
            .clone()
            .expect("host::set_settings was not called before the core was used")
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    String(String),
    Boolean(bool),
    Int(i32),
}

/// Settings that last as long as the program runs: for tests, and for an
/// application that has nowhere to keep them yet. A key that was never set
/// reads as empty, `false` or 0.
#[derive(Default)]
pub struct MemorySettings {
    values: RefCell<HashMap<String, Value>>,
    listeners: RefCell<Vec<Rc<dyn Fn(&str)>>>,
}

impl MemorySettings {
    pub fn new() -> Rc<Self> {
        Rc::default()
    }

    fn set(&self, key: &str, value: Value) -> Result<(), String> {
        let previous = self.values.borrow_mut().insert(key.to_owned(), value.clone());
        if previous.as_ref() != Some(&value) {
            // Not borrowed while they run: a listener may connect another.
            let listeners = self.listeners.borrow().clone();
            for listener in listeners {
                listener(key);
            }
        }
        Ok(())
    }
}

impl Settings for MemorySettings {
    fn string(&self, key: &str) -> String {
        match self.values.borrow().get(key) {
            Some(Value::String(value)) => value.clone(),
            _ => String::new(),
        }
    }

    fn set_string(&self, key: &str, value: &str) -> Result<(), String> {
        self.set(key, Value::String(value.to_owned()))
    }

    fn boolean(&self, key: &str) -> bool {
        matches!(self.values.borrow().get(key), Some(Value::Boolean(true)))
    }

    fn set_boolean(&self, key: &str, value: bool) -> Result<(), String> {
        self.set(key, Value::Boolean(value))
    }

    fn int(&self, key: &str) -> i32 {
        match self.values.borrow().get(key) {
            Some(Value::Int(value)) => *value,
            _ => 0,
        }
    }

    fn set_int(&self, key: &str, value: i32) -> Result<(), String> {
        self.set(key, Value::Int(value))
    }

    fn connect_changed(&self, callback: Box<dyn Fn(&str)>) {
        self.listeners.borrow_mut().push(callback.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_in_memory_tell_what_changes() {
        let settings = MemorySettings::new();
        assert_eq!(settings.string("name"), "");
        assert!(!settings.boolean("flag"));
        assert_eq!(settings.int("level"), 0);

        let changed = Rc::new(RefCell::new(Vec::new()));
        settings.connect_changed(Box::new({
            let changed = changed.clone();
            move |key| changed.borrow_mut().push(key.to_owned())
        }));
        settings.set_string("name", "girens").unwrap();
        settings.set_string("name", "girens").unwrap();
        settings.set_boolean("flag", true).unwrap();
        settings.set_int("level", 70).unwrap();
        assert_eq!(settings.string("name"), "girens");
        assert!(settings.boolean("flag"));
        assert_eq!(settings.int("level"), 70);
        assert_eq!(*changed.borrow(), ["name", "flag", "level"]);
    }
}
