//! The dialog that asks which playlist something is to be added to, or
//! makes a new one for it.

use adw::prelude::*;
use girens_model::model::{Item, ItemKind};
use girens_model::ItemId;
use gtk::glib;

use crate::i18n::{gettext, gettext_f};
use crate::runtime;
use crate::session::Session;

/// Asks which playlist the track with this rating key goes on, and adds it.
pub fn present(parent: &impl IsA<gtk::Widget>, track: ItemId) {
    let Some(server) = Session::current().server() else {
        return;
    };

    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .valign(gtk::Align::Start)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&list)
        .build();
    let spinner = adw::Spinner::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .width_request(32)
        .height_request(32)
        .margin_top(48)
        .margin_bottom(48)
        .build();
    let stack = gtk::Stack::new();
    stack.add_child(&spinner);
    stack.add_child(&scrolled);

    let page = adw::ToolbarView::new();
    page.add_top_bar(&adw::HeaderBar::new());
    page.set_content(Some(&stack));
    let dialog = adw::Dialog::builder()
        .title(gettext("Add to Playlist"))
        .content_width(380)
        // It takes its size when it opens, before the playlists are known.
        .content_height(440)
        .child(&page)
        .build();

    glib::spawn_future_local(glib::clone!(
        #[weak]
        dialog,
        async move {
            let fetched = {
                let server = server.clone();
                runtime::run(async move {
                    let item = server.item(track).await?;
                    Ok::<_, girens_model::Error>((server.playlists().await?, item))
                })
                .await
            };
            let (playlists, item): (Vec<Item>, Item) = match fetched {
                Ok(fetched) => fetched,
                Err(err) => {
                    dialog.close();
                    crate::notify::failure(&crate::messages::load_playlists(), &err);
                    return;
                }
            };
            // A list that fills itself takes nothing, and music does not
            // go on a list of videos, nor a film on one of music.
            let audio = matches!(
                item.kind,
                ItemKind::Track | ItemKind::Album | ItemKind::Artist
            );
            let playlists: Vec<Item> = playlists
                .into_iter()
                .filter(|playlist| !playlist.smart)
                .filter(|playlist| match playlist.playlist_type.as_deref() {
                    Some("audio") => audio,
                    Some("video") => !audio,
                    _ => true,
                })
                .collect();
            let new = adw::ButtonRow::builder()
                .title(crate::messages::new_playlist_row())
                .start_icon_name("list-add-symbolic")
                .build();
            {
                let server = server.clone();
                let title = item.title.clone();
                new.connect_activated(glib::clone!(
                    #[weak]
                    dialog,
                    move |row| {
                        let parent = dialog.parent().unwrap_or_else(|| row.clone().upcast());
                        ask_name(&parent, server.clone(), &title, track);
                        dialog.close();
                    }
                ));
            }
            list.append(&new);
            for playlist in playlists {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&playlist.title))
                    .activatable(true)
                    .build();
                row.add_suffix(&gtk::Image::from_icon_name("list-add-symbolic"));
                let server = server.clone();
                row.connect_activated(glib::clone!(
                    #[weak]
                    dialog,
                    move |_| {
                        dialog.close();
                        add(server.clone(), playlist.rating_key, playlist.title.clone(), track);
                    }
                ));
                list.append(&row);
            }
            stack.set_visible_child(&scrolled);
        }
    ));
    dialog.present(Some(parent));
}

fn add(server: crate::backend::Server, playlist: ItemId, title: String, track: ItemId) {
    glib::spawn_future_local(async move {
        let added = runtime::run(async move {
            let track = server.item(track).await?;
            server.add_to_playlist(playlist, &track).await
        })
        .await;
        match added {
            Ok(()) => crate::notify::message(&gettext_f("Added to “{}”", &[&title])),
            Err(err) => {
                crate::notify::failure(&gettext("Could not add to the playlist"), &err)
            }
        }
    });
}

/// Asks what the new playlist is to be called, and makes it with the item
/// with this rating key on it.
fn ask_name(parent: &gtk::Widget, server: crate::backend::Server, suggestion: &str, track: ItemId) {
    let entry = adw::EntryRow::builder()
        .title(gettext("Name"))
        .text(suggestion)
        .activates_default(true)
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&entry);
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("New Playlist"))
        .extra_child(&group)
        .close_response("cancel")
        .default_response("create")
        .build();
    dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("create", &gettext("C_reate"))]);
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    entry.connect_changed(glib::clone!(
        #[weak]
        dialog,
        move |entry| dialog.set_response_enabled("create", !entry.text().trim().is_empty())
    ));
    let window = parent.clone();
    let typed = entry.clone();
    dialog.connect_response(Some("create"), move |_, _| {
        let name = typed.text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let server = server.clone();
        let window = window.clone();
        glib::spawn_future_local(async move {
            let title = name.clone();
            let made = runtime::run(async move {
                let item = server.item(track).await?;
                server.create_playlist(&name, &item).await
            })
            .await;
            match made {
                Ok(_) => {
                    crate::notify::message(&gettext_f("Added to “{}”", &[&title]));
                    let _ = window.activate_action("win.library-changed", None);
                }
                Err(err) => {
                    crate::notify::failure(&gettext("Could not make the playlist"), &err)
                }
            }
        });
    });
    dialog.present(Some(parent));
    entry.grab_focus();
}
