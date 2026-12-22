//! What to go on with once a queue of music played to its end: more of
//! the artist after an album, the episodes not heard yet after a podcast,
//! and else what the server finds alike. It shows where the music bar
//! was, and goes when something plays again or when it is closed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use girens_model::model::{Item, ItemKind};
use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{gettext, gettext_f};
use crate::player::{Event, Player};
use crate::runtime;
use crate::session::Session;

/// How many suggestions there are at most.
const MOST: usize = 12;
/// How close to its end, in milliseconds, the last item has to have been
/// for the queue to count as played out rather than stopped.
const ENDING_MS: u64 = 5000;

/// Whether the queue ran out by itself: music, nothing after it, and its
/// last item nearly over.
fn ran_out(item: &Item, video: bool, position: u64, has_next: bool) -> bool {
    let length = item.duration.unwrap_or(0);
    !video && !has_next && length > 0 && position + ENDING_MS >= length
}

/// The bar; it goes right above the place of the music bar.
pub fn bar(player: &Player) -> gtk::Revealer {
    let small = gtk::Label::builder()
        .label(gettext("The queue ended"))
        .xalign(0.0)
        .css_classes(["caption", "dim-label"])
        .build();
    let title = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let names = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .build();
    names.append(&small);
    names.append(&title);
    let close = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text(gettext("Close"))
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .build();
    let top = gtk::Box::builder()
        .spacing(6)
        .margin_start(12)
        .margin_end(6)
        .margin_top(6)
        .build();
    top.append(&names);
    top.append(&close);
    let list = super::List::default();
    list.set_cover_width(96);
    list.set_margin_start(6);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["toolbar-like"])
        .build();
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&top);
    content.append(&list);
    let revealer = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .child(&content)
        .build();
    close.connect_clicked(glib::clone!(
        #[weak]
        revealer,
        move |_| revealer.set_reveal_child(false)
    ));

    // What plays, to know at its stop how it ended.
    let last: Rc<RefCell<Option<(Item, bool)>>> = Rc::default();
    let position = Rc::new(Cell::new(0u64));
    player.connect(glib::clone!(
        #[weak]
        revealer,
        #[weak]
        title,
        #[weak]
        list,
        #[strong]
        player,
        move |event| match event {
            Event::Started { item, video } => {
                last.replace(Some(((**item).clone(), *video)));
                position.set(0);
                revealer.set_reveal_child(false);
            }
            Event::Position(at) => position.set(*at),
            Event::Stopped => {
                let Some((item, video)) = last.take() else {
                    return;
                };
                if !ran_out(&item, video, position.get(), player.has_next()) {
                    return;
                }
                glib::spawn_future_local(async move {
                    let Some((name, items)) = suggestions(item).await else {
                        return;
                    };
                    // Something else may have been started meanwhile.
                    if items.is_empty() || crate::player::now_playing().is_some() {
                        return;
                    }
                    title.set_label(&name);
                    list.set_items(items);
                    revealer.set_reveal_child(true);
                });
            }
            _ => {}
        }
    ));
    revealer
}

/// What to suggest after `last`, and what to call it.
async fn suggestions(last: Item) -> Option<(String, Vec<Item>)> {
    let server = Session::current().server()?;
    let podcast = last
        .parent_rating_key
        .filter(|_| last.rating_key.to_string().starts_with("podcastepisode-"));
    let artist = last
        .grandparent_rating_key
        .filter(|_| last.kind == ItemKind::Track && podcast.is_none());
    let (name, found) = if let Some(podcast) = podcast {
        let own = last.rating_key;
        let found = runtime::run(async move { server.children(podcast).await }).await;
        let found = found.map(|items| {
            items
                .into_iter()
                .filter(|item| item.view_count == 0 && item.rating_key != own)
                .collect::<Vec<_>>()
        });
        (gettext("Episodes not heard yet"), found)
    } else if let Some(artist) = artist {
        let album = last.parent_rating_key;
        let found = runtime::run(async move { server.children(artist).await }).await;
        let found = found.map(|items| {
            items
                .into_iter()
                .filter(|item| Some(item.rating_key) != album)
                .collect::<Vec<_>>()
        });
        let name = match &last.grandparent_title {
            Some(artist) => gettext_f("More from {}", &[artist]),
            None => gettext("More from this artist"),
        };
        (name, found)
    } else {
        let id = last.rating_key;
        let found = runtime::run(async move { server.related(id, MOST as u32).await }).await;
        (gettext("You might also like"), found)
    };
    let mut found = found.ok()?;
    found.truncate(MOST);
    Some((name, found))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(length: Option<u64>) -> Item {
        Item {
            kind: ItemKind::Track,
            duration: length,
            ..Item::default()
        }
    }

    #[test]
    fn only_music_that_played_to_its_end_ran_out() {
        let song = track(Some(200_000));
        assert!(ran_out(&song, false, 198_000, false));
        // Stopped halfway.
        assert!(!ran_out(&song, false, 90_000, false));
        // Something was still waiting.
        assert!(!ran_out(&song, false, 198_000, true));
        // A film is not followed by a row of covers.
        assert!(!ran_out(&song, true, 198_000, false));
        // Without a length there is no telling.
        assert!(!ran_out(&track(None), false, 198_000, false));
    }
}
