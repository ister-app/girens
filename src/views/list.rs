//! A scrolling row, or in grid mode a grid, of cover tiles.

use std::cell::{Cell, RefCell};

use adw::subclass::prelude::*;
use girens_ister::books::Series;
use girens_model::model::{Item, ItemKind};
use adw::prelude::*;
use gtk::{gio, glib, CompositeTemplate};

use super::cover_box::{shape_of, Shape};
use super::CoverBox;

/// The width of a tile, unless the window is too narrow for two of them.
pub const COVER_WIDTH: i32 = 160;

/// How many pictures of films are looked at to tell whether a grid shows
/// posters or frames of videos.
const SAMPLES: u32 = 3;

/// How long the user stays somewhere before what is there is asked for.
const FLY_BY: std::time::Duration = std::time::Duration::from_millis(120);

thread_local! {
    /// Whether the window is narrow: the rows of tiles are lower then.
    static NARROW: Cell<bool> = const { Cell::new(false) };
}

/// Tells the rows of tiles whether the window is narrow; they follow at
/// the next [`List::set_cover_width`].
pub fn set_narrow(narrow: bool) {
    NARROW.set(narrow);
}

thread_local! {
    /// Whether the window is too narrow for a picture beside what is said
    /// of an item, at the top of its page.
    static COMPACT: Cell<bool> = const { Cell::new(false) };
}

pub fn set_compact(compact: bool) {
    COMPACT.set(compact);
}

pub fn is_compact() -> bool {
    COMPACT.get()
}

/// How high the pictures of a row are, for tiles that are `width` wide in a
/// grid: a fifth more, and lower in a narrow window.
pub fn row_height(width: i32) -> i32 {
    if NARROW.get() {
        (width * 6 / 5).min(150)
    } else {
        width * 6 / 5
    }
}

/// What a tile of the list stands for.
enum Entry {
    Item(Box<Item>),
    /// A series of comics, which is no item but looks like one.
    Series(Box<Series>),
    /// An empty tile that keeps the place of an item that is being loaded.
    Placeholder {
        shape: Shape,
        /// Whether the picture is a circle, as that of an artist.
        round: bool,
    },
}

fn entries(items: Vec<Item>) -> Vec<glib::BoxedAnyObject> {
    items
        .into_iter()
        .map(|item| glib::BoxedAnyObject::new(Entry::Item(Box::new(item))))
        .collect()
}

/// `count` empty tiles.
fn places(count: u32, shape: Shape, round: bool) -> Vec<glib::BoxedAnyObject> {
    (0..count)
        .map(|_| glib::BoxedAnyObject::new(Entry::Placeholder { shape, round }))
        .collect()
}

mod imp {
    use super::*;

    #[derive(CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/list.ui")]
    pub struct List {
        #[template_child]
        pub _scrolled_window: TemplateChild<gtk::ScrolledWindow>,
        /// The tiles of a grid: all equally wide.
        pub grid_view: gtk::GridView,
        /// The tiles of a row: each as wide as its picture asks.
        pub list_view: gtk::ListView,
        /// The arrows in the heading of the row, when it has any; see
        /// [`super::List::arrows`].
        pub arrows: RefCell<Option<(gtk::Box, gtk::Button, gtk::Button)>>,
        #[template_child]
        pub _empty_page: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub _previous_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _next_button: TemplateChild<gtk::Button>,
        pub grid_mode: Cell<bool>,
        /// Whether the tiles have the size for a narrow window.
        pub narrow: Cell<bool>,
        /// Whether the tiles are placeholders, see `set_placeholders`.
        pub placeholders: Cell<bool>,
        pub store: gio::ListStore,
        pub cover_width: Cell<i32>,
        /// Whether the films of a grid are pictured by a frame instead of a
        /// poster, as in a library of home videos or music clips; their
        /// tiles are wide then.
        pub wide: Cell<bool>,
        /// How many pictures of films were looked at for that, and how many
        /// of them were wider than tall.
        pub sampled: Cell<(u32, u32)>,
        pub in_show_view: Cell<bool>,
        pub stills: Cell<bool>,
        /// Hears which places are in view, see `connect_wanted`.
        pub on_wanted: RefCell<Option<Box<dyn Fn(u32, u32)>>>,
        /// Whether what is in view is looked at in a moment.
        pub looks: Cell<bool>,
    }

    impl Default for List {
        fn default() -> Self {
            Self {
                _scrolled_window: TemplateChild::default(),
                grid_view: gtk::GridView::builder()
                    .css_classes(["cover-grid"])
                    .max_columns(10)
                    .build(),
                list_view: gtk::ListView::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .css_classes(["cover-row"])
                    .build(),
                arrows: RefCell::default(),
                _empty_page: TemplateChild::default(),
                _previous_button: TemplateChild::default(),
                _next_button: TemplateChild::default(),
                grid_mode: Cell::new(false),
                narrow: Cell::new(NARROW.get()),
                placeholders: Cell::new(false),
                store: gio::ListStore::new::<glib::BoxedAnyObject>(),
                cover_width: Cell::new(COVER_WIDTH),
                wide: Cell::new(false),
                sampled: Cell::new((0, 0)),
                in_show_view: Cell::new(false),
                stills: Cell::new(false),
                on_wanted: RefCell::default(),
                looks: Cell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for List {
        const NAME: &'static str = "list";
        type Type = super::List;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for List {
        fn constructed(&self) {
            self.parent_constructed();
            let list = self.obj();

            let factory = gtk::SignalListItemFactory::new();
            factory.connect_setup(glib::clone!(
                #[weak]
                list,
                move |_, object| {
                    let Some(list_item) = object.downcast_ref::<gtk::ListItem>() else {
                        return;
                    };
                    list_item.set_activatable(false);
                    let cover = CoverBox::new(list.imp().in_show_view.get());
                    cover.connect_picture_loaded(glib::clone!(
                        #[weak]
                        list,
                        move |landscape| list.sample(landscape)
                    ));
                    list_item.set_child(Some(&cover));
                }
            ));
            factory.connect_bind(glib::clone!(
                #[weak]
                list,
                move |_, object| {
                    let Some((cover, entry)) = cover_and_entry(object) else {
                        return;
                    };
                    let width = list.imp().cover_width.get();
                    cover.set_by_height(!list.imp().grid_mode.get());
                    cover.set_in_show_view(list.imp().in_show_view.get());
                    cover.set_stills(list.imp().stills.get());
                    let entry = entry.borrow::<Entry>();
                    match &*entry {
                        Entry::Item(item) => cover.set_item(item, width, list.imp().wide.get()),
                        Entry::Series(series) => cover.set_series(series, width),
                        Entry::Placeholder { shape, round } => {
                            cover.set_placeholder(width, *shape, *round, list.imp().wide.get());
                        }
                    }
                }
            ));
            factory.connect_unbind(|_, object| {
                if let Some((cover, _)) = cover_and_entry(object) {
                    cover.unbind();
                }
            });

            self.grid_view.set_factory(Some(&factory));
            self.list_view.set_factory(Some(&factory));
            // A row until it is told to be a grid: only the one on show
            // has the items.
            self.list_view
                .set_model(Some(&gtk::NoSelection::new(Some(self.store.clone()))));
            self._scrolled_window.set_child(Some(&self.list_view));

            // Buttons to page through a row; they show when there is more in
            // their direction.
            let adjustment = self._scrolled_window.hadjustment();
            for signal in ["changed", "value-changed"] {
                adjustment.connect_local(
                    signal,
                    false,
                    glib::clone!(
                        #[weak]
                        list,
                        #[upgrade_or]
                        None,
                        move |_| {
                            list.update_paging_buttons();
                            None
                        }
                    ),
                );
            }
            for (button, direction) in [(&self._previous_button, -1.0), (&self._next_button, 1.0)] {
                button.connect_clicked(glib::clone!(
                    #[weak]
                    list,
                    move |_| list.page(direction)
                ));
            }

            // Places that come in view ask for what is on them.
            let adjustment = self._scrolled_window.vadjustment();
            adjustment.connect_changed(glib::clone!(
                #[weak]
                list,
                move |_| list.look_soon()
            ));
            adjustment.connect_value_changed(glib::clone!(
                #[weak]
                list,
                move |_| list.look_soon()
            ));
        }
    }

    impl WidgetImpl for List {}
    impl BinImpl for List {}

    fn cover_and_entry(object: &glib::Object) -> Option<(CoverBox, glib::BoxedAnyObject)> {
        let list_item = object.downcast_ref::<gtk::ListItem>()?;
        Some((
            list_item.child().and_downcast::<CoverBox>()?,
            list_item.item().and_downcast::<glib::BoxedAnyObject>()?,
        ))
    }
}

glib::wrapper! {
    pub struct List(ObjectSubclass<imp::List>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for List {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl List {
    /// Takes note of the picture of a film: after a few of them a grid
    /// knows whether it shows posters or frames.
    fn sample(&self, landscape: bool) {
        let imp = self.imp();
        let (seen, wide) = imp.sampled.get();
        if !imp.grid_mode.get() || seen >= SAMPLES {
            return;
        }
        let (seen, wide) = (seen + 1, wide + u32::from(landscape));
        imp.sampled.set((seen, wide));
        if seen == SAMPLES.min(imp.store.n_items()) && wide * 2 > seen {
            imp.wide.set(true);
            self.resize_tiles();
        }
    }

    /// Gives the tiles in view the size that is now wanted. They are told
    /// so themselves: the grid does not bind a tile again for an item it
    /// already shows.
    fn resize_tiles(&self) {
        let imp = self.imp();
        let (width, wide) = (imp.cover_width.get(), imp.wide.get());
        let mut cell = if imp.grid_mode.get() {
            imp.grid_view.first_child()
        } else {
            imp.list_view.first_child()
        };
        while let Some(widget) = cell {
            if let Some(cover) = widget.first_child().and_downcast_ref::<CoverBox>() {
                cover.resize(width, wide);
            }
            cell = widget.next_sibling();
        }
    }

    /// Forgets what was learnt about the pictures of other items.
    fn start_over(&self) {
        let imp = self.imp();
        imp.wide.set(false);
        imp.sampled.set((0, 0));
    }

    pub fn set_items(&self, items: Vec<Item>) {
        let imp = self.imp();
        self.start_over();
        imp.placeholders.set(false);
        imp.store.splice(0, imp.store.n_items(), &entries(items));
    }

    /// Brings the tile of the item with this rating key into view.
    pub fn scroll_to_item(&self, rating_key: girens_model::ItemId) {
        let imp = self.imp();
        let position = (0..imp.store.n_items()).find(|position| {
            imp.store
                .item(*position)
                .and_downcast::<glib::BoxedAnyObject>()
                .is_some_and(|object| {
                    matches!(&*object.borrow::<Entry>(),
                        Entry::Item(shown) if shown.rating_key == rating_key)
                })
        });
        if let Some(position) = position {
            if imp.grid_mode.get() {
                imp.grid_view
                    .scroll_to(position, gtk::ListScrollFlags::NONE, None);
            } else {
                imp.list_view
                    .scroll_to(position, gtk::ListScrollFlags::NONE, None);
            }
        }
    }

    /// Makes the grid `total` places long: what is there stays, and empty
    /// tiles that look like `like` keep the other places.
    pub fn set_places(&self, total: u32, like: Option<&Item>) {
        let store = &self.imp().store;
        let held = store.n_items();
        if total < held {
            store.splice(total, held - total, &[] as &[glib::BoxedAnyObject]);
        } else if total > held {
            let shape = like.map_or(Shape::Poster, |item| shape_of(item, self.imp().stills.get()));
            let round = like.is_some_and(|item| item.kind == ItemKind::Artist);
            store.splice(held, 0, &places(total - held, shape, round));
        }
        self.look_soon();
    }

    /// Puts `items` on their places, from position `offset` on.
    pub fn fill(&self, offset: u32, items: Vec<Item>) {
        self.put(offset, &entries(items));
    }

    /// Like [`Self::fill`], with series of comics.
    pub fn fill_series(&self, offset: u32, series: Vec<Series>) {
        let made: Vec<glib::BoxedAnyObject> = series
            .into_iter()
            .map(|series| glib::BoxedAnyObject::new(Entry::Series(Box::new(series))))
            .collect();
        self.put(offset, &made);
    }

    fn put(&self, offset: u32, made: &[glib::BoxedAnyObject]) {
        let store = &self.imp().store;
        let offset = offset.min(store.n_items());
        let there = (store.n_items() - offset).min(made.len() as u32);
        store.splice(offset, there, made);
    }

    /// Hears the first and the last place in view, and a screen around
    /// them, when the user came to rest there or scrolls slowly.
    pub fn connect_wanted(&self, callback: impl Fn(u32, u32) + 'static) {
        self.imp().on_wanted.replace(Some(Box::new(callback)));
    }

    /// Looks in a moment at what is in view, so that places which only fly
    /// by are not asked for.
    fn look_soon(&self) {
        let imp = self.imp();
        if imp.on_wanted.borrow().is_none() || imp.looks.replace(true) {
            return;
        }
        let from = imp._scrolled_window.vadjustment().value();
        glib::timeout_add_local_once(
            FLY_BY,
            glib::clone!(
                #[weak(rename_to = list)]
                self,
                move || {
                    let imp = list.imp();
                    imp.looks.set(false);
                    let adjustment = imp._scrolled_window.vadjustment();
                    if (adjustment.value() - from).abs() > adjustment.page_size() {
                        list.look_soon();
                    } else {
                        list.look();
                    }
                }
            ),
        );
    }

    fn look(&self) {
        let imp = self.imp();
        let adjustment = imp._scrolled_window.vadjustment();
        let (upper, page) = (adjustment.upper(), adjustment.page_size());
        let places = imp.store.n_items();
        if places == 0 || upper <= 0.0 || page <= 1.0 {
            return;
        }
        let at = |position: f64| {
            let place = position / upper * f64::from(places);
            place.clamp(0.0, f64::from(places - 1)) as u32
        };
        let (first, last) = (at(adjustment.value() - page), at(adjustment.value() + 2.0 * page));
        if let Some(callback) = imp.on_wanted.borrow().as_ref() {
            callback(first, last);
        }
    }

    /// Shows `count` empty tiles with a picture of `shape`, so that the
    /// list already takes its place while its items are loaded.
    pub fn set_placeholders(&self, count: usize, shape: Shape) {
        self.set_bones(count, shape, false);
    }

    /// Like [`Self::set_placeholders`], with circles when `round`.
    pub fn set_bones(&self, count: usize, shape: Shape, round: bool) {
        let imp = self.imp();
        self.start_over();
        imp.placeholders.set(true);
        imp._empty_page.set_visible(false);
        imp.store
            .splice(0, imp.store.n_items(), &places(count as u32, shape, round));
        self.update_paging_buttons();
    }

    pub fn clear(&self) {
        self.start_over();
        self.imp().placeholders.set(false);
        self.imp().store.remove_all();
    }

    /// Says `message` where the tiles would be; `None` removes it.
    pub fn set_empty_message(&self, message: Option<&str>) {
        let imp = self.imp();
        imp._empty_page.set_visible(message.is_some());
        if let Some(message) = message {
            imp._empty_page.set_title(message);
        }
    }

    fn update_paging_buttons(&self) {
        let imp = self.imp();
        let adjustment = imp._scrolled_window.hadjustment();
        let scrollable = !imp.grid_mode.get()
            && !imp.placeholders.get()
            && adjustment.upper() > adjustment.page_size() + 1.0;
        let back = scrollable && adjustment.value() > adjustment.lower() + 1.0;
        let on =
            scrollable && adjustment.value() + adjustment.page_size() < adjustment.upper() - 1.0;
        // With arrows in the heading, those over the row stay away.
        if let Some((arrows, previous, next)) = imp.arrows.borrow().as_ref() {
            arrows.set_visible(scrollable);
            previous.set_sensitive(back);
            next.set_sensitive(on);
            imp._previous_button.set_visible(false);
            imp._next_button.set_visible(false);
            return;
        }
        imp._previous_button.set_visible(back);
        imp._next_button.set_visible(on);
    }

    /// Scrolls a row most of a page back (`-1.0`) or on (`1.0`).
    fn page(&self, direction: f64) {
        let adjustment = self.imp()._scrolled_window.hadjustment();
        let to = (adjustment.value() + adjustment.page_size() * 0.85 * direction)
            .clamp(adjustment.lower(), adjustment.upper() - adjustment.page_size());
        let animation = adw::TimedAnimation::new(
            self,
            adjustment.value(),
            to,
            250,
            adw::PropertyAnimationTarget::new(&adjustment, "value"),
        );
        animation.set_easing(adw::Easing::EaseOutCubic);
        animation.play();
    }

    /// The arrows to page through the row with, for in its heading: there
    /// while the row has more than fits. The arrows over the row itself
    /// are no longer shown.
    pub fn arrows(&self) -> gtk::Box {
        use crate::i18n::gettext;
        let arrows = gtk::Box::builder()
            .css_classes(["shelf-arrows"])
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        let button = |icon: &str, tooltip: String, direction: f64| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .css_classes(["flat", "circular"])
                .build();
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = list)]
                self,
                move |_| list.page(direction)
            ));
            arrows.append(&button);
            button
        };
        let previous = button("go-previous-symbolic", gettext("Previous"), -1.0);
        let next = button("go-next-symbolic", gettext("Next"), 1.0);
        self.imp()
            .arrows
            .replace(Some((arrows.clone(), previous, next)));
        self.update_paging_buttons();
        arrows
    }

    pub fn len(&self) -> u32 {
        self.imp().store.n_items()
    }

    /// Changes the width of the tiles, for narrow windows.
    pub fn set_cover_width(&self, width: i32) {
        let imp = self.imp();
        let narrow = NARROW.get();
        if imp.cover_width.replace(width) != width || imp.narrow.replace(narrow) != narrow {
            self.resize_tiles();
        }
    }

    /// Replaces the item with the same rating key, if it is in the list.
    pub fn update_item(&self, item: &Item) {
        let store = &self.imp().store;
        for position in 0..store.n_items() {
            let found = store
                .item(position)
                .and_downcast::<glib::BoxedAnyObject>()
                .is_some_and(|object| {
                    matches!(&*object.borrow::<Entry>(),
                        Entry::Item(shown) if shown.rating_key == item.rating_key)
                });
            if found {
                store.splice(position, 1, &entries(vec![item.clone()]));
            }
        }
    }

    /// Switches from one horizontal row to a vertically scrolling grid.
    pub fn set_grid_mode(&self) {
        let imp = self.imp();
        imp.grid_mode.set(true);
        imp._previous_button.set_visible(false);
        imp._next_button.set_visible(false);
        imp.list_view.set_model(gtk::SelectionModel::NONE);
        imp.grid_view
            .set_model(Some(&gtk::NoSelection::new(Some(imp.store.clone()))));
        imp._scrolled_window.set_child(Some(&imp.grid_view));
        imp._scrolled_window
            .set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        imp._scrolled_window.set_vexpand(true);
    }

    /// Among the episodes of one season, tiles present an episode by its
    /// own name and picture. Applies to the items set from now on.
    pub fn set_in_show_view(&self, in_show_view: bool) {
        self.imp().in_show_view.set(in_show_view);
    }

    /// Among many episodes of the same shows, tiles present an episode by
    /// its own picture, under the name of its show. Applies to the items
    /// set from now on.
    pub fn set_stills(&self, stills: bool) {
        self.imp().stills.set(stills);
    }
}

/// The heading over a row of tiles: its name, which leads on when `action`
/// says where to, and at the end the arrows to page through `list` with.
pub fn shelf_heading(title: &str, action: Option<(&str, glib::Variant)>, list: &List) -> gtk::Box {
    let heading = gtk::Box::builder()
        .margin_top(18)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(2)
        .build();
    let label = gtk::Label::builder()
        .label(title)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .build();
    match action {
        Some((name, target)) => {
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            content.append(&label);
            content.append(&gtk::Image::from_icon_name("go-next-symbolic"));
            let button = gtk::Button::builder()
                .child(&content)
                .css_classes(["flat", "row-heading"])
                .tooltip_text(crate::messages::show_all())
                .action_name(name)
                .action_target(&target)
                .build();
            // The name stands where that of a row that leads nowhere does.
            heading.set_margin_start(4);
            heading.append(&button);
        }
        None => {
            label.add_css_class("row-heading");
            label.set_margin_top(4);
            label.set_margin_bottom(4);
            heading.append(&label);
        }
    }
    let spacer = gtk::Box::builder().hexpand(true).build();
    heading.append(&spacer);
    heading.append(&list.arrows());
    heading
}
