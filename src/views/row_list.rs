//! Pages that are one virtualised list of different kinds of rows: a header
//! with details first, then episodes or tracks. Only the rows in view exist
//! as widgets, however long the list is.

use gtk::prelude::*;
use gtk::{gio, glib};

/// Name given to widgets that exist once and move between rows, such as a
/// page header; they are released when their row scrolls out of view.
const SHARED: &str = "girens-shared-row";

/// What a row shows and whether clicking it does something.
pub struct RowWidget {
    pub widget: gtk::Widget,
    pub activatable: bool,
}

impl RowWidget {
    pub fn inert(widget: &impl IsA<gtk::Widget>) -> Self {
        Self {
            widget: widget.clone().upcast(),
            activatable: false,
        }
    }

    /// A widget that exists only once, like the header of a page.
    pub fn shared(widget: &impl IsA<gtk::Widget>) -> Self {
        widget.set_widget_name(SHARED);
        Self::inert(widget)
    }

    pub fn activatable(widget: &impl IsA<gtk::Widget>) -> Self {
        Self {
            widget: widget.clone().upcast(),
            activatable: true,
        }
    }
}

/// Connects `list` to a new store of rows of type `R`. `build` makes the
/// widget of a row when it scrolls into view; it is handed the widget the
/// list item showed before, to reuse when it is of the right kind.
/// `activate` handles a click on an activatable row.
pub fn setup<R: 'static>(
    list: &gtk::ListView,
    build: impl Fn(&R, Option<gtk::Widget>) -> RowWidget + 'static,
    activate: impl Fn(&R) + 'static,
) -> gio::ListStore {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();

    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, object| {
        let Some(list_item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(row) = list_item.item().and_downcast::<glib::BoxedAnyObject>() else {
            return;
        };
        let previous = list_item.child();
        let built = build(&row.borrow::<R>(), previous.clone());
        list_item.set_activatable(built.activatable);
        list_item.set_selectable(false);
        if previous.as_ref() != Some(&built.widget) {
            list_item.set_child(Some(&built.widget));
        }
    });
    factory.connect_unbind(|_, object| {
        let Some(list_item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        // Ordinary rows keep their widget for the next item; a shared widget
        // has to be free to appear in another list item.
        let shared = list_item
            .child()
            .is_some_and(|child| child.widget_name() == SHARED);
        if shared {
            list_item.set_child(gtk::Widget::NONE);
        }
    });
    list.set_factory(Some(&factory));
    list.set_model(Some(&gtk::NoSelection::new(Some(store.clone()))));

    list.connect_activate(glib::clone!(
        #[weak]
        store,
        move |_, position| {
            if let Some(row) = store.item(position).and_downcast::<glib::BoxedAnyObject>() {
                activate(&row.borrow::<R>());
            }
        }
    ));
    store
}

/// Replaces everything after the first `keep` rows of `store`.
pub fn replace_from<R: 'static>(store: &gio::ListStore, keep: u32, rows: Vec<R>) {
    let objects: Vec<glib::BoxedAnyObject> =
        rows.into_iter().map(glib::BoxedAnyObject::new).collect();
    let keep = keep.min(store.n_items());
    store.splice(keep, store.n_items() - keep, &objects);
}

/// Starts a page over: `first` stays the first row and `rest` follows it.
///
/// A first row that is already there is left alone. Its widget is shared
/// (see [`RowWidget::shared`]), and a new row would ask for that widget
/// while the old row still holds it, which leaves the page without it.
pub fn restart<R: 'static>(list: &gtk::ListView, store: &gio::ListStore, first: R, rest: Vec<R>) {
    if store.n_items() == 0 {
        store.append(&glib::BoxedAnyObject::new(first));
    }
    replace_from(store, 1, rest);
    list.scroll_to(0, gtk::ListScrollFlags::NONE, None);
}

/// How long the user stays somewhere before what is there is asked for.
const FLY_BY: std::time::Duration = std::time::Duration::from_millis(120);

/// What the name of a widget starts with that keeps the place of something
/// that is not there yet; what follows says which place it is.
const PLACE: &str = "place-";

/// Marks `row` as the empty place `number`, or with `None` as one that has
/// what belongs there. See [`connect_places`].
pub fn mark_place(row: &impl IsA<gtk::Widget>, number: Option<u32>) {
    match number {
        Some(number) => row.set_widget_name(&format!("{PLACE}{number}")),
        None => row.set_widget_name(""),
    }
}

/// An empty line that keeps the place `number` of a track.
pub fn place_row(number: u32) -> RowWidget {
    let bone = |width: i32, height: i32| {
        gtk::Box::builder()
            .css_classes(["bone"])
            .width_request(width)
            .height_request(height)
            .valign(gtk::Align::Center)
            .build()
    };
    let row = gtk::Box::builder()
        .height_request(44)
        .spacing(10)
        .margin_start(4)
        .margin_end(4)
        .build();
    let index = bone(18, 14);
    index.set_margin_start(12);
    row.append(&index);
    row.append(&bone(36, 36));
    // Not all names are equally long.
    row.append(&bone(140 + (number * 53 % 160) as i32, 14));
    row.append(&gtk::Box::builder().hexpand(true).build());
    let time = bone(32, 12);
    time.set_margin_end(6);
    row.append(&time);
    mark_place(&row, Some(number));
    RowWidget::inert(&row)
}

/// Tells `wanted` the empty places of `list` (see [`mark_place`]) that are
/// in view or within a screen of it, when the user came to rest there or
/// scrolls slowly.
pub fn connect_places(scrolled: &gtk::ScrolledWindow, list: &gtk::ListView, wanted: impl Fn(Vec<u32>) + 'static) {
    use std::cell::Cell;
    use std::rc::Rc;

    let looks = Rc::new(Cell::new(false));
    let wanted = Rc::new(wanted);
    let look_soon = glib::clone!(
        #[weak]
        scrolled,
        #[weak]
        list,
        move || look_at_places(&scrolled, &list, &looks, &wanted)
    );
    let adjustment = scrolled.vadjustment();
    adjustment.connect_value_changed(glib::clone!(
        #[strong]
        look_soon,
        move |_| look_soon()
    ));
    adjustment.connect_changed(glib::clone!(
        #[strong]
        look_soon,
        move |_| look_soon()
    ));
    if let Some(model) = list.model() {
        model.connect_items_changed(move |_, _, _, _| look_soon());
    }
}

fn look_at_places(
    scrolled: &gtk::ScrolledWindow,
    list: &gtk::ListView,
    looks: &std::rc::Rc<std::cell::Cell<bool>>,
    wanted: &std::rc::Rc<impl Fn(Vec<u32>) + 'static>,
) {
    if looks.replace(true) {
        return;
    }
    let from = scrolled.vadjustment().value();
    glib::timeout_add_local_once(
        FLY_BY,
        glib::clone!(
            #[weak]
            scrolled,
            #[weak]
            list,
            #[strong]
            looks,
            #[strong]
            wanted,
            move || {
                looks.set(false);
                let adjustment = scrolled.vadjustment();
                let page = adjustment.page_size();
                if (adjustment.value() - from).abs() > page {
                    // Still on its way: what flies by is not asked for.
                    look_at_places(&scrolled, &list, &looks, &wanted);
                    return;
                }
                let mut places = Vec::new();
                let mut cell = list.first_child();
                while let Some(widget) = cell {
                    let place = widget
                        .first_child()
                        .and_then(|row| row.widget_name().strip_prefix(PLACE)?.parse().ok());
                    if let (Some(place), Some(bounds)) = (place, widget.compute_bounds(&scrolled)) {
                        let (top, bottom) = (f64::from(bounds.y()), f64::from(bounds.y() + bounds.height()));
                        if widget.is_mapped() && bottom > -page && top < 2.0 * page {
                            places.push(place);
                        }
                    }
                    cell = widget.next_sibling();
                }
                if !places.is_empty() {
                    wanted(places);
                }
            }
        ),
    );
}

/// A row that shows that more is being loaded.
pub fn loading_row() -> RowWidget {
    let spinner = adw::Spinner::builder()
        .halign(gtk::Align::Center)
        .margin_top(24)
        .margin_bottom(24)
        .width_request(32)
        .height_request(32)
        .build();
    RowWidget::inert(&spinner)
}

/// Keeps a page where it is when something in one of `rows` takes the
/// keyboard, as when a menu opens on it. Each is one row of the list in
/// `scrolled`, and a list scrolls to the row that takes the keyboard: of a
/// row that is higher than the window that is its edge, far from what the
/// user was looking at.
pub fn stay_on_focus(scrolled: &gtk::ScrolledWindow, rows: &[&gtk::Widget]) {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    let adjustment = scrolled.vadjustment();
    // Where the page was before it last moved, where it is, and when it moved.
    let moved = Rc::new(Cell::new((0.0_f64, 0.0_f64, Instant::now())));
    // Where the page has to stay, and until when: set as the keyboard goes
    // to the header, for the list may move the page only after that.
    let held: Rc<Cell<Option<(f64, Instant)>>> = Rc::default();
    adjustment.connect_value_changed(glib::clone!(
        #[strong]
        moved,
        #[strong]
        held,
        move |adjustment| {
            if let Some((place, until)) = held.get() {
                if Instant::now() < until && (adjustment.value() - place).abs() > 0.5 {
                    adjustment.set_value(place);
                    return;
                }
            }
            let (_, was, _) = moved.get();
            moved.set((was, adjustment.value(), Instant::now()));
        }
    ));
    let watching: Rc<RefCell<Option<(gtk::Root, glib::SignalHandlerId)>>> = Rc::default();
    let rows: Vec<glib::WeakRef<gtk::Widget>> = rows.iter().map(|row| row.downgrade()).collect();
    scrolled.connect_realize(glib::clone!(
        #[strong]
        watching,
        #[weak]
        adjustment,
        move |scrolled| {
            let Some(root) = scrolled.root() else {
                return;
            };
            let scrolled = scrolled.clone();
            let rows = rows.clone();
            let moved = moved.clone();
            let held = held.clone();
            let handler = root.connect_notify_local(Some("focus-widget"), move |root, _| {
                let Some(focus) = root.focus() else {
                    return;
                };
                // The list moved the page in the same breath as the
                // keyboard went to the row: that was not the user.
                if !rows.iter().filter_map(|row| row.upgrade()).any(|row| focus.is_ancestor(&row)) {
                    return;
                }
                let (before, now, when) = moved.get();
                let just_now = when.elapsed() < Duration::from_millis(30);
                let place = if just_now && (before - now).abs() > 0.5 { before } else { adjustment.value() };
                // What took the keyboard has to be in view all the same,
                // as when the user walks the page with the tab key.
                let place = match focus.compute_bounds(&scrolled) {
                    Some(bounds) => {
                        // The page is still laid out as it was before the
                        // list moved it: measured from there.
                        let top = f64::from(bounds.y()) + place;
                        let bottom = top + f64::from(bounds.height());
                        let page = adjustment.page_size();
                        if top < place {
                            (top - 12.0).max(adjustment.lower())
                        } else if bottom > place + page {
                            (bottom + 12.0 - page).min(adjustment.upper() - page)
                        } else {
                            place
                        }
                    }
                    None => place,
                };
                held.set(Some((place, Instant::now() + Duration::from_millis(60))));
                adjustment.set_value(place);
            });
            if let Some((root, handler)) = watching.replace(Some((root, handler))) {
                root.disconnect(handler);
            }
        }
    ));
    scrolled.connect_unrealize(move |_| {
        if let Some((root, handler)) = watching.take() {
            root.disconnect(handler);
        }
    });
}
