//! The views a user keeps of a library on an Ister server: rules that
//! pick what fits them, under a name. The library offers them in a
//! menu; each opens as a page of its own.

use adw::prelude::*;
use girens_ister::views::View;
use girens_model::model::{ItemKind, LibrarySection};
use gtk::glib;

use crate::i18n::{gettext, gettext_f};
use crate::runtime;

/// Whether the library can have views: one of films, shows or music on a
/// server that keeps them.
pub fn offered(section: &LibrarySection) -> bool {
    super::ister::server().is_some() && !girens_ister::views::kinds_of(section.key).is_empty()
}

/// What a view tells the window to open it with.
fn target(view: &View) -> Option<glib::Variant> {
    serde_json::to_string(&(&view.id, &view.name))
        .ok()
        .map(|told| told.to_variant())
}

/// A view as nothing is asked of yet, of the library `section`.
pub fn new_of(section: &LibrarySection) -> View {
    View {
        id: String::new(),
        name: String::new(),
        holds: girens_ister::views::kinds_of(section.key)
            .first()
            .copied()
            .unwrap_or(ItemKind::Movie),
        section: Some(section.key),
        any: false,
        rules: Vec::new(),
        limit: None,
        sort: None,
        plain: true,
    }
}

/// Whether the rules of a view can be changed here: one with rules
/// within rules, or over every library, was made elsewhere.
pub fn changeable(view: &View) -> bool {
    view.plain && view.section.is_some()
}

/// The button of a library that lists its views and makes new ones.
/// The views are asked for each time it is opened: another device may
/// have made one.
pub fn menu_button(section: &LibrarySection) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .icon_name("view-list-symbolic")
        .tooltip_text(gettext("Views"))
        .build();
    let button = &button;
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::builder().child(&list).css_classes(["menu"]).build();
    button.set_popover(Some(&popover));
    let section = section.clone();
    let new_label = gettext("New View…");
    let none_label = gettext("No views yet");
    let failed = gettext("Could not load the views");
    popover.connect_show(move |popover| {
        let Some(server) = super::ister::server() else {
            return;
        };
        let list = list.clone();
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        list.append(&adw::Spinner::builder().margin_top(6).margin_bottom(6).build());
        let (key, popover) = (section.key, popover.downgrade());
        let (new_label, none_label, failed) = (new_label.clone(), none_label.clone(), failed.clone());
        glib::spawn_future_local(async move {
            let found = runtime::run(async move { server.views(Some(key)).await }).await;
            let Some(popover) = popover.upgrade() else {
                return;
            };
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let entry = |label: &str| {
                let button = gtk::Button::builder().css_classes(["flat"]).build();
                button.set_child(Some(
                    &gtk::Label::builder()
                        .label(label)
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .max_width_chars(32)
                        .build(),
                ));
                button
            };
            match found {
                Ok(views) => {
                    if views.is_empty() {
                        list.append(
                            &gtk::Label::builder()
                                .label(&none_label)
                                .css_classes(["dim-label"])
                                .margin_top(6)
                                .margin_bottom(6)
                                .margin_start(12)
                                .margin_end(12)
                                .build(),
                        );
                    }
                    for view in views {
                        let button = entry(&view.name);
                        button.set_action_name(Some("win.show-view"));
                        button.set_action_target_value(target(&view).as_ref());
                        let popover = popover.downgrade();
                        button.connect_clicked(move |_| {
                            if let Some(popover) = popover.upgrade() {
                                popover.popdown();
                            }
                        });
                        list.append(&button);
                    }
                }
                Err(err) => crate::notify::failure(&failed, &err),
            }
            list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let new = entry(&new_label);
            new.set_action_name(Some("win.new-view-by-id"));
            new.set_action_target_value(Some(&key.as_str().to_variant()));
            let weak = popover.downgrade();
            new.connect_clicked(move |_| {
                if let Some(popover) = weak.upgrade() {
                    popover.popdown();
                }
            });
            list.append(&new);
        });
    });
    // `GIRENS_DEBUG_VIEWS=<file>` opens the menu and pictures it: a
    // popover is not part of a picture of the window.
    #[cfg(debug_assertions)]
    if let Ok(path) = std::env::var("GIRENS_DEBUG_VIEWS") {
        let button = button.clone();
        glib::spawn_future_local(async move {
            glib::timeout_future_seconds(3).await;
            button.popup();
            glib::timeout_future_seconds(2).await;
            let Some(popover) = button.popover() else {
                return;
            };
            let snapshot = gtk::Snapshot::new();
            gtk::WidgetPaintable::new(Some(&popover)).snapshot(
                &snapshot,
                popover.width().into(),
                popover.height().into(),
            );
            let texture = snapshot
                .to_node()
                .and_then(|node| Some(popover.native()?.renderer()?.render_texture(&node, None)));
            if let Some(texture) = texture {
                let _ = texture.save_to_png(&path);
            }
        });
    }
    button.clone()
}

/// Asks whether the view may go, throws it away and tells `gone`.
pub fn ask_delete(from: &impl IsA<gtk::Widget>, id: String, name: &str, gone: impl Fn() + 'static) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext_f("Delete the View “{}”?", &[name]))
        .body(gettext("What it shows stays in the library. Other devices lose the view too."))
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("delete", &gettext("_Delete"))]);
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    let failed = gettext("Could not delete the view");
    let gone = std::rc::Rc::new(gone);
    dialog.connect_response(Some("delete"), move |_, _| {
        let Some(server) = super::ister::server() else {
            return;
        };
        let (id, failed, gone) = (id.clone(), failed.clone(), gone.clone());
        glib::spawn_future_local(async move {
            match runtime::run(async move { server.delete_view(&id).await }).await {
                Ok(()) => gone(),
                Err(err) => crate::notify::failure(&failed, &err),
            }
        });
    });
    dialog.present(Some(from));
}
