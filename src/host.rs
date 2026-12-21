//! What GNOME gives the core: GSettings, the Secret Service, the GLib main
//! loop, gettext and the folders of the desktop.

use std::rc::Rc;

use girens_core::host::{Platform, Settings};
use girens_core::i18n::Translator;
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::config;

struct GSettings(gio::Settings);

fn saved(result: Result<(), glib::BoolError>) -> Result<(), String> {
    result.map_err(|err| err.to_string())
}

impl Settings for GSettings {
    fn string(&self, key: &str) -> String {
        self.0.string(key).into()
    }

    fn set_string(&self, key: &str, value: &str) -> Result<(), String> {
        saved(self.0.set_string(key, value))
    }

    fn boolean(&self, key: &str) -> bool {
        self.0.boolean(key)
    }

    fn set_boolean(&self, key: &str, value: bool) -> Result<(), String> {
        saved(self.0.set_boolean(key, value))
    }

    fn int(&self, key: &str) -> i32 {
        self.0.int(key)
    }

    fn set_int(&self, key: &str, value: i32) -> Result<(), String> {
        saved(self.0.set_int(key, value))
    }

    fn connect_changed(&self, callback: Box<dyn Fn(&str)>) {
        self.0.connect_changed(None, move |_, key| callback(key));
    }
}

struct Gettext;

impl Translator for Gettext {
    fn gettext(&self, msgid: &str) -> String {
        gettextrs::gettext(msgid)
    }

    fn ngettext(&self, singular: &str, plural: &str, count: u32) -> String {
        gettextrs::ngettext(singular, plural, count)
    }

    fn language_name(&self, english: &str) -> String {
        // The names are translated by iso-codes, which every desktop ships.
        gettextrs::dgettext("iso_639-3", english)
    }
}

/// Free bytes on the file system that holds `existing`.
fn free_space(existing: &std::path::Path) -> Option<u64> {
    let info = gio::File::for_path(existing)
        .query_filesystem_info(gio::FILE_ATTRIBUTE_FILESYSTEM_FREE, gio::Cancellable::NONE)
        .ok()?;
    Some(info.attribute_uint64(gio::FILE_ATTRIBUTE_FILESYSTEM_FREE))
}

/// Connects the core to the desktop. Called on the main thread, before
/// anything of the core is used.
pub fn init() {
    girens_core::host::set_platform(Platform {
        config_dir: glib::user_config_dir(),
        cache_dir: glib::user_cache_dir(),
        version: config::VERSION.into(),
        device_name: glib::host_name().into(),
        languages: glib::language_names()
            .iter()
            .map(|name| name.to_string())
            .collect(),
        free_space,
    });
    girens_core::i18n::set_translator(Gettext);
    girens_core::task::set_spawner(|future| {
        glib::spawn_future_local(future);
    });
    girens_core::host::set_settings(Rc::new(GSettings(gio::Settings::new(config::APP_ID))));
    girens_core::secrets::set_keyring(Rc::new(crate::secrets::SecretService));
}
