//! Search results across all libraries, one row per kind of item.

use std::cell::RefCell;

use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::prelude::*;
use gtk::{glib, CompositeTemplate};

use super::List;
use crate::i18n::gettext;
use crate::runtime;
use crate::session::Session;

/// How many results are asked for, of all kinds together.
const RESULTS: u32 = 60;

/// The kinds a row is made of, with the heading of their row; what is of
/// none of these comes last, under "More".
fn kinds() -> [(Option<ItemKind>, String); 10] {
    [
        (Some(ItemKind::Movie), gettext("Movies")),
        (Some(ItemKind::Show), gettext("Shows")),
        (Some(ItemKind::Episode), gettext("Episodes")),
        (Some(ItemKind::Artist), gettext("Artists")),
        (Some(ItemKind::Album), gettext("Albums")),
        (Some(ItemKind::Track), gettext("Tracks")),
        (Some(ItemKind::Playlist), gettext("Playlists")),
        (Some(ItemKind::Clip), gettext("Videos")),
        (Some(ItemKind::Season), gettext("Seasons")),
        (None, gettext("More")),
    ]
}

/// The results kind by kind, in the order of [`kinds`] and each in the
/// order the server gave them: the best first.
fn by_kind(items: Vec<Item>) -> Vec<Vec<Item>> {
    let kinds = kinds();
    let mut rows: Vec<Vec<Item>> = kinds.iter().map(|_| Vec::new()).collect();
    for item in items {
        let row = kinds
            .iter()
            .position(|(kind, _)| *kind == Some(item.kind))
            .unwrap_or(kinds.len() - 1);
        rows[row].push(item);
    }
    rows
}

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/search_view.ui")]
    pub struct SearchView {
        #[template_child]
        pub _stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub _results_box: TemplateChild<gtk::Box>,
        /// Heading and row of each kind, in the order of [`kinds`].
        pub rows: RefCell<Vec<(gtk::Box, List)>>,
        pub task: RefCell<Option<glib::JoinHandle<()>>>,
        pub query: RefCell<String>,
        /// The library the search is kept to, if it is.
        pub section: RefCell<Option<girens_model::ItemId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SearchView {
        const NAME: &'static str = "search_view";
        type Type = super::SearchView;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            List::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for SearchView {
        fn constructed(&self) {
            self.parent_constructed();
            let mut rows = Vec::new();
            for (kind, title) in kinds() {
                let list: List = glib::Object::new();
                list.set_visible(false);
                list.set_margin_start(6);
                // Episodes by their own picture, as on the start page.
                list.set_stills(kind == Some(ItemKind::Episode));
                let heading = crate::views::list::shelf_heading(&title, None, &list);
                heading.set_visible(false);
                self._results_box.append(&heading);
                self._results_box.append(&list);
                rows.push((heading, list));
            }
            self.rows.replace(rows);
            self._stack.add_named(
                &crate::views::bones::shelves(3, crate::views::cover_box::Shape::Poster, 150),
                Some("loading"),
            );
        }
    }

    impl WidgetImpl for SearchView {}
    impl BoxImpl for SearchView {}
}

glib::wrapper! {
    pub struct SearchView(ObjectSubclass<imp::SearchView>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Default for SearchView {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl SearchView {
    /// What was searched for last.
    pub fn query(&self) -> String {
        self.imp().query.borrow().clone()
    }

    /// Keeps the search to one library, or to none with `None`, and
    /// searches again for what was asked last.
    pub fn set_section(&self, section: Option<girens_model::ItemId>) {
        if *self.imp().section.borrow() == section {
            return;
        }
        self.imp().section.replace(section);
        let query = self.query();
        if !query.is_empty() {
            self.search(&query);
        }
    }

    pub fn set_cover_width(&self, width: i32) {
        for (_, list) in self.imp().rows.borrow().iter() {
            list.set_cover_width(width);
        }
    }

    /// Shows the new state of an item, e.g. after it was marked as played.
    pub fn update_item(&self, item: &Item) {
        for (_, list) in self.imp().rows.borrow().iter() {
            list.update_item(item);
        }
    }

    fn show_row(&self, index: usize, items: Vec<Item>) {
        if let Some((heading, list)) = self.imp().rows.borrow().get(index) {
            let found = !items.is_empty();
            list.set_items(items);
            heading.set_visible(found);
            list.set_visible(found);
        }
    }

    /// Searches for `query`; results of an earlier search are dropped.
    pub fn search(&self, query: &str) {
        let imp = self.imp();
        imp.query.replace(query.to_owned());
        for index in 0..kinds().len() {
            self.show_row(index, Vec::new());
        }
        let Some(server) = Session::current().server() else {
            return;
        };
        imp._stack.set_visible_child_name("loading");
        let query = query.to_owned();
        let section = *imp.section.borrow();

        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let asked = {
                    let query = query.clone();
                    runtime::run(async move { server.search_all(&query, section, RESULTS).await }).await
                };
                let mut found = false;
                match asked {
                    Ok(items) => {
                        for (index, items) in by_kind(items).into_iter().enumerate() {
                            found |= !items.is_empty();
                            view.show_row(index, items);
                        }
                        if found {
                            view.imp()._stack.set_visible_child_name("results");
                        }
                    }
                    Err(err) => {
                        let retry = glib::clone!(
                            #[weak]
                            view,
                            #[strong]
                            query,
                            move || view.search(&query)
                        );
                        crate::notify::failure_with_retry(&crate::messages::search(), &err, retry);
                    }
                }
                if !found {
                    view.imp()._stack.set_visible_child_name("empty");
                }
            }
        ));
        if let Some(previous) = imp.task.replace(Some(task)) {
            previous.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_shown_kind_by_kind_in_the_order_they_came() {
        let item = |kind, key: u64| Item {
            kind,
            rating_key: key.into(),
            ..Item::default()
        };
        let rows = by_kind(vec![
            item(ItemKind::Track, 1),
            item(ItemKind::Movie, 2),
            item(ItemKind::Photo, 3),
            item(ItemKind::Track, 4),
        ]);
        let keys = |row: &Vec<Item>| row.iter().map(|item| item.rating_key).collect::<Vec<_>>();
        assert_eq!(keys(&rows[0]), [2.into()]);
        assert_eq!(keys(&rows[5]), [1.into(), 4.into()]);
        // What has no row of its own comes last.
        assert_eq!(keys(&rows[9]), [3.into()]);
    }
}
