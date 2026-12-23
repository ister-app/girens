//! The grid of one library, of the playlists, or of an album of photos.

use girens_model::ItemId;
use std::cell::{Cell, RefCell};

use adw::subclass::prelude::*;
use girens_model::model::{ItemKind, LibrarySection, SortOption};
use gtk::prelude::*;
use gtk::{glib, CompositeTemplate};

use super::List;
use crate::i18n::gettext;
use crate::session::Session;
use crate::{runtime, store};

const PAGE_SIZE: u32 = 100;

/// Translated name of a way to sort; unknown ones as the server calls them.
fn sort_label(sort: &SortOption) -> String {
    // Each name is a literal `gettext` call so that it is extracted.
    match sort.key.as_str() {
        "addedAt" => gettext("Added at"),
        "lastViewedAt" => gettext("Last viewed at"),
        "originallyAvailableAt" => gettext("Originally available at"),
        "titleSort" => gettext("Title"),
        "rating" => gettext("Rating"),
        "unwatched" => gettext("Unwatched"),
        "viewCount" => gettext("View count"),
        "userRating" => gettext("User rating"),
        "mediaHeight" => gettext("Media height"),
        "duration" => gettext("Duration"),
        _ => sort.title.clone(),
    }
}

/// What the items of a kind are called together.
fn kind_label(kind: ItemKind) -> String {
    match kind {
        ItemKind::Artist => gettext("Artists"),
        ItemKind::Album => gettext("Albums"),
        ItemKind::Track => gettext("Tracks"),
        ItemKind::Episode => gettext("Episodes"),
        _ => gettext("Shows"),
    }
}

/// `12 albums`: how many there are of a kind.
fn count_label(kind: ItemKind, count: u32) -> String {
    use crate::i18n::ngettext_f;
    match kind {
        ItemKind::Movie => ngettext_f("{} film", "{} films", count),
        ItemKind::Show => ngettext_f("{} show", "{} shows", count),
        ItemKind::Episode => ngettext_f("{} episode", "{} episodes", count),
        ItemKind::Artist => ngettext_f("{} artist", "{} artists", count),
        ItemKind::Album => super::album_view::album_count(count),
        ItemKind::Track => super::album_view::song_count(count),
        _ => ngettext_f("{} item", "{} items", count),
    }
}

/// Hears the library to play, what it is browsed by, its order and whether
/// to shuffle.
type OnPlay = Box<dyn Fn(LibrarySection, Option<ItemKind>, Option<String>, bool)>;

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/section_view.ui")]
    pub struct SectionView {
        #[template_child]
        pub _title_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _section_flow: TemplateChild<List>,
        #[template_child]
        pub _filter_box: TemplateChild<gtk::DropDown>,
        #[template_child]
        pub _section_controll_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _play_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _shuffle_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _order_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _order_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _load_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _kind_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _kind_bar: TemplateChild<gtk::Box>,
        #[template_child]
        pub _controls_row: TemplateChild<gtk::Box>,
        #[template_child]
        pub _count_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _sort_box: TemplateChild<gtk::Box>,

        /// `None` while the playlists or an album of photos are shown.
        pub section: RefCell<Option<LibrarySection>>,
        /// The kind of items the library is browsed by; `None` for what it
        /// holds itself.
        pub of: Cell<Option<ItemKind>>,
        /// The album of photos that is shown, by rating key.
        pub folder: Cell<Option<ItemId>>,
        pub sort_keys: RefCell<Vec<String>>,
        pub sort: RefCell<Option<String>>,
        pub descending: Cell<bool>,
        /// Number of items requested so far and the size of the library.
        pub offset: Cell<u32>,
        pub total: Cell<u32>,
        pub loading: Cell<bool>,
        pub playlists: Cell<bool>,
        pub updating_sorts: Cell<bool>,
        pub task: RefCell<Option<glib::JoinHandle<()>>>,
        pub on_play: RefCell<Option<OnPlay>>,
        /// Hears whether what the library suggests is to show (`true`) or
        /// the library itself; only a library that has such a page has it.
        pub on_view: RefCell<Option<Box<dyn Fn(bool)>>>,
        /// Whether what the library suggests is chosen.
        pub discovers: Cell<bool>,
        /// The buttons that browse the library, with the kind of each.
        pub browse_buttons: RefCell<Vec<(Option<ItemKind>, gtk::ToggleButton)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SectionView {
        const NAME: &'static str = "section_view";
        type Type = super::SectionView;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            List::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for SectionView {
        fn constructed(&self) {
            self.parent_constructed();
            let view = self.obj();
            self._section_flow.set_grid_mode();
            self._load_box.set_visible(false);

            self._section_flow.connect_end_reached(glib::clone!(
                #[weak]
                view,
                move || view.load_more()
            ));

            self._filter_box.connect_selected_notify(glib::clone!(
                #[weak]
                view,
                move |dropdown| {
                    let imp = view.imp();
                    if imp.updating_sorts.get() {
                        return;
                    }
                    let key = imp
                        .sort_keys
                        .borrow()
                        .get(dropdown.selected() as usize)
                        .cloned();
                    if key.is_some() && key != *imp.sort.borrow() {
                        imp.sort.replace(key);
                        view.sort_changed();
                    }
                }
            ));

            self._order_button.connect_clicked(glib::clone!(
                #[weak]
                view,
                move |_| {
                    let imp = view.imp();
                    imp.descending.set(!imp.descending.get());
                    view.sort_changed();
                }
            ));

            for (button, shuffle) in [(&self._play_button, false), (&self._shuffle_button, true)] {
                button.connect_clicked(glib::clone!(
                    #[weak]
                    view,
                    move |_| {
                        let imp = view.imp();
                        let Some(section) = imp.section.borrow().clone() else {
                            return;
                        };
                        if let Some(callback) = imp.on_play.borrow().as_ref() {
                            callback(section, imp.of.get(), view.sort_parameter(), shuffle);
                        }
                    }
                ));
            }
        }
    }

    impl WidgetImpl for SectionView {}
    impl BinImpl for SectionView {}
}

glib::wrapper! {
    pub struct SectionView(ObjectSubclass<imp::SectionView>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for SectionView {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl SectionView {
    /// The title of what is shown, for the header bar to follow.
    /// The buttons to play and to sort the library with, taken out of the
    /// page to go in its header bar.
    pub fn take_controls(&self) -> gtk::Widget {
        let controls = self.imp()._section_controll_box.get();
        if let Some(parent) = controls.parent().and_downcast::<gtk::Box>() {
            parent.remove(&controls);
            parent.set_visible(false);
        }
        controls.set_margin_top(0);
        controls.set_margin_bottom(0);
        controls.set_margin_end(0);
        controls.set_hexpand(false);
        controls.upcast()
    }

    pub fn title_label(&self) -> gtk::Label {
        self.imp()._title_label.get()
    }

    /// Called with the library, the kind it is browsed by, its sort order
    /// and whether to shuffle when the play or shuffle button is used.
    pub fn connect_play(
        &self,
        callback: impl Fn(LibrarySection, Option<ItemKind>, Option<String>, bool) + 'static,
    ) {
        self.imp().on_play.replace(Some(Box::new(callback)));
    }

    /// The album of photos that is shown, if any.
    pub fn folder(&self) -> Option<ItemId> {
        self.imp().folder.get()
    }

    /// Shows what is in an album of photos: photos, videos and more albums.
    pub fn show_folder(&self, rating_key: ItemId) {
        let imp = self.imp();
        self.reset("");
        imp.section.replace(None);
        imp._kind_bar.set_visible(false);
        imp.playlists.set(false);
        imp.folder.set(Some(rating_key));
        imp._section_controll_box.set_visible(false);
        let Some(server) = Session::current().server() else {
            return;
        };
        // The name comes separately; the photos do not wait for it.
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let album = runtime::run(async move { server.item(rating_key).await }).await;
                if let (Ok(album), Some(_)) = (album, view.folder().filter(|key| *key == rating_key))
                {
                    view.imp()._title_label.set_label(&album.title);
                }
            }
        ));
        self.load_more();
    }

    /// Whether the playlists are shown rather than a library.
    pub fn shows_playlists(&self) -> bool {
        self.imp().playlists.get()
    }

    pub fn set_cover_width(&self, width: i32) {
        self.imp()._section_flow.set_cover_width(width);
    }

    /// Shows the new state of an item, e.g. after it was marked as played.
    pub fn update_item(&self, item: &girens_model::model::Item) {
        self.imp()._section_flow.update_item(item);
    }

    /// `titleSort:asc`, as the server wants it.
    fn sort_parameter(&self) -> Option<String> {
        let imp = self.imp();
        let direction = if imp.descending.get() { "desc" } else { "asc" };
        imp.sort
            .borrow()
            .as_ref()
            .map(|sort| format!("{sort}:{direction}"))
    }

    fn reset(&self, title: &str) {
        let imp = self.imp();
        if let Some(task) = imp.task.take() {
            task.abort();
        }
        imp.loading.set(false);
        imp.offset.set(0);
        imp.total.set(0);
        imp._title_label.set_label(title);
        imp._count_label.set_label("");
        imp._section_flow.clear();
        imp._section_flow.set_empty_message(None);
    }

    /// Drops what is shown: it was loaded for someone else.
    pub fn forget(&self) {
        self.reset("");
        self.imp().section.replace(None);
        self.imp().playlists.set(false);
        self.imp().folder.set(None);
    }

    /// Loads the library that is shown again, as after something was added
    /// to it or taken from it.
    pub fn reload(&self) {
        if let Some(section) = self.imp().section.take() {
            self.show_section(&section);
        }
    }

    /// The library that is shown.
    pub fn section(&self) -> Option<LibrarySection> {
        self.imp().section.borrow().clone()
    }

    /// Offers what `section` can be browsed by, with the one used last
    /// time chosen.
    fn set_kinds(&self, section: &LibrarySection) {
        let imp = self.imp();
        while let Some(button) = imp._kind_box.first_child() {
            imp._kind_box.remove(&button);
        }
        let kinds = section.browse_kinds();
        let discover = imp.on_view.borrow().is_some();
        imp._kind_box.set_visible(discover || !kinds.is_empty());
        imp._kind_bar.set_visible(true);
        imp._sort_box.set_visible(!imp.discovers.get());
        imp._count_label.set_opacity(if imp.discovers.get() { 0.0 } else { 1.0 });
        let user = Session::current().user_key().unwrap_or_default();
        let last = store::section_view(&user, &section.uuid).filter(|kind| kinds.contains(kind));
        imp.of.set(last);
        let mut first: Option<gtk::ToggleButton> = None;
        // What the library suggests comes first; what it is browsed by
        // follows in the same row, so that one of them is chosen at a time.
        if discover {
            let button = gtk::ToggleButton::builder()
                .child(
                    &adw::ButtonContent::builder()
                        .icon_name("starred-symbolic")
                        .label(gettext("Discover"))
                        .build(),
                )
                .css_classes(["season-choice"])
                .build();
            button.set_active(imp.discovers.get());
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |button| {
                    if button.is_active() {
                        view.set_discovers(true);
                    }
                }
            ));
            imp._kind_box.append(&button);
            first = Some(button);
        }
        // A library of one kind is browsed in one way.
        let ways: Vec<(String, Option<ItemKind>)> = if kinds.is_empty() {
            discover
                .then(|| (gettext("Browse"), None))
                .into_iter()
                .collect()
        } else {
            kinds
                .iter()
                // What the library holds itself needs no telling apart.
                .map(|kind| (kind_label(*kind), Some(*kind).filter(|kind| *kind != section.kind)))
                .collect()
        };
        let mut buttons = Vec::new();
        for (label, of) in ways {
            let button = gtk::ToggleButton::builder()
                .label(label)
                .css_classes(["season-choice"])
                .build();
            button.set_group(first.as_ref());
            button.set_active(!imp.discovers.get() && of == last);
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |button| {
                    if button.is_active() {
                        view.set_discovers(false);
                        view.browse_by(of);
                    }
                }
            ));
            imp._kind_box.append(&button);
            first.get_or_insert(button.clone());
            buttons.push((of, button));
        }
        imp.browse_buttons.replace(buttons);
    }

    fn set_discovers(&self, discovers: bool) {
        let imp = self.imp();
        imp.discovers.set(discovers);
        // The order and the number are of the library itself.
        imp._sort_box.set_visible(!discovers);
        imp._count_label.set_opacity(if discovers { 0.0 } else { 1.0 });
        if let Some(callback) = imp.on_view.borrow().as_ref() {
            callback(discovers);
        }
    }

    /// Gives the library a page of what it suggests, which it opens on.
    /// `callback` hears which of the two is chosen. To call before the
    /// library is shown.
    pub fn connect_view(&self, callback: impl Fn(bool) + 'static) {
        self.imp().discovers.set(true);
        self.imp().on_view.replace(Some(Box::new(callback)));
    }

    /// Chooses the library itself, as when it has nothing to suggest.
    pub fn show_browse(&self) {
        let imp = self.imp();
        let of = imp.of.get();
        let buttons = imp.browse_buttons.borrow().clone();
        if let Some((_, button)) = buttons
            .iter()
            .find(|(kind, _)| *kind == of)
            .or(buttons.first())
        {
            button.set_active(true);
        }
    }

    /// The row to choose with between what the library suggests and what
    /// it is browsed by, taken out of the page to go above both.
    pub fn take_kind_bar(&self) -> gtk::Widget {
        let bar = self.imp()._kind_bar.get();
        if let Some(parent) = bar.parent().and_downcast::<gtk::Box>() {
            parent.remove(&bar);
        }
        bar.upcast()
    }

    /// The user picked something else to browse the library by.
    fn browse_by(&self, of: Option<ItemKind>) {
        let imp = self.imp();
        let Some(section) = imp.section.borrow().clone() else {
            return;
        };
        if imp.of.replace(of) == of {
            return;
        }
        if let Some(user) = Session::current().user_key() {
            store::set_section_view(&user, &section.uuid, of);
        }
        self.open(&section);
    }

    /// Shows a library, by what it was browsed by last time.
    pub fn show_section(&self, section: &LibrarySection) {
        let imp = self.imp();
        if imp
            .section
            .borrow()
            .as_ref()
            .is_some_and(|current| current.uuid == section.uuid)
        {
            return;
        }
        self.set_kinds(section);
        self.open(section);
    }

    /// Shows a library from its start, with the sort order used last time.
    fn open(&self, section: &LibrarySection) {
        let imp = self.imp();
        self.reset(&section.title);
        imp.section.replace(Some(section.clone()));
        imp.playlists.set(false);
        imp.folder.set(None);
        imp._section_controll_box.set_visible(true);
        // Photos are not played one after the other.
        // Nor are all books or all podcasts.
        let followed = section.key.as_str().starts_with("book-") || section.key.as_str().starts_with("podcast-");
        let playable = section.kind != ItemKind::Photo && !followed;
        // An Ister server plays a whole library only in a random order.
        imp._play_button
            .set_visible(playable && super::ister::server().is_none());
        imp._shuffle_button.set_visible(playable);

        let of = imp.of.get();
        imp._section_flow.set_stills(of == Some(ItemKind::Episode));
        let user = Session::current().user_key().unwrap_or_default();
        let name = store::sort_name(&section.uuid, of);
        self.use_sort(store::section_sort(&user, &name));

        let Some(server) = Session::current().server() else {
            return;
        };
        let key = section.key;
        let uuid = section.uuid.clone();
        imp._load_box.set_visible(true);
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                // What a library holds itself is in the order the server
                // keeps, which another device may have changed.
                if of.is_none() {
                    let kept = {
                        let server = server.clone();
                        runtime::run(async move { server.kept_section_sort(&uuid).await }).await
                    };
                    if let Some((sort, direction)) = kept.as_deref().and_then(|kept| kept.split_once(':')) {
                        store::set_section_sort(&user, &name, sort, direction);
                        view.use_sort(Some((sort.to_owned(), direction.to_owned())));
                    }
                }
                let sorts = runtime::run(async move { server.section_sorts(key, of).await }).await;
                match sorts {
                    Ok(sorts) => view.set_sorts(sorts),
                    Err(err) => crate::notify::failure(&crate::messages::load_sorts(), &err),
                }
                view.load_more();
            }
        ));
        imp.task.replace(Some(task));
    }

    /// Takes the order the user had the library in, when there is one.
    fn use_sort(&self, kept: Option<(String, String)>) {
        let imp = self.imp();
        let (sort, direction) = match kept {
            Some((sort, direction)) => (Some(sort), direction),
            None => (None, "desc".to_owned()),
        };
        imp.sort.replace(sort);
        imp.descending.set(direction != "asc");
        self.update_order_image();
    }

    fn set_sorts(&self, sorts: Vec<SortOption>) {
        let imp = self.imp();
        // Without an order of the user it is the first one, as the menu
        // then says.
        if imp.sort.borrow().is_none() {
            if let Some(first) = sorts.first() {
                imp.sort.replace(Some(first.key.clone()));
                imp.descending.set(first.default_direction.as_deref() == Some("desc"));
                self.update_order_image();
            }
        }
        let labels: Vec<String> = sorts.iter().map(sort_label).collect();
        let keys: Vec<String> = sorts.into_iter().map(|sort| sort.key).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        let active = imp
            .sort
            .borrow()
            .as_ref()
            .and_then(|sort| keys.iter().position(|key| key == sort));

        imp.updating_sorts.set(true);
        imp._filter_box
            .set_model(Some(&gtk::StringList::new(&labels)));
        imp._filter_box.set_selected(
            active
                .map(|index| index as u32)
                .unwrap_or(gtk::INVALID_LIST_POSITION),
        );
        imp.updating_sorts.set(false);
        imp.sort_keys.replace(keys);
    }

    fn update_order_image(&self) {
        let imp = self.imp();
        imp._order_image
            .set_icon_name(Some(if imp.descending.get() {
                "view-sort-descending-symbolic"
            } else {
                "view-sort-ascending-symbolic"
            }));
    }

    /// The user picked another sort key or direction: remember and reload.
    fn sort_changed(&self) {
        let imp = self.imp();
        self.update_order_image();
        let Some(section) = imp.section.borrow().clone() else {
            return;
        };
        if let Some(sort) = imp.sort.borrow().as_ref() {
            let direction = if imp.descending.get() { "desc" } else { "asc" };
            if let Some(user) = Session::current().user_key() {
                let name = store::sort_name(&section.uuid, imp.of.get());
                store::set_section_sort(&user, &name, sort, direction);
            }
            // The server keeps it for the other devices of the user.
            if let (None, Some(server)) = (imp.of.get(), Session::current().server()) {
                let (uuid, sort) = (section.uuid.clone(), format!("{sort}:{direction}"));
                glib::spawn_future_local(async move {
                    runtime::run(async move { server.keep_section_sort(&uuid, &sort).await }).await;
                });
            }
        }
        self.reset(&section.title);
        self.load_more();
    }

    /// Loads the next page, if there is one and none is being loaded.
    fn load_more(&self) {
        let imp = self.imp();
        let Some(server) = Session::current().server() else {
            return;
        };
        let (section, folder) = (imp.section.borrow().clone(), imp.folder.get());
        if section.is_none() && folder.is_none() {
            return;
        }
        let offset = imp.offset.get();
        if imp.loading.get() || (offset > 0 && offset >= imp.total.get()) {
            return;
        }
        imp.loading.set(true);
        // What is there stays in view while more of it is fetched.
        imp._load_box.set_visible(offset == 0);
        let sort = self.sort_parameter();
        let of = imp.of.get();

        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let page = runtime::run(async move {
                    match (section, folder) {
                        (Some(section), _) => {
                            server
                                .section_items_of(
                                    section.key,
                                    of,
                                    offset,
                                    PAGE_SIZE,
                                    sort.as_deref(),
                                )
                                .await
                        }
                        (None, Some(folder)) => {
                            server.children_page(folder, offset, PAGE_SIZE).await
                        }
                        (None, None) => unreachable!("checked before the page was requested"),
                    }
                })
                .await;
                let imp = view.imp();
                match page {
                    Ok(page) => {
                        imp.total.set(page.total);
                        // How many there are of what is listed.
                        imp._count_label.set_label(&match imp.section.borrow().as_ref() {
                            Some(section) if page.total > 0 => {
                                count_label(of.unwrap_or(section.kind), page.total)
                            }
                            _ => String::new(),
                        });
                        imp.offset.set(offset + PAGE_SIZE);
                        imp._section_flow.append(page.items);
                        let empty = imp._section_flow.len() == 0;
                        imp._section_flow.set_empty_message(
                            empty.then(crate::messages::library_empty).as_deref(),
                        );
                    }
                    Err(err) => {
                        let retry = glib::clone!(
                            #[weak]
                            view,
                            move || view.load_more()
                        );
                        crate::notify::failure_with_retry(
                            &crate::messages::load_library(),
                            &err,
                            retry,
                        );
                    }
                }
                imp.loading.set(false);
                imp._load_box.set_visible(false);
            }
        ));
        imp.task.replace(Some(task));
    }

    pub fn show_playlists(&self) {
        let imp = self.imp();
        self.reset(&gettext("Playlists"));
        imp.section.replace(None);
        imp._kind_bar.set_visible(false);
        imp.folder.set(None);
        imp.playlists.set(true);
        imp._section_controll_box.set_visible(false);
        let Some(server) = Session::current().server() else {
            return;
        };
        imp._load_box.set_visible(true);
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let playlists = runtime::run(async move { server.playlists().await }).await;
                let imp = view.imp();
                match playlists {
                    Ok(playlists) => {
                        let empty = playlists.is_empty();
                        imp._section_flow.set_items(playlists);
                        imp._section_flow.set_empty_message(
                            empty.then(crate::messages::no_playlists).as_deref(),
                        );
                    }
                    Err(err) => crate::notify::failure(&crate::messages::load_playlists(), &err),
                }
                imp._load_box.set_visible(false);
            }
        ));
        imp.task.replace(Some(task));
    }
}
