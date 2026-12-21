//! Home: what the user is in the middle of, and of each library what
//! came last.

use std::cell::{Cell, RefCell};

use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind, LibrarySection};
use gtk::prelude::*;
use gtk::{glib, CompositeTemplate};

use super::cover_box::Shape;
use super::List;
use crate::i18n::gettext;
use crate::runtime;
use crate::session::Session;

/// How many empty tiles a row shows while it is loading.
const PLACEHOLDERS: usize = 8;
/// How many items a row of a library shows.
const NEWEST: u32 = 16;

/// A row of tiles under its heading.
struct Row {
    /// What the row is of: `deck`, `playlists` or the key of a library.
    id: String,
    heading: gtk::Widget,
    list: List,
}

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/discover_view.ui")]
    pub struct DiscoverView {
        #[template_child]
        pub _rows: TemplateChild<gtk::Box>,
        pub(super) rows: RefCell<Vec<Row>>,
        pub cover_width: Cell<i32>,
        pub refresh_task: RefCell<Option<glib::JoinHandle<()>>>,
        /// The server whose items the rows show, once they were loaded.
        pub loaded_from: RefCell<Option<String>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DiscoverView {
        const NAME: &'static str = "discover_view";
        type Type = super::DiscoverView;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            List::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for DiscoverView {}
    impl WidgetImpl for DiscoverView {}
    impl BinImpl for DiscoverView {}
}

glib::wrapper! {
    pub struct DiscoverView(ObjectSubclass<imp::DiscoverView>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for DiscoverView {
    fn default() -> Self {
        glib::Object::new()
    }
}

/// What a row is to show.
struct Wanted {
    id: String,
    title: String,
    /// The library the heading leads to.
    section: Option<LibrarySection>,
    items: Vec<Item>,
}

impl DiscoverView {
    pub fn set_cover_width(&self, width: i32) {
        self.imp().cover_width.set(width);
        for row in self.imp().rows.borrow().iter() {
            row.list.set_cover_width(width);
        }
    }

    /// Shows the new state of an item, e.g. after it was marked as played.
    pub fn update_item(&self, item: &Item) {
        for row in self.imp().rows.borrow().iter() {
            row.list.update_item(item);
        }
    }

    /// The heading of a row: a name, which leads to the library when the
    /// row is of one.
    fn heading(title: &str, section: Option<&LibrarySection>) -> gtk::Widget {
        let label = gtk::Label::new(Some(title));
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&label);
        let button = gtk::Button::builder()
            .child(&content)
            .halign(gtk::Align::Start)
            .margin_top(18)
            .margin_start(10)
            .css_classes(["flat", "row-heading"])
            .build();
        match section {
            Some(section) => {
                content.append(&gtk::Image::from_icon_name("go-next-symbolic"));
                button.set_action_name(Some("win.show-section-by-id"));
                button.set_action_target_value(Some(&section.key.as_str().to_variant()));
                button.set_tooltip_text(Some(&gettext("Show all")));
            }
            // Nothing to go to: a name and no more.
            None => button.set_can_target(false),
        }
        button.upcast()
    }

    /// The row with this id, made when it was not there yet.
    fn row(&self, id: &str, title: &str, section: Option<&LibrarySection>) -> (gtk::Widget, List) {
        let imp = self.imp();
        if let Some(row) = imp.rows.borrow().iter().find(|row| row.id == id) {
            return (row.heading.clone(), row.list.clone());
        }
        let heading = Self::heading(title, section);
        let list = List::default();
        list.set_margin_start(6);
        list.set_cover_width(imp.cover_width.get());
        imp.rows.borrow_mut().push(Row {
            id: id.to_owned(),
            heading: heading.clone(),
            list: list.clone(),
        });
        (heading, list)
    }

    /// Puts the rows on the page in the order of `wanted`, with their
    /// items; a row without items is not shown.
    fn show(&self, wanted: Vec<Wanted>) {
        let imp = self.imp();
        while let Some(child) = imp._rows.first_child() {
            imp._rows.remove(&child);
        }
        let ids: Vec<String> = wanted.iter().map(|row| row.id.clone()).collect();
        imp.rows.borrow_mut().retain(|row| ids.contains(&row.id));
        for row in wanted {
            let (heading, list) = self.row(&row.id, &row.title, row.section.as_ref());
            let filled = !row.items.is_empty();
            list.set_items(row.items);
            heading.set_visible(filled);
            list.set_visible(filled);
            imp._rows.append(&heading);
            imp._rows.append(&list);
        }
    }

    /// Reloads all rows from the connected server.
    pub fn refresh(&self) {
        let imp = self.imp();
        let Some(server) = Session::current().server() else {
            return;
        };
        // Rows that already show this server keep their items until the new
        // ones are in; otherwise empty tiles take their place, so that the
        // page does not jump when the items arrive.
        let machine = Session::current().machine_identifier();
        if machine.is_none() || *imp.loaded_from.borrow() != machine {
            imp.rows.borrow_mut().clear();
            while let Some(child) = imp._rows.first_child() {
                imp._rows.remove(&child);
            }
            for (id, title) in [
                ("deck", gettext("Continue watching")),
                ("waiting", gettext("Recently added")),
            ] {
                let (heading, list) = self.row(id, &title, None);
                list.set_placeholders(PLACEHOLDERS, Shape::Poster);
                imp._rows.append(&heading);
                imp._rows.append(&list);
            }
        }
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let (deck, sections, playlists) = runtime::run(async move {
                    let (deck, sections, playlists) =
                        tokio::join!(server.on_deck(), server.sections(), server.playlists());
                    // Of every library what came last, all asked at once.
                    let asked: Vec<_> = sections
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|section| section.kind != ItemKind::Photo)
                        .map(|section| {
                            let server = server.clone();
                            tokio::spawn(async move {
                                let newest = server
                                    .section_newest(section.key, section.kind, NEWEST)
                                    .await;
                                (section, newest)
                            })
                        })
                        .collect();
                    let mut newest = Vec::new();
                    for answer in asked {
                        if let Ok(answer) = answer.await {
                            newest.push(answer);
                        }
                    }
                    (deck, newest, playlists)
                })
                .await;
                let retry = || {
                    glib::clone!(
                        #[weak]
                        view,
                        move || view.refresh()
                    )
                };
                let mut wanted = vec![Wanted {
                    id: "deck".into(),
                    title: gettext("Continue watching"),
                    section: None,
                    items: deck.unwrap_or_else(|err| {
                        crate::notify::failure_with_retry(
                            &crate::messages::load_on_deck(),
                            &err,
                            retry(),
                        );
                        Vec::new()
                    }),
                }];
                let mut failed = None;
                for (section, newest) in sections {
                    let items = newest.unwrap_or_else(|err| {
                        failed = Some(err);
                        Vec::new()
                    });
                    wanted.push(Wanted {
                        id: section.key.as_str().to_owned(),
                        title: section.title.clone(),
                        // Plex lists the new seasons and episodes, Ister the shows.
                        items: if section.kind == ItemKind::Show {
                            one_per_show(items)
                        } else {
                            items
                        },
                        section: Some(section),
                    });
                }
                if let Some(err) = failed {
                    crate::notify::failure_with_retry(
                        &crate::messages::load_recently_added(),
                        &err,
                        retry(),
                    );
                }
                wanted.push(Wanted {
                    id: "playlists".into(),
                    title: gettext("Playlists"),
                    section: None,
                    // The page works without them.
                    items: playlists.unwrap_or_default(),
                });
                view.show(wanted);
                view.imp().loaded_from.replace(machine);
            }
        ));
        if let Some(previous) = imp.refresh_task.replace(Some(task)) {
            previous.abort();
        }
    }
}

/// Keeps the newest season or episode of each show, so that a show with
/// several new seasons does not fill the row by itself.
fn one_per_show(items: Vec<Item>) -> Vec<Item> {
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter(|item| {
            let show = match item.kind {
                ItemKind::Episode => item.grandparent_rating_key,
                ItemKind::Season => item.parent_rating_key,
                _ => None,
            }
            .unwrap_or(item.rating_key);
            seen.insert(show)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use girens_model::ItemId;

    fn item(kind: ItemKind, key: u64, parent: Option<u64>, grandparent: Option<u64>) -> Item {
        Item {
            kind,
            rating_key: ItemId::from(key),
            parent_rating_key: parent.map(ItemId::from),
            grandparent_rating_key: grandparent.map(ItemId::from),
            ..Default::default()
        }
    }

    #[test]
    fn a_show_appears_once_among_the_recently_added() {
        let items = vec![
            item(ItemKind::Season, 12, Some(1), None),
            item(ItemKind::Season, 13, Some(1), None),
            item(ItemKind::Episode, 25, Some(21), Some(2)),
            item(ItemKind::Season, 14, Some(1), None),
            item(ItemKind::Show, 3, None, None),
            item(ItemKind::Episode, 26, Some(22), Some(2)),
        ];
        let keys: Vec<ItemId> = one_per_show(items)
            .iter()
            .map(|item| item.rating_key)
            .collect();
        assert_eq!(keys, [12, 25, 3].map(ItemId::from));
    }
}
