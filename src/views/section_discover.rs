//! What there is to discover in one library: what to go on with, what is
//! new, and what the user played last, played most and rated highest.

use gtk::glib;
use gtk::prelude::*;

use girens_model::model::{Item, LibrarySection};

use crate::i18n::gettext;
use crate::runtime;
use crate::session::Session;

/// How many items a row asks for.
const ROW: u32 = 20;

/// The rows of `section`; they are fetched when the page is first seen.
/// `on_empty` hears it when the library turns out to have none.
pub fn page(
    section: &LibrarySection,
    cover_width: i32,
    on_empty: impl Fn() + 'static,
) -> gtk::Widget {
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_bottom(18)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&rows)
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("starred-symbolic")
        .title(gettext("Nothing to Discover Yet"))
        .description(gettext("What you play and rate of this library shows here."))
        .build();
    let stack = gtk::Stack::new();
    let waiting = adw::Spinner::builder()
        .width_request(48)
        .height_request(48)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    stack.add_child(&waiting);
    stack.add_child(&scrolled);
    stack.add_child(&empty);

    let section = section.clone();
    let loaded = std::cell::Cell::new(false);
    let on_empty = std::rc::Rc::new(on_empty);
    stack.connect_map(glib::clone!(
        #[weak]
        rows,
        #[weak]
        scrolled,
        #[weak]
        empty,
        move |stack| {
            if loaded.replace(true) {
                return;
            }
            let Some(server) = Session::current().server() else {
                return;
            };
            let (key, kind) = (section.key, section.kind);
            let on_empty = on_empty.clone();
            glib::spawn_future_local(glib::clone!(
                #[weak]
                stack,
                async move {
                    let found = runtime::run(async move {
                        tokio::join!(
                            server.section_on_deck(key),
                            server.section_newest(key, kind, ROW),
                            server.section_discover(key, kind, ROW),
                        )
                    })
                    .await;
                    let (deck, newest, own) = found;
                    let own = own.unwrap_or_default();
                    let made: Vec<(String, Vec<Item>)> = vec![
                        (gettext("Continue watching"), deck.unwrap_or_default()),
                        (gettext("Recently added"), newest.unwrap_or_default()),
                        (crate::messages::recently_played(), own.recently_played),
                        (crate::messages::most_played(), own.most_played),
                        (crate::messages::highest_rated(), own.highest_rated),
                    ];
                    let mut any = false;
                    for (title, items) in made {
                        if items.is_empty() {
                            continue;
                        }
                        any = true;
                        let heading = gtk::Label::builder()
                            .label(title)
                            .halign(gtk::Align::Start)
                            .margin_top(18)
                            .margin_start(18)
                            .margin_bottom(6)
                            .css_classes(["row-heading"])
                            .build();
                        let list = super::List::default();
                        list.set_margin_start(6);
                        list.set_cover_width(cover_width);
                        list.set_items(items);
                        rows.append(&heading);
                        rows.append(&list);
                    }
                    if any {
                        stack.set_visible_child(&scrolled);
                    } else {
                        stack.set_visible_child(&empty);
                        on_empty();
                    }
                }
            ));
        }
    ));
    stack.upcast()
}
