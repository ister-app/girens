//! Plex tokens in the Secret Service, stored the way the Python version did
//! so that existing logins survive the upgrade: schema `nl.g4d.Girens`,
//! looked up by the `uuid` attribute.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use girens_core::secrets::Keyring;
use gtk::{gio, glib};
use libsecret::{Schema, SchemaAttributeType, SchemaFlags};

const SCHEMA_NAME: &str = "nl.g4d.Girens";

fn schema(attributes: &[&str]) -> Schema {
    Schema::new(
        SCHEMA_NAME,
        SchemaFlags::NONE,
        attributes
            .iter()
            .map(|name| (*name, SchemaAttributeType::String))
            .collect(),
    )
}

type Answer<T> = Pin<Box<dyn Future<Output = Result<T, String>>>>;

fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, glib::Error> + Send + 'static,
) -> Answer<T> {
    // libsecret registers its types on first use and that is not safe from
    // two threads at once, so keyring calls take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let task = move || {
        let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        task()
    };
    Box::pin(async move {
        match gio::spawn_blocking(task).await {
            Ok(result) => result.map_err(|err| err.to_string()),
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// The Secret Service of the desktop.
pub struct SecretService;

impl Keyring for SecretService {
    fn lookup(&self, uuid: &str) -> Answer<Option<String>> {
        let uuid = uuid.to_owned();
        blocking(move || {
            let attributes = HashMap::from([("uuid", uuid.as_str())]);
            libsecret::password_lookup_sync(
                Some(&schema(&["uuid"])),
                attributes,
                gio::Cancellable::NONE,
            )
            .map(|token| token.map(Into::into))
        })
    }

    fn store(
        &self,
        label: &'static str,
        attributes: Vec<(&'static str, String)>,
        token: String,
    ) -> Answer<()> {
        blocking(move || {
            let names: Vec<&str> = attributes.iter().map(|(name, _)| *name).collect();
            let values: HashMap<&str, &str> = attributes
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            libsecret::password_store_sync(
                Some(&schema(&names)),
                values,
                Some(libsecret::COLLECTION_DEFAULT),
                label,
                &token,
                gio::Cancellable::NONE,
            )
        })
    }

    fn clear(&self, uuid: &str) -> Answer<()> {
        let uuid = uuid.to_owned();
        blocking(move || {
            let attributes = HashMap::from([("uuid", uuid.as_str())]);
            libsecret::password_clear_sync(
                Some(&schema(&["uuid"])),
                attributes,
                gio::Cancellable::NONE,
            )
        })
    }
}
