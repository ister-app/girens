//! Following podcasts on an Ister server: finding one in the directory
//! or by the address of its feed, and letting go of one.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use girens_ister::IsterServer;
use girens_model::ItemId;
use gtk::glib;

use crate::i18n::{gettext, gettext_f};
use crate::{images, runtime};

/// Whether the text is the address of a feed and not words to look for.
fn is_address(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

/// Has the server follow the feed and opens the podcast it became.
fn follow(server: IsterServer, feed: String, dialog: &adw::Dialog, button: Option<&gtk::Button>) {
    if let Some(button) = button {
        button.set_sensitive(false);
    }
    let button = button.cloned();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        dialog,
        async move {
            let followed =
                runtime::run(async move { server.subscribe_podcast(&feed).await }).await;
            match followed {
                Ok(podcast) => {
                    let _ = dialog.activate_action("win.library-changed", None);
                    let _ = dialog.activate_action(
                        "win.show-album-by-id",
                        Some(&podcast.as_str().to_variant()),
                    );
                    dialog.close();
                }
                Err(err) => {
                    if let Some(button) = button {
                        button.set_sensitive(true);
                    }
                    crate::notify::failure(&crate::messages::could_not_follow_podcast(), &err);
                }
            }
        }
    ));
}

/// Asks for a podcast to follow: by words the directory of the server
/// looks for, or by the address of a feed.
pub fn present_find(parent: &impl IsA<gtk::Widget>) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(gettext("Name of a podcast or address of a feed"))
        .search_delay(500)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .valign(gtk::Align::Start)
        .margin_top(6)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&list)
        .build();
    let hint = adw::StatusPage::builder()
        .icon_name("audio-input-microphone-symbolic")
        .title(gettext("Follow a Podcast"))
        .description(gettext(
            "Search for a podcast by its name, or paste the address of its feed.",
        ))
        .css_classes(["compact"])
        .vexpand(true)
        .build();
    let nothing = adw::StatusPage::builder()
        .icon_name("edit-find-symbolic")
        .title(gettext("No Podcasts Found"))
        .css_classes(["compact"])
        .vexpand(true)
        .build();
    let waiting = adw::Spinner::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .width_request(32)
        .height_request(32)
        .vexpand(true)
        .build();
    let stack = gtk::Stack::new();
    stack.add_child(&hint);
    stack.add_child(&waiting);
    stack.add_child(&scrolled);
    stack.add_child(&nothing);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&entry);
    content.append(&stack);
    let page = adw::ToolbarView::new();
    page.add_top_bar(&adw::HeaderBar::new());
    page.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title(gettext("Follow a Podcast"))
        .content_width(460)
        .content_height(560)
        .child(&page)
        .build();

    // Counts the searches: the answer to an earlier one is dropped.
    let asked = Rc::new(Cell::new(0u32));
    entry.connect_search_changed(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        stack,
        #[weak]
        list,
        #[weak]
        scrolled,
        #[weak]
        hint,
        #[weak]
        nothing,
        #[weak]
        waiting,
        #[strong]
        server,
        move |entry| {
            let term = entry.text().trim().to_owned();
            let now = asked.get() + 1;
            asked.set(now);
            list.remove_all();
            if term.len() < 2 {
                stack.set_visible_child(&hint);
                return;
            }
            if is_address(&term) {
                // An address is followed as it is.
                let row = adw::ActionRow::builder()
                    .title(crate::messages::follow_feed())
                    .subtitle(glib::markup_escape_text(&term))
                    .build();
                let button = gtk::Button::builder()
                    .label(crate::messages::follow())
                    .valign(gtk::Align::Center)
                    .css_classes(["suggested-action"])
                    .build();
                button.connect_clicked(glib::clone!(
                    #[weak]
                    dialog,
                    #[strong]
                    server,
                    move |button| follow(server.clone(), term.clone(), &dialog, Some(button))
                ));
                row.add_suffix(&button);
                list.append(&row);
                stack.set_visible_child(&scrolled);
                return;
            }
            stack.set_visible_child(&waiting);
            let server = server.clone();
            let asked = asked.clone();
            glib::spawn_future_local(async move {
                let found = {
                    let server = server.clone();
                    runtime::run(async move { server.search_podcast_directory(&term).await }).await
                };
                if asked.get() != now {
                    return;
                }
                let found = match found {
                    Ok(found) => found,
                    Err(err) => {
                        crate::notify::failure(&crate::messages::could_not_search_for_podcasts(), &err);
                        Vec::new()
                    }
                };
                if found.is_empty() {
                    stack.set_visible_child(&nothing);
                    return;
                }
                for podcast in found {
                    let row = adw::ActionRow::builder()
                        .title(glib::markup_escape_text(
                            podcast.name.as_deref().unwrap_or(&podcast.feed_url),
                        ))
                        .subtitle(glib::markup_escape_text(
                            podcast.author.as_deref().unwrap_or_default(),
                        ))
                        .title_lines(2)
                        .subtitle_lines(1)
                        .build();
                    let picture = gtk::Image::builder()
                        .pixel_size(48)
                        .icon_name("audio-input-microphone-symbolic")
                        .overflow(gtk::Overflow::Hidden)
                        .css_classes(["cover-picture"])
                        .margin_top(6)
                        .margin_bottom(6)
                        .build();
                    row.add_prefix(&picture);
                    if let Some(url) = podcast.artwork_url.clone() {
                        glib::spawn_future_local(glib::clone!(
                            #[weak]
                            picture,
                            async move {
                                if let Some(texture) = images::web(&url).await {
                                    picture.set_paintable(Some(&texture));
                                }
                            }
                        ));
                    }
                    let button = gtk::Button::builder()
                        .label(crate::messages::follow())
                        .valign(gtk::Align::Center)
                        .build();
                    let feed = podcast.feed_url.clone();
                    button.connect_clicked(glib::clone!(
                        #[weak]
                        dialog,
                        #[strong]
                        server,
                        move |button| follow(server.clone(), feed.clone(), &dialog, Some(button))
                    ));
                    row.add_suffix(&button);
                    list.append(&row);
                }
                stack.set_visible_child(&scrolled);
            });
        }
    ));
    dialog.present(Some(parent));
    entry.grab_focus();
}

/// Asks whether the podcast is to be let go of, and does so.
pub fn ask_unfollow(parent: &impl IsA<gtk::Widget>, podcast: ItemId) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let parent: gtk::Widget = parent.clone().upcast();
    glib::spawn_future_local(async move {
        // Its name, for the question.
        let name = {
            let server = crate::session::Session::current().server();
            match server {
                Some(server) => runtime::run(async move { server.item(podcast).await })
                    .await
                    .map(|item| item.title)
                    .unwrap_or_default(),
                None => String::new(),
            }
        };
        let dialog = adw::AlertDialog::builder()
            .heading(gettext_f("Unfollow “{}”?", &[&name]))
            .body(gettext(
                "The server forgets the podcast, its episodes and where you were in them.",
            ))
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[
            ("cancel", &gettext("_Cancel")),
            ("unfollow", &gettext("_Unfollow")),
        ]);
        dialog.set_response_appearance("unfollow", adw::ResponseAppearance::Destructive);
        let answer = dialog.choose_future(Some(&parent)).await;
        if answer != "unfollow" {
            return;
        }
        let done = runtime::run(async move { server.unsubscribe_podcast(podcast).await }).await;
        match done {
            Ok(()) => {
                let _ = parent.activate_action(
                    "win.podcast-gone",
                    Some(&podcast.as_str().to_variant()),
                );
            }
            Err(err) => crate::notify::failure(&gettext("Could not unfollow the podcast"), &err),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_told_from_words() {
        assert!(is_address("https://example.org/feed.xml"));
        assert!(!is_address("history of rome"));
    }
}
