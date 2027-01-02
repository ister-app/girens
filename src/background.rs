//! Girens in the background. While it runs a server on this computer, or
//! lends the computer to one, closing the window would take that away from
//! whoever is watching on another device. So the window only hides, and an
//! icon in the system tray tells that Girens is still there, opens it again
//! and quits it for real.
//!
//! Not every desktop has a tray. GNOME shows an app without a window among
//! its background apps instead, with what it says it is doing.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::{gio, glib};
use ksni::blocking::TrayMethods;

use crate::config;
use crate::i18n::gettext;

/// The setting that says whether closing the window leaves Girens running.
pub const SETTING: &str = "server-in-background";

thread_local! {
    static QUITTING: Cell<bool> = const { Cell::new(false) };
    static TRAY: RefCell<Option<ksni::blocking::Handle<Tray>>> = const { RefCell::new(None) };
    static STATUS: RefCell<String> = const { RefCell::new(String::new()) };
}

/// What this computer does for others now, in words, when it does anything.
fn working() -> Option<String> {
    if girens_core::local_server::is_running() {
        Some(gettext("The server on this computer is running"))
    } else if girens_core::helper::is_running() {
        Some(gettext("This computer helps the server transcode"))
    } else {
        None
    }
}

/// From now on closing the window ends Girens, whatever runs.
pub fn quit_for_real() {
    QUITTING.set(true);
}

/// Whether closing the window now leaves Girens running.
pub fn stays() -> bool {
    !QUITTING.get() && working().is_some() && gio::Settings::new(config::APP_ID).boolean(SETTING)
}

/// Called when the window was hidden instead of closed: says so once, in a
/// notification, for a desktop whose tray is out of sight.
pub fn hidden(app: &gio::Application) {
    let notification = gio::Notification::new(&gettext("Girens keeps running"));
    notification.set_body(Some(&gettext(
        "The server on this computer stays available. Quit Girens from its menu or the system tray to stop it.",
    )));
    app.send_notification(Some("background"), &notification);
}

/// Keeps the tray icon as it should be for as long as the application runs.
pub fn watch(app: &gtk::Application) {
    let app = app.downgrade();
    glib::timeout_add_seconds_local(2, move || {
        let Some(app) = app.upgrade() else {
            return glib::ControlFlow::Break;
        };
        refresh(&app);
        glib::ControlFlow::Continue
    });
}

fn refresh(app: &gtk::Application) {
    let working = working();
    let status = working.clone().unwrap_or_default();
    let changed = STATUS.with_borrow(|shown| *shown != status);
    if changed {
        STATUS.set(status.clone());
        tell_portal(&status);
    }
    match working {
        Some(status) => {
            let there = TRAY.with_borrow(|tray| tray.as_ref().is_some_and(|tray| !tray.is_stopped()));
            if !there {
                TRAY.set(show_tray(status));
            } else if changed {
                TRAY.with_borrow(|tray| {
                    if let Some(tray) = tray {
                        tray.update(|tray| tray.status = status);
                    }
                });
            }
        }
        None => {
            if let Some(tray) = TRAY.take() {
                tray.shutdown();
            }
            // Nothing runs any more that Girens stayed for: a window that
            // was hidden comes back, or there would be no way to reach it.
            if let Some(window) = app.windows().first().filter(|window| !window.is_visible()) {
                app.withdraw_notification("background");
                window.present();
            }
        }
    }
}

fn show_tray(status: String) -> Option<ksni::blocking::Handle<Tray>> {
    let tray = Tray {
        status,
        open: gettext("Open Girens"),
        quit: gettext("Quit Girens and Stop the Server"),
    };
    // Inside a sandbox an app may not take a name of its own on the bus.
    let sandboxed = std::path::Path::new("/.flatpak-info").exists();
    match tray.disable_dbus_name(sandboxed).spawn() {
        Ok(handle) => Some(handle),
        Err(err) => {
            glib::g_debug!("girens", "no system tray to show an icon in: {err}");
            None
        }
    }
}

/// Tells the desktop what Girens does without a window; only a sandboxed
/// app is listed among the background apps, and only it is asked.
fn tell_portal(status: &str) {
    if !std::path::Path::new("/.flatpak-info").exists() {
        return;
    }
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let options = glib::VariantDict::new(None);
    options.insert("message", status);
    bus.call(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Background",
        "SetStatus",
        Some(&(options.end(),).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
        |_| {},
    );
}

/// What the tray asks of the application, on the thread of the interface.
fn on_main(act: impl FnOnce(&gtk::Application) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        if let Some(app) = gio::Application::default().and_downcast::<gtk::Application>() {
            act(&app);
        }
    });
}

fn open() {
    on_main(|app| {
        app.withdraw_notification("background");
        if let Some(window) = app.windows().first() {
            window.present();
        }
    });
}

struct Tray {
    status: String,
    open: String,
    quit: String,
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        config::APP_ID.into()
    }

    fn icon_name(&self) -> String {
        config::APP_ID.into()
    }

    fn title(&self) -> String {
        "Girens".into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "Girens".into(), description: self.status.clone(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        open();
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem { label: self.status.clone(), enabled: false, ..Default::default() }.into(),
            ksni::MenuItem::Separator,
            StandardItem { label: self.open.clone(), activate: Box::new(|_, _| open()), ..Default::default() }.into(),
            StandardItem {
                label: self.quit.clone(),
                activate: Box::new(|_, _| on_main(|app| app.activate_action("quit", None))),
                ..Default::default()
            }
            .into(),
        ]
    }
}
