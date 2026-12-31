//! The photos of an Ister server: the timeline by month, albums, folders
//! and places, the trash, sending photos to the server, and the viewer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use girens_core::backend::Server;
use girens_core::covers;
use girens_ister::photos::{Album, Config, Filter, Photo, PhotoKind, Picture, Scope};
use girens_ister::IsterServer;
use gtk::{gdk, gio, glib};

use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::session::Session;
use crate::runtime;

use super::zoom_picture::{Orientation, ZoomPicture};

/// The side of a tile of the grid, in pixels.
const TILE: i32 = 150;
/// How many pictures are fetched at the same time.
static FETCHING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);

/// Something of the photos to go to, for the window to open.
#[derive(Debug, Clone)]
pub enum Open {
    /// The photos a filter leaves, under a name; `album` when they are
    /// those of an album.
    Set {
        title: String,
        filter: Filter,
        album: Option<Album>,
    },
    /// One photo of a row of them, to leaf through.
    One {
        photos: Rc<Vec<Photo>>,
        index: usize,
        context: Context,
    },
}

/// Where a photo is looked at from, which decides what can be done with it.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The album it is seen in.
    pub album: Option<Album>,
    pub trash: bool,
}

thread_local! {
    /// What a tile asked the window to open.
    static OPENING: RefCell<Option<Open>> = const { RefCell::new(None) };
    /// What shows photos and is to ask again when they changed; each says
    /// whether it is still there.
    static WATCHERS: RefCell<Vec<Box<dyn Fn() -> bool>>> = const { RefCell::new(Vec::new()) };
    /// What the server said about its photos.
    static CONFIG: RefCell<Config> = RefCell::new(Config::default());
}

/// What a tile asked to open; the window takes it when told to.
pub fn take_open() -> Option<Open> {
    OPENING.take()
}

fn open(widget: &impl IsA<gtk::Widget>, what: Open) {
    OPENING.set(Some(what));
    let _ = widget.activate_action("win.open-photos", None);
}

/// Tells everything that shows photos that they changed.
pub fn changed() {
    let watchers = WATCHERS.take();
    let alive: Vec<_> = watchers.into_iter().filter(|watcher| watcher()).collect();
    WATCHERS.with_borrow_mut(|watchers| watchers.extend(alive));
}

fn watch(watcher: impl Fn() -> bool + 'static) {
    WATCHERS.with_borrow_mut(|watchers| watchers.push(Box::new(watcher)));
}

/// Asks the server whether it has photos; `None` when it has none, or is
/// not an Ister server.
pub async fn config() -> Option<Config> {
    let server = super::ister::server()?;
    let config = runtime::run(async move { server.photo_config().await }).await.ok()?;
    CONFIG.set(config.clone());
    config.available.then_some(config)
}

fn can_upload() -> bool {
    CONFIG.with_borrow(|config| config.upload_node_url.is_some())
}

fn servers() -> Option<(IsterServer, Server)> {
    Some((super::ister::server()?, Session::current().server()?))
}

/// How much larger than it is a picture may be shown before a sharper one
/// is fetched.
const STRETCH: f64 = 1.1;

/// The picture of a photo to fetch next for a viewer that has one of `have`
/// pixels wide and shows it over `wanted`; `None` when what it has will do.
/// `asked` is the width it asked for last: a server that gave less has no
/// larger one but the photo itself, which is also what someone who looks
/// closer is after. That one is megabytes, so it is only fetched then.
fn sharper(have: f64, asked: u32, wanted: f64, zoomed: bool) -> Option<Picture> {
    if have <= 0.0 {
        // The server made no small ones.
        return Some(Picture::Full);
    }
    if wanted <= have * STRETCH {
        return None;
    }
    let wanted = wanted.ceil() as u32;
    let largest = covers::fitting(u32::MAX, 1).0;
    let kept = f64::from(wanted) <= f64::from(largest) * STRETCH;
    Some(if zoomed || have < f64::from(asked) || !kept {
        Picture::Full
    } else {
        Picture::Thumb(wanted)
    })
}

/// A picture of a photo, fetched when it is not kept yet.
async fn picture(photo: &Photo, picture: Picture) -> Option<gdk::Texture> {
    turned_picture(photo, picture).await.map(|(texture, _)| texture)
}

/// Like [`picture`], with how it is to be turned: the photo itself is as
/// the camera held it, the smaller ones the server makes are upright.
async fn turned_picture(photo: &Photo, picture: Picture) -> Option<(gdk::Texture, Orientation)> {
    let (ister, general) = servers()?;
    let file = covers::photo_target(&general, &photo.id, &picture.name());
    let url = ister.photo_url(&photo.node_url, &photo.id, picture);
    let target = file.clone();
    let fetched = runtime::run(async move {
        let _turn = FETCHING.acquire().await;
        covers::fetch_url(url, &target).await
    })
    .await;
    if let Err(err) = fetched {
        log::warn!("Could not download a photo: {err}");
        return None;
    }
    gio::spawn_blocking(move || {
        use std::io::Read;
        let mut orientation = Orientation::default();
        if picture == Picture::Full {
            let mut start = Vec::new();
            // What a camera notes comes first in the file.
            std::fs::File::open(&file).ok()?.take(256 * 1024).read_to_end(&mut start).ok()?;
            orientation = Orientation::of_jpeg(&start);
        }
        Some((gdk::Texture::from_filename(file).ok()?, orientation))
    })
    .await
    .ok()
    .flatten()
}

/// `May 2024` for `2024-05`.
fn month_name(month: &str) -> String {
    let named = month.split_once('-').and_then(|(year, month)| {
        let time = glib::DateTime::from_local(year.parse().ok()?, month.parse().ok()?, 1, 0, 0, 0.0)
            .ok()?;
        time.format("%B %Y").ok()
    });
    named.map(|name| name.to_string()).unwrap_or_else(|| month.to_owned())
}

/// The moment a photo was taken, in words.
fn moment(taken_at: &str) -> String {
    glib::DateTime::from_iso8601(taken_at, Some(&glib::TimeZone::utc()))
        .ok()
        .and_then(|time| time.format("%e %B %Y, %H:%M").ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_else(|| taken_at.to_owned())
}

/// `1:05` for a video of 65 seconds.
fn length(milliseconds: f64) -> String {
    let seconds = (milliseconds / 1000.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn spinner() -> adw::Spinner {
    adw::Spinner::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .width_request(32)
        .height_request(32)
        .build()
}

/// A month of the timeline: how many photos it holds, and once they were
/// asked for, the photos.
struct Month {
    name: String,
    count: usize,
    photos: Option<Vec<Photo>>,
    asked: bool,
}

impl Month {
    /// How many rows it takes, with that of its name.
    fn rows(&self, columns: usize) -> usize {
        1 + self.count.div_ceil(columns)
    }
}

/// A row of the timeline.
enum Row {
    /// The name of a month, over its photos.
    Month(usize),
    /// Photos of a month next to each other: which month, where in it the
    /// first is, and how many there are.
    Photos(usize, usize, usize),
}

/// The rows that show the month at `index`, `columns` photos next to each
/// other.
fn rows(month: &Month, index: usize, columns: usize) -> Vec<Row> {
    let photos = (0..month.count)
        .step_by(columns)
        .map(|at| Row::Photos(index, at, columns.min(month.count - at)));
    std::iter::once(Row::Month(index)).chain(photos).collect()
}

fn boxed(rows: Vec<Row>) -> Vec<glib::BoxedAnyObject> {
    rows.into_iter().map(glib::BoxedAnyObject::new).collect()
}

/// The photos that are there, and which of them is the one at `at` in the
/// month at `index`.
fn photos_around(months: &[Month], index: usize, at: usize) -> (Vec<Photo>, usize) {
    let mut found = Vec::new();
    let mut place = 0;
    for (number, month) in months.iter().enumerate() {
        if number == index {
            place = found.len() + at;
        }
        found.extend(month.photos.iter().flatten().cloned());
    }
    (found, place)
}

/// The place of a photo that is not there yet.
fn empty_tile() -> gtk::Box {
    gtk::Box::builder()
        .height_request(TILE)
        .hexpand(true)
        .css_classes(["bone"])
        .build()
}

/// The tile of a photo in the timeline.
fn photo_tile(photo: &Photo) -> gtk::Button {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .build();
    let frame = gtk::Box::builder().height_request(TILE).build();
    let tile = gtk::Overlay::builder()
        .child(&frame)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["photo-tile", "tile-empty"])
        .build();
    tile.add_overlay(&picture);
    let length = match (photo.kind, photo.duration_ms) {
        (PhotoKind::Video, Some(duration)) => Some(length(duration)),
        (PhotoKind::Video, None) => Some("▶".to_owned()),
        _ => None,
    };
    if let Some(length) = length {
        let badge = gtk::Label::builder()
            .label(length)
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .margin_end(6)
            .margin_bottom(6)
            .css_classes(["osd", "photo-badge", "caption", "numeric"])
            .build();
        tile.add_overlay(&badge);
    }
    if photo.favorite {
        let star = gtk::Image::builder()
            .icon_name("starred-symbolic")
            .halign(gtk::Align::Start)
            .valign(gtk::Align::End)
            .margin_start(6)
            .margin_bottom(6)
            .css_classes(["osd", "photo-badge"])
            .build();
        tile.add_overlay(&star);
    }
    if photo.has_preview {
        let photo = photo.clone();
        glib::spawn_future_local(glib::clone!(
            #[weak]
            picture,
            async move {
                if let Some(texture) = self::picture(&photo, Picture::Thumb(TILE as u32 * 2)).await {
                    picture.set_paintable(Some(&texture));
                }
            }
        ));
    }
    gtk::Button::builder()
        .child(&tile)
        .hexpand(true)
        .css_classes(["flat", "photo-button"])
        .build()
}

/// What is done with the photos that are selected.
#[derive(Clone, Copy)]
enum Chosen {
    Cancel,
    Favorite,
    Album,
    /// Out of the album they are seen in.
    Remove,
    Trash,
    Restore,
    Purge,
}

/// Whether a click selects from the start; for a test, which has no keys.
fn always_selects() -> bool {
    cfg!(debug_assertions) && std::env::var_os("GIRENS_DEBUG_PHOTO_SELECT").is_some()
}

/// Asks whether the photos are to go for good, and has them go.
fn ask_purge(parent: &impl IsA<gtk::Widget>, ids: Vec<String>) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Delete These Photos for Good?"))
        .body(gettext("They cannot be brought back."))
        .build();
    dialog.add_response("cancel", &gettext("_Cancel"));
    dialog.add_response("delete", &gettext("_Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("delete"), move |_, _| {
        let Some(server) = super::ister::server() else {
            return;
        };
        let ids = ids.clone();
        glib::spawn_future_local(async move {
            let done = runtime::run(async move { server.purge_photos(Some(&ids)).await }).await;
            if let Err(err) = done {
                crate::notify::failure(&crate::messages::change_photos(), &err);
            }
            changed();
        });
    });
    dialog.present(Some(parent));
}

/// The photos a filter leaves, by month, as a list that only makes the
/// rows in view.
pub fn grid(filter: Filter, context: Context) -> gtk::Widget {
    let months: Rc<RefCell<Vec<Month>>> = Rc::default();
    let columns = Rc::new(Cell::new(6usize));
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    // The photos that are selected, to do something with all of them: with
    // the Ctrl key, the other mouse button or a long press, and from then
    // on with a plain click.
    let chosen: Rc<RefCell<std::collections::BTreeSet<String>>> = Rc::default();
    let bar = gtk::ActionBar::builder().revealed(false).build();
    let count = gtk::Label::builder().css_classes(["heading"]).build();
    let update_bar = Rc::new(glib::clone!(
        #[strong]
        chosen,
        #[weak]
        bar,
        #[weak]
        count,
        move || {
            let chosen = chosen.borrow().len() as u32;
            bar.set_revealed(chosen > 0);
            count.set_label(&crate::messages::selected(chosen));
        }
    ));

    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        item.set_activatable(false);
        item.set_focusable(false);
        let row = gtk::Box::builder().spacing(4).homogeneous(true).build();
        item.set_child(Some(&row));
    });
    factory.connect_bind(glib::clone!(
        #[strong]
        months,
        #[strong]
        columns,
        #[strong]
        context,
        #[strong]
        chosen,
        #[strong]
        update_bar,
        move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let (Some(object), Some(row)) = (
                item.item().and_downcast::<glib::BoxedAnyObject>(),
                item.child().and_downcast::<gtk::Box>(),
            ) else {
                return;
            };
            while let Some(child) = row.first_child() {
                row.remove(&child);
            }
            let shown_row = object.borrow::<Row>();
            super::row_list::mark_place(&row, None);
            let shown = months.borrow();
            match &*shown_row {
                Row::Month(index) => {
                    row.set_homogeneous(false);
                    row.append(
                        &gtk::Label::builder()
                            .label(shown.get(*index).map(|month| month_name(&month.name)).unwrap_or_default())
                            .xalign(0.0)
                            .margin_top(14)
                            .margin_bottom(4)
                            .margin_start(2)
                            .css_classes(["title-4"])
                            .build(),
                    );
                }
                Row::Photos(month, start, count) => {
                    let month = *month;
                    row.set_homogeneous(true);
                    let held = shown.get(month).and_then(|month| month.photos.as_ref());
                    if held.is_none() {
                        super::row_list::mark_place(&row, Some(month as u32));
                    }
                    for index in *start..*start + *count {
                        let Some(photo) = held.and_then(|held| held.get(index)) else {
                            row.append(&empty_tile());
                            continue;
                        };
                        let tile = photo_tile(photo);
                        let id = photo.id.clone();
                        if chosen.borrow().contains(&id) {
                            tile.add_css_class("photo-chosen");
                        }
                        let toggle = Rc::new(glib::clone!(
                            #[strong]
                            chosen,
                            #[strong]
                            update_bar,
                            #[weak]
                            tile,
                            move || {
                                let now = {
                                    let mut chosen = chosen.borrow_mut();
                                    let was = chosen.remove(&id);
                                    if !was {
                                        chosen.insert(id.clone());
                                    }
                                    !was
                                };
                                if now {
                                    tile.add_css_class("photo-chosen");
                                } else {
                                    tile.remove_css_class("photo-chosen");
                                }
                                update_bar();
                            }
                        ));
                        let press = gtk::GestureClick::builder()
                            .button(0)
                            .propagation_phase(gtk::PropagationPhase::Capture)
                            .build();
                        press.connect_pressed(glib::clone!(
                            #[strong]
                            toggle,
                            move |press, _, _, _| {
                                let with_control = press
                                    .current_event_state()
                                    .contains(gtk::gdk::ModifierType::CONTROL_MASK);
                                let button = press.current_button();
                                if button == 3 || (button == 1 && with_control) {
                                    press.set_state(gtk::EventSequenceState::Claimed);
                                    toggle();
                                }
                            }
                        ));
                        tile.add_controller(press);
                        let long = gtk::GestureLongPress::new();
                        long.connect_pressed(glib::clone!(
                            #[strong]
                            toggle,
                            move |long, _, _| {
                                long.set_state(gtk::EventSequenceState::Claimed);
                                toggle();
                            }
                        ));
                        tile.add_controller(long);
                        tile.connect_clicked(glib::clone!(
                            #[strong]
                            months,
                            #[strong]
                            context,
                            #[strong]
                            chosen,
                            move |tile| {
                                // While photos are selected a click selects.
                                if !chosen.borrow().is_empty() || always_selects() {
                                    toggle();
                                    return;
                                }
                                let (photos, index) = photos_around(&months.borrow(), month, index);
                                open(
                                    tile,
                                    Open::One {
                                        photos: Rc::new(photos),
                                        index,
                                        context: context.clone(),
                                    },
                                );
                            }
                        ));
                        row.append(&tile);
                    }
                    // A row that is not full keeps the widths of the others.
                    for _ in *count..columns.get() {
                        row.append(&gtk::Box::builder().hexpand(true).build());
                    }
                }
            }
        }
    ));

    let view = gtk::ListView::builder()
        .model(&gtk::NoSelection::new(Some(store.clone())))
        .factory(&factory)
        .margin_start(8)
        .margin_end(8)
        .css_classes(["photo-grid"])
        .build();
    // Lays the photos out again, for the columns there is room for.
    let lay_out = Rc::new(glib::clone!(
        #[strong]
        months,
        #[strong]
        columns,
        #[strong]
        store,
        move || {
            let made: Vec<glib::BoxedAnyObject> = months
                .borrow()
                .iter()
                .enumerate()
                .flat_map(|(index, month)| boxed(rows(month, index, columns.get())))
                .collect();
            store.splice(0, store.n_items(), &made);
        }
    ));
    // The width decides how many fit next to each other.
    view.add_tick_callback(glib::clone!(
        #[strong]
        columns,
        #[strong]
        lay_out,
        move |view, _| {
            let width = view.width();
            if width > 0 {
                let fit = ((width + 4) / (TILE + 4)).max(2) as usize;
                if fit != columns.get() {
                    columns.set(fit);
                    lay_out();
                }
            }
            glib::ControlFlow::Continue
        }
    ));

    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&view)
        .build();
    // What can be done with the selected photos, under them.
    let act = Rc::new(glib::clone!(
        #[strong]
        chosen,
        #[strong]
        update_bar,
        #[strong]
        lay_out,
        #[strong]
        context,
        #[weak]
        bar,
        move |what: Chosen| {
            let ids: Vec<String> = chosen.take().into_iter().collect();
            update_bar();
            lay_out();
            let Some(server) = super::ister::server() else {
                return;
            };
            let album = context.album.as_ref().map(|album| album.id.clone());
            match what {
                Chosen::Cancel => {}
                Chosen::Album => present_add_to_album(&bar, ids),
                Chosen::Purge => ask_purge(&bar, ids),
                other => {
                    glib::spawn_future_local(async move {
                        let done = runtime::run(async move {
                            match (other, album) {
                                (Chosen::Favorite, _) => server.set_photo_favorite(&ids, true).await,
                                (Chosen::Trash, _) => server.trash_photos(&ids).await,
                                (Chosen::Restore, _) => server.restore_photos(&ids).await,
                                (Chosen::Remove, Some(album)) => {
                                    server.remove_photos_from_album(&album, &ids).await
                                }
                                _ => Ok(()),
                            }
                        })
                        .await;
                        if let Err(err) = done {
                            crate::notify::failure(&crate::messages::change_photos(), &err);
                        }
                        changed();
                    });
                }
            }
        }
    ));
    let button = |icon: &str, tip: String, what: Chosen| {
        let button = gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(tip)
            .build();
        let act = act.clone();
        button.connect_clicked(move |_| act(what));
        button
    };
    bar.pack_start(&button("window-close-symbolic", gettext("Cancel the selection"), Chosen::Cancel));
    bar.pack_start(&count);
    if context.trash {
        bar.pack_end(&button("user-trash-symbolic", gettext("Delete for Good…"), Chosen::Purge));
        bar.pack_end(&button("edit-undo-symbolic", gettext("Put Back"), Chosen::Restore));
    } else {
        bar.pack_end(&button("user-trash-symbolic", gettext("Move to Trash"), Chosen::Trash));
        if context.album.is_some() {
            bar.pack_end(&button("list-remove-symbolic", gettext("Remove from This Album"), Chosen::Remove));
        }
        bar.pack_end(&button("folder-new-symbolic", gettext("Add to Album…"), Chosen::Album));
        bar.pack_end(&button("starred-symbolic", gettext("Favorite"), Chosen::Favorite));
    }
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&scrolled);
    page.append(&bar);
    let window = scrolled;
    let scrolled = page;
    let empty = adw::StatusPage::builder()
        .icon_name("image-x-generic-symbolic")
        .title(if context.trash {
            gettext("The Trash Is Empty")
        } else {
            gettext("No Photos")
        })
        .build();
    let stack = gtk::Stack::new();
    let waiting = spinner();
    stack.add_child(&waiting);
    stack.add_child(&scrolled);
    stack.add_child(&empty);

    // Counts the times the photos were asked for: a later one takes over.
    let asked = Rc::new(Cell::new(0u32));
    let load = Rc::new(glib::clone!(
        #[weak]
        stack,
        #[weak]
        scrolled,
        #[weak]
        empty,
        #[strong]
        months,
        #[strong]
        lay_out,
        #[strong]
        asked,
        #[strong]
        filter,
        move || {
            let Some(server) = super::ister::server() else {
                return;
            };
            let now = asked.get() + 1;
            asked.set(now);
            let (filter, months, lay_out, asked) =
                (filter.clone(), months.clone(), lay_out.clone(), asked.clone());
            glib::spawn_future_local(async move {
                let found = {
                    let (server, filter) = (server.clone(), filter.clone());
                    runtime::run(async move { server.photo_buckets(&filter).await }).await
                };
                let found = match found {
                    Ok(found) => found,
                    Err(err) => {
                        crate::notify::failure(&crate::messages::could_not_load_photos(), &err);
                        return;
                    }
                };
                // What was shown stays until the new state of it is in.
                let shown: std::collections::BTreeSet<String> = months
                    .borrow()
                    .iter()
                    .filter(|month| month.photos.is_some())
                    .map(|month| month.name.clone())
                    .collect();
                let mut made = Vec::new();
                for bucket in found {
                    let mut month = Month {
                        name: bucket.month,
                        count: bucket.count as usize,
                        photos: None,
                        asked: false,
                    };
                    if shown.contains(&month.name) {
                        let (server, filter, name) = (server.clone(), filter.clone(), month.name.clone());
                        let photos = runtime::run(async move { server.photo_timeline(&filter, &name).await }).await;
                        if let Ok(photos) = photos {
                            month.count = photos.len();
                            month.photos = Some(photos);
                            month.asked = true;
                        }
                    }
                    made.push(month);
                }
                if asked.get() != now {
                    return;
                }
                made.retain(|month| month.count > 0);
                let none = made.is_empty();
                months.replace(made);
                lay_out();
                stack.set_visible_child(if none { empty.upcast_ref::<gtk::Widget>() } else { scrolled.upcast_ref() });
            });
        }
    ));
    // The months in view, or almost.
    super::row_list::connect_places(
        &window,
        &view,
        glib::clone!(
            #[strong]
            months,
            #[strong]
            columns,
            #[strong]
            store,
            #[strong]
            asked,
            move |mut places| {
                let Some(server) = super::ister::server() else {
                    return;
                };
                places.dedup();
                for index in places.into_iter().map(|place| place as usize) {
                    let name = match months.borrow_mut().get_mut(index) {
                        Some(month) if !month.asked => {
                            month.asked = true;
                            month.name.clone()
                        }
                        _ => continue,
                    };
                    let (server, filter, months, columns, store, asked) = (
                        server.clone(),
                        filter.clone(),
                        months.clone(),
                        columns.clone(),
                        store.clone(),
                        asked.clone(),
                    );
                    let now = asked.get();
                    glib::spawn_future_local(async move {
                        let of = name.clone();
                        let photos = runtime::run(async move { server.photo_timeline(&filter, &of).await }).await;
                        // The list was made anew meanwhile.
                        let same = months.borrow().get(index).is_some_and(|month| month.name == name);
                        if asked.get() != now || !same {
                            return;
                        }
                        let photos = match photos {
                            Ok(photos) => photos,
                            Err(err) => {
                                log::warn!("Could not load the photos of a month: {err}");
                                // Asked again once it comes in view again.
                                if let Some(month) = months.borrow_mut().get_mut(index) {
                                    month.asked = false;
                                }
                                return;
                            }
                        };
                        let columns = columns.get();
                        let (at, before, made) = {
                            let mut months = months.borrow_mut();
                            let at: usize = months[..index].iter().map(|month| month.rows(columns)).sum();
                            let month = &mut months[index];
                            let before = month.rows(columns);
                            // It may hold other than was counted a moment ago.
                            month.count = photos.len();
                            month.photos = Some(photos);
                            (at, before, rows(month, index, columns))
                        };
                        store.splice(at as u32, before as u32, &boxed(made));
                    });
                }
            }
        ),
    );
    load();
    let weak = stack.downgrade();
    watch(move || {
        let alive = weak.upgrade().is_some();
        if alive {
            load();
        }
        alive
    });
    stack.upcast()
}

/// A tile for an album or a place: a square picture, a name and a line.
fn set_tile(title: &str, line: &str, cover: Option<&Photo>) -> gtk::Button {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .build();
    let frame = gtk::Box::builder().width_request(170).height_request(170).build();
    let framed = gtk::Overlay::builder()
        .child(&frame)
        .overflow(gtk::Overflow::Hidden)
        .halign(gtk::Align::Center)
        .css_classes(["cover-picture", "tile-empty"])
        .build();
    framed.add_overlay(&picture);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&framed);
    content.append(
        &gtk::Label::builder()
            .label(title)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(1)
            .xalign(0.0)
            .margin_top(6)
            .build(),
    );
    content.append(
        &gtk::Label::builder()
            .label(line)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(1)
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build(),
    );
    if let Some(photo) = cover.filter(|photo| photo.has_preview).cloned() {
        glib::spawn_future_local(glib::clone!(
            #[weak]
            picture,
            async move {
                if let Some(texture) = self::picture(&photo, Picture::Thumb(340)).await {
                    picture.set_paintable(Some(&texture));
                }
            }
        ));
    }
    gtk::Button::builder()
        .child(&content)
        .css_classes(["flat", "cover-tile"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .build()
}

fn flow() -> gtk::FlowBox {
    gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .valign(gtk::Align::Start)
        .halign(gtk::Align::Start)
        .min_children_per_line(2)
        .max_children_per_line(12)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(6)
        .margin_end(6)
        .build()
}

fn photo_count(count: u32) -> String {
    ngettext_f("{} photo", "{} photos", count)
}

/// A page that is filled by asking the server, again when the photos
/// changed: `fill` gets the box to put the answer in.
fn listing<F>(empty_title: String, fill: F) -> gtk::Widget
where
    F: Fn(IsterServer, gtk::Box, Rc<dyn Fn(bool)>) + 'static,
{
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("image-x-generic-symbolic")
        .title(empty_title)
        .build();
    let stack = gtk::Stack::new();
    let waiting = spinner();
    stack.add_child(&waiting);
    stack.add_child(&scrolled);
    stack.add_child(&empty);
    // Told whether there is something to show.
    let done: Rc<dyn Fn(bool)> = Rc::new(glib::clone!(
        #[weak]
        stack,
        #[weak]
        scrolled,
        #[weak]
        empty,
        move |filled: bool| {
            if filled {
                stack.set_visible_child(&scrolled);
            } else {
                stack.set_visible_child(&empty);
            }
        }
    ));
    let load = Rc::new(glib::clone!(
        #[weak]
        content,
        move || {
            if let Some(server) = super::ister::server() {
                fill(server, content, done.clone());
            }
        }
    ));
    load();
    let weak = stack.downgrade();
    watch(move || {
        let alive = weak.upgrade().is_some();
        if alive {
            load();
        }
        alive
    });
    stack.upcast()
}

fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}

/// The albums of the user and the ones shared with them.
fn albums() -> gtk::Widget {
    listing(gettext("No Albums"), |server, content, done| {
        glib::spawn_future_local(async move {
            let albums = runtime::run(async move { server.photo_albums().await }).await;
            let albums = match albums {
                Ok(albums) => albums,
                Err(err) => {
                    crate::notify::failure(&gettext("Could not load the albums"), &err);
                    Vec::new()
                }
            };
            clear(&content);
            let tiles = flow();
            for album in &albums {
                let line = if album.is_owner {
                    photo_count(album.photo_count)
                } else {
                    girens_core::util::detail_line([
                        Some(photo_count(album.photo_count)),
                        Some(gettext_f("by {}", &[&album.owner.name])),
                    ])
                };
                let tile = set_tile(&album.name, &line, album.cover.as_ref());
                let album = album.clone();
                tile.connect_clicked(move |tile| {
                    open(
                        tile,
                        Open::Set {
                            title: album.name.clone(),
                            filter: Filter {
                                scope: Some(Scope::Album),
                                album_id: Some(album.id.clone()),
                                ..Filter::default()
                            },
                            album: Some(album.clone()),
                        },
                    );
                });
                tiles.insert(&tile, -1);
            }
            content.append(&tiles);
            done(!albums.is_empty());
        });
    })
}

/// The folders the photos are filed in, of the user or shared with them.
fn folders() -> gtk::Widget {
    let shared = Rc::new(Cell::new(false));
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let mine = gtk::ToggleButton::builder()
        .label(gettext("My Photos"))
        .active(true)
        .build();
    let theirs = gtk::ToggleButton::builder()
        .label(gettext("Shared with Me"))
        .group(&mine)
        .build();
    let whose = gtk::Box::builder()
        .css_classes(["linked"])
        .halign(gtk::Align::Center)
        .margin_top(12)
        .margin_bottom(6)
        .build();
    whose.append(&mine);
    whose.append(&theirs);
    page.append(&whose);
    theirs.connect_toggled(glib::clone!(
        #[strong]
        shared,
        move |button| {
            shared.set(button.is_active());
            changed();
        }
    ));
    let list = listing(gettext("No Folders"), move |server, content, done| {
        let shared = shared.get();
        let scope = if shared { Scope::Shared } else { Scope::Mine };
        glib::spawn_future_local(async move {
            let folders = runtime::run(async move { server.photo_folders(scope).await }).await;
            let folders = folders.unwrap_or_default();
            clear(&content);
            let rows = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .margin_top(6)
                .margin_bottom(18)
                .margin_start(12)
                .margin_end(12)
                .build();
            for folder in &folders {
                let name = if folder.path.is_empty() {
                    gettext("Loose Files")
                } else {
                    folder.path.clone()
                };
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&name))
                    .subtitle(photo_count(folder.count))
                    .activatable(true)
                    .build();
                row.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));
                row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
                let folder = folder.clone();
                row.connect_activated(move |row| {
                    open(
                        row,
                        Open::Set {
                            title: name.clone(),
                            filter: Filter {
                                scope: Some(scope),
                                directory_id: Some(folder.directory_id.clone()),
                                folder: Some(folder.path.clone()),
                                ..Filter::default()
                            },
                            album: None,
                        },
                    );
                });
                rows.append(&row);
            }
            content.append(&adw::Clamp::builder().maximum_size(700).child(&rows).build());
            done(!folders.is_empty());
        });
    });
    list.set_vexpand(true);
    page.append(&list);
    page.upcast()
}

/// Where the photos were taken.
fn places() -> gtk::Widget {
    listing(gettext("No Places"), |server, content, done| {
        glib::spawn_future_local(async move {
            let filter = Filter::default();
            let places = runtime::run(async move { server.photo_places(&filter).await }).await;
            let places = places.unwrap_or_default();
            clear(&content);
            let tiles = flow();
            for found in &places {
                let line = girens_core::util::detail_line([
                    found.place.state.clone(),
                    found.place.country.clone(),
                    Some(photo_count(found.count)),
                ]);
                let tile = set_tile(&found.place.name, &line, found.cover.as_ref());
                let place = found.place.clone();
                tile.connect_clicked(move |tile| {
                    open(
                        tile,
                        Open::Set {
                            title: place.name.clone(),
                            filter: Filter {
                                place_id: Some(place.id.clone()),
                                ..Filter::default()
                            },
                            album: None,
                        },
                    );
                });
                tiles.insert(&tile, -1);
            }
            content.append(&tiles);
            done(!places.is_empty());
        });
    })
}

/// Asks for a name, with `text` filled in already; `None` when the user
/// thought better of it.
async fn ask_name(parent: &gtk::Widget, heading: &str, confirm: &str, text: &str) -> Option<String> {
    let entry = gtk::Entry::builder()
        .text(text)
        .activates_default(true)
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .extra_child(&entry)
        .close_response("cancel")
        .default_response("ok")
        .build();
    dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("ok", confirm)]);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    let answer = dialog.choose_future(Some(parent)).await;
    let name = entry.text().trim().to_owned();
    (answer == "ok" && !name.is_empty()).then_some(name)
}

/// Asks whether something that cannot be undone is meant.
async fn confirm(parent: &gtk::Widget, heading: &str, body: &str, yes: &str) -> bool {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("yes", yes)]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    dialog.choose_future(Some(parent)).await == "yes"
}

/// Makes a new album after asking its name.
pub fn new_album(parent: &impl IsA<gtk::Widget>) {
    let parent: gtk::Widget = parent.clone().upcast();
    glib::spawn_future_local(async move {
        let Some(name) = ask_name(&parent, &gettext("New Album"), &gettext("C_reate"), "").await
        else {
            return;
        };
        let Some(server) = super::ister::server() else {
            return;
        };
        match runtime::run(async move { server.create_photo_album(&name).await }).await {
            Ok(_) => changed(),
            Err(err) => crate::notify::failure(&gettext("Could not create the album"), &err),
        }
    });
}

/// Lets the user pick photos and videos and sends them to the server,
/// into `album` when one is named.
pub fn upload(parent: &impl IsA<gtk::Widget>, album: Option<String>) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let window = parent.root().and_downcast::<gtk::Window>();
    let kinds = gtk::FileFilter::new();
    kinds.set_name(Some(&gettext("Photos and videos")));
    kinds.add_mime_type("image/*");
    kinds.add_mime_type("video/*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&kinds);
    let dialog = gtk::FileDialog::builder()
        .title(gettext("Add Photos"))
        .filters(&filters)
        .modal(true)
        .build();
    glib::spawn_future_local(async move {
        let Ok(chosen) = dialog.open_multiple_future(window.as_ref()).await else {
            return;
        };
        let files: Vec<std::path::PathBuf> = (0..chosen.n_items())
            .filter_map(|index| chosen.item(index).and_downcast::<gio::File>())
            .filter_map(|file| file.path())
            .collect();
        let total = files.len();
        let (mut added, mut known, mut failed) = (0u32, 0u32, 0u32);
        for (index, path) in files.into_iter().enumerate() {
            crate::notify::message(&gettext_f(
                "Sending photo {0} of {1}…",
                &[&(index + 1).to_string(), &total.to_string()],
            ));
            let (server, album) = (server.clone(), album.clone());
            let sent = runtime::run(async move {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // When the file was made, as far as the disk knows.
                let taken = std::fs::metadata(&path)
                    .and_then(|data| data.modified())
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|since| since.as_millis() as i64);
                server.upload_photo(&path, &name, taken, album.as_deref()).await
            })
            .await;
            match sent {
                Ok(girens_ister::upload::Uploaded::Added) => added += 1,
                Ok(girens_ister::upload::Uploaded::Duplicate) => known += 1,
                Err(err) => {
                    log::warn!("Could not send a photo: {err}");
                    failed += 1;
                }
            }
        }
        let mut told = vec![ngettext_f("{} photo added", "{} photos added", added)];
        if known > 0 {
            told.push(ngettext_f(
                "{} was there already",
                "{} were there already",
                known,
            ));
        }
        if failed > 0 {
            told.push(ngettext_f("{} failed", "{} failed", failed));
        }
        crate::notify::message(&told.join(" · "));
        changed();
    });
}

/// The page of all photos: the timeline, the albums, the folders and the
/// places. Gives the views to switch between and the tools.
pub fn overview() -> (adw::ViewStack, Vec<gtk::Widget>) {
    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &grid(Filter::default(), Context::default()),
        Some("timeline"),
        &gettext("Timeline"),
        "image-x-generic-symbolic",
    );
    stack.add_titled_with_icon(&albums(), Some("albums"), &gettext("Albums"), "folder-pictures-symbolic");
    stack.add_titled_with_icon(&folders(), Some("folders"), &gettext("Folders"), "folder-symbolic");
    if CONFIG.with_borrow(|config| config.places_enabled) {
        stack.add_titled_with_icon(&places(), Some("places"), &gettext("Places"), "mark-location-symbolic");
    }

    let menu = gio::Menu::new();
    let sets = gio::Menu::new();
    sets.append(Some(&gettext("Favorites")), Some("photos.favorites"));
    sets.append(Some(&gettext("Shared with Me")), Some("photos.shared"));
    sets.append(Some(&gettext("Trash")), Some("photos.trash"));
    menu.append_section(None, &sets);
    let make = gio::Menu::new();
    make.append(Some(&gettext("New Album…")), Some("photos.new-album"));
    menu.append_section(None, &make);
    let more = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(gettext("More"))
        .menu_model(&menu)
        .build();

    let actions = gio::SimpleActionGroup::new();
    let add = |name: &str, run: Box<dyn Fn(&adw::ViewStack)>| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[weak]
            stack,
            move |_, _| run(&stack)
        ));
        actions.add_action(&action);
    };
    let set = |title: String, filter: Filter, trash: bool| -> Box<dyn Fn(&adw::ViewStack)> {
        Box::new(move |stack| {
            let _ = trash;
            open(
                stack,
                Open::Set {
                    title: title.clone(),
                    filter: filter.clone(),
                    album: None,
                },
            )
        })
    };
    add(
        "favorites",
        set(
            gettext("Favorites"),
            Filter {
                favorite: Some(true),
                ..Filter::default()
            },
            false,
        ),
    );
    add(
        "shared",
        set(
            gettext("Shared with Me"),
            Filter {
                scope: Some(Scope::Shared),
                ..Filter::default()
            },
            false,
        ),
    );
    add(
        "trash",
        set(
            gettext("Trash"),
            Filter {
                scope: Some(Scope::Trash),
                ..Filter::default()
            },
            true,
        ),
    );
    add("new-album", Box::new(new_album));
    stack.insert_action_group("photos", Some(&actions));
    more.insert_action_group("photos", Some(&actions));

    let mut tools: Vec<gtk::Widget> = vec![more.upcast()];
    if can_upload() {
        let send = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(gettext("Add Photos"))
            .build();
        send.connect_clicked(|button| upload(button, None));
        tools.push(send.upcast());
    }
    (stack, tools)
}

/// The page of a set of photos, with the tools that go with it.
pub fn set_page(filter: &Filter, album: Option<&Album>) -> (gtk::Widget, Vec<gtk::Widget>) {
    let trash = filter.scope == Some(Scope::Trash);
    let context = Context {
        album: album.cloned(),
        trash,
    };
    let view = grid(filter.clone(), context);
    let mut tools: Vec<gtk::Widget> = Vec::new();
    if trash {
        let empty = gtk::Button::builder()
            .label(gettext("Empty Trash"))
            .css_classes(["destructive-action"])
            .build();
        empty.connect_clicked(|button| {
            let parent: gtk::Widget = button.clone().upcast();
            glib::spawn_future_local(async move {
                let days = CONFIG.with_borrow(|config| config.trash_retention_days);
                let sure = confirm(
                    &parent,
                    &gettext("Empty the Trash?"),
                    &ngettext_f(
                        "The photos in it are gone for good. Left alone, a photo stays {} day.",
                        "The photos in it are gone for good. Left alone, a photo stays {} days.",
                        days,
                    ),
                    &gettext("_Empty Trash"),
                )
                .await;
                let (true, Some(server)) = (sure, super::ister::server()) else {
                    return;
                };
                match runtime::run(async move { server.purge_photos(None).await }).await {
                    Ok(()) => changed(),
                    Err(err) => crate::notify::failure(&gettext("Could not empty the trash"), &err),
                }
            });
        });
        tools.push(empty.upcast());
    }
    if let Some(album) = album {
        if album.can_manage {
            let menu = gio::Menu::new();
            menu.append(Some(&gettext("Rename…")), Some("album.rename"));
            menu.append(Some(&gettext("Members…")), Some("album.members"));
            menu.append(Some(&gettext("Delete…")), Some("album.delete"));
            if !album.is_owner {
                menu.append(Some(&gettext("Leave Album…")), Some("album.leave"));
            }
            let more = gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .tooltip_text(gettext("More"))
                .menu_model(&menu)
                .build();
            let actions = gio::SimpleActionGroup::new();
            let rename = gio::SimpleAction::new("rename", None);
            rename.connect_activate(glib::clone!(
                #[weak]
                more,
                #[strong]
                album,
                move |_, _| {
                    let parent: gtk::Widget = more.clone().upcast();
                    let album = album.clone();
                    glib::spawn_future_local(async move {
                        let name = ask_name(
                            &parent,
                            &crate::messages::rename_album(),
                            &gettext("_Rename"),
                            &album.name,
                        )
                        .await;
                        let (Some(name), Some(server)) = (name, super::ister::server()) else {
                            return;
                        };
                        let renamed = runtime::run(async move {
                            server.rename_photo_album(&album.id, &name).await
                        })
                        .await;
                        match renamed {
                            Ok(()) => {
                                // The page keeps the old name: back to the albums.
                                let _ = parent.activate_action("win.back", None);
                                changed();
                            }
                            Err(err) => {
                                crate::notify::failure(&crate::messages::could_not_rename_album(), &err)
                            }
                        }
                    });
                }
            ));
            actions.add_action(&rename);
            let delete = gio::SimpleAction::new("delete", None);
            delete.connect_activate(glib::clone!(
                #[weak]
                more,
                #[strong]
                album,
                move |_, _| {
                    let parent: gtk::Widget = more.clone().upcast();
                    let album = album.clone();
                    glib::spawn_future_local(async move {
                        let sure = confirm(
                            &parent,
                            &gettext_f("Delete “{}”?", &[&album.name]),
                            &crate::messages::album_goes_photos_in_stay(),
                            &gettext("_Delete"),
                        )
                        .await;
                        let (true, Some(server)) = (sure, super::ister::server()) else {
                            return;
                        };
                        let deleted =
                            runtime::run(async move { server.delete_photo_album(&album.id).await })
                                .await;
                        match deleted {
                            Ok(()) => {
                                let _ = parent.activate_action("win.back", None);
                                changed();
                            }
                            Err(err) => {
                                crate::notify::failure(&crate::messages::could_not_delete_album(), &err)
                            }
                        }
                    });
                }
            ));
            actions.add_action(&delete);
            let members = gio::SimpleAction::new("members", None);
            members.connect_activate(glib::clone!(
                #[weak]
                more,
                #[strong]
                album,
                move |_, _| present_members(&more, &album)
            ));
            actions.add_action(&members);
            #[cfg(debug_assertions)]
            if std::env::var("GIRENS_DEBUG_MEMBERS").is_ok() {
                let (more, album) = (more.clone(), album.clone());
                glib::timeout_add_seconds_local_once(2, move || present_members(&more, &album));
            }
            if !album.is_owner {
                actions.add_action(&leave_action(&more, album));
            }
            more.insert_action_group("album", Some(&actions));
            tools.push(more.upcast());
        } else if !album.is_owner {
            // Somebody else's album can be left.
            let menu = gio::Menu::new();
            menu.append(Some(&gettext("Leave Album…")), Some("album.leave"));
            let more = gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .tooltip_text(gettext("More"))
                .menu_model(&menu)
                .build();
            let actions = gio::SimpleActionGroup::new();
            actions.add_action(&leave_action(&more, album));
            more.insert_action_group("album", Some(&actions));
            tools.push(more.upcast());
        }
        if album.can_contribute && can_upload() {
            let send = gtk::Button::builder()
                .icon_name("list-add-symbolic")
                .tooltip_text(gettext("Add Photos"))
                .build();
            let id = album.id.clone();
            send.connect_clicked(move |button| upload(button, Some(id.clone())));
            tools.push(send.upcast());
        }
    }
    (view, tools)
}

/// Takes the user out of an album of somebody else, after asking.
fn leave_action(from: &gtk::MenuButton, album: &Album) -> gio::SimpleAction {
    let leave = gio::SimpleAction::new("leave", None);
    let (from, album) = (from.downgrade(), album.clone());
    leave.connect_activate(move |_, _| {
        let Some(parent) = from.upgrade().map(|from| from.upcast::<gtk::Widget>()) else {
            return;
        };
        let album = album.clone();
        glib::spawn_future_local(async move {
            let sure = confirm(
                &parent,
                &gettext_f("Leave “{}”?", &[&album.name]),
                &gettext_f(
                    "The album and its photos stay with {}, who can let you in again.",
                    &[&album.owner.name],
                ),
                &gettext("_Leave"),
            )
            .await;
            let (true, Some(server)) = (sure, super::ister::server()) else {
                return;
            };
            match runtime::run(async move { server.leave_photo_album(&album.id).await }).await {
                Ok(()) => {
                    let _ = parent.activate_action("win.back", None);
                    changed();
                }
                Err(err) => crate::notify::failure(&gettext("Could not leave the album"), &err),
            }
        });
    });
    leave
}

/// What somebody an album is shared with may do in it, as the server
/// calls it and as we do.
fn roles() -> [(&'static str, String); 3] {
    [
        ("VIEWER", gettext("Can look")),
        ("CONTRIBUTOR", gettext("Can add photos")),
        ("MANAGER", gettext("Can manage")),
    ]
}

/// Lists who the album is shared with, to change what each may do, to
/// take somebody out and to let others in.
fn present_members(parent: &impl IsA<gtk::Widget>, album: &Album) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let page = adw::PreferencesPage::new();
    let stack = gtk::Stack::new();
    stack.add_named(&spinner(), Some("wait"));
    stack.add_named(&page, Some("page"));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&stack));
    let dialog = adw::Dialog::builder()
        .title(gettext_f("Members of “{}”", &[&album.name]))
        .content_width(460)
        .content_height(520)
        .child(&view)
        .build();
    fill_members(&server, &album.id, &page, &stack, Vec::new());
    dialog.present(Some(parent));
}

/// Asks the server who is in the album and shows it; `shown` are the
/// groups that are there from last time.
fn fill_members(
    server: &IsterServer,
    album: &str,
    page: &adw::PreferencesPage,
    stack: &gtk::Stack,
    shown: Vec<adw::PreferencesGroup>,
) {
    let (server, album) = (server.clone(), album.to_owned());
    let (page, stack) = (page.clone(), stack.clone());
    glib::spawn_future_local(async move {
        let asked = {
            let (server, album) = (server.clone(), album.clone());
            runtime::run(async move { server.photo_album_members(&album).await }).await
        };
        for group in shown {
            page.remove(&group);
        }
        let (members, others) = match asked {
            Ok(found) => found,
            Err(err) => {
                crate::notify::failure(&gettext("Could not load the members"), &err);
                return;
            }
        };
        let names: Vec<String> = roles().into_iter().map(|(_, name)| name).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let groups = Rc::new(RefCell::new(Vec::new()));
        // Does `work` and shows who is in the album after it.
        let change = {
            let (server, album, page, stack, groups) =
                (server.clone(), album.clone(), page.clone(), stack.clone(), groups.clone());
            let failed = gettext("Could not change the members");
            Rc::new(move |user: String, role: Option<&'static str>| {
                let (server, album, page, stack) = (server.clone(), album.clone(), page.clone(), stack.clone());
                let (shown, failed) = (groups.take(), failed.clone());
                glib::spawn_future_local(async move {
                    let changed = {
                        let (server, album) = (server.clone(), album.clone());
                        runtime::run(async move { server.set_photo_album_member(&album, &user, role).await }).await
                    };
                    if let Err(err) = changed {
                        crate::notify::failure(&failed, &err);
                    }
                    fill_members(&server, &album, &page, &stack, shown);
                });
            })
        };

        let with = adw::PreferencesGroup::builder().title(gettext("Shared With")).build();
        if members.is_empty() {
            with.set_description(Some(&gettext("Nobody yet. Only you see this album.")));
        }
        for member in &members {
            let row = adw::ComboRow::builder()
                .title(glib::markup_escape_text(&member.user.name))
                .model(&gtk::StringList::new(&names))
                .selected(
                    roles()
                        .iter()
                        .position(|(role, _)| *role == member.role)
                        .unwrap_or(0) as u32,
                )
                .build();
            row.connect_selected_notify({
                let (change, user) = (change.clone(), member.user.id.clone());
                move |row| {
                    if let Some((role, _)) = roles().get(row.selected() as usize) {
                        change(user.clone(), Some(role));
                    }
                }
            });
            let remove = gtk::Button::builder()
                .icon_name("list-remove-symbolic")
                .tooltip_text(gettext("Take out of the album"))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            remove.connect_clicked({
                let (change, user) = (change.clone(), member.user.id.clone());
                move |_| change(user.clone(), None)
            });
            row.add_suffix(&remove);
            with.add(&row);
        }
        page.add(&with);
        let mut made = vec![with];
        if !others.is_empty() {
            let add = adw::PreferencesGroup::builder().title(gettext("Let In")).build();
            for other in &others {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&other.name))
                    .activatable(true)
                    .build();
                row.add_suffix(&gtk::Image::from_icon_name("list-add-symbolic"));
                row.connect_activated({
                    let (change, user) = (change.clone(), other.id.clone());
                    move |_| change(user.clone(), Some("VIEWER"))
                });
                add.add(&row);
            }
            page.add(&add);
            made.push(add);
        }
        groups.replace(made);
        stack.set_visible_child_name("page");
    });
}

/// What the viewer of a photo works with.
struct Viewer {
    photos: RefCell<Vec<Photo>>,
    index: Cell<usize>,
    context: Context,
    title: gtk::Label,
    stack: gtk::Stack,
    picture: ZoomPicture,
    /// Counts the photos that were shown, to know what still belongs to
    /// the one in view.
    turn: Cell<u64>,
    /// The turn for which pictures are being fetched.
    fetching: Cell<u64>,
    /// The width of the picture in view and the one that was asked for it.
    have: Cell<f64>,
    asked: Cell<u32>,
    /// Waits for a moment without changes before a sharper one is fetched.
    settling: RefCell<Option<glib::SourceId>>,
    video: gtk::Video,
    favorite: gtk::ToggleButton,
    /// Whether the favourite button is set by the viewer itself.
    setting: Cell<bool>,
    previous: gtk::Button,
    next: gtk::Button,
    root: gtk::Overlay,
    slideshow: RefCell<Option<glib::SourceId>>,
}

impl Viewer {
    fn current(&self) -> Option<Photo> {
        self.photos.borrow().get(self.index.get()).cloned()
    }

    fn show(self: &Rc<Self>) {
        let Some(photo) = self.current() else {
            let _ = self.root.activate_action("win.back", None);
            return;
        };
        let count = self.photos.borrow().len();
        self.title.set_label(&moment(&photo.taken_at));
        self.setting.set(true);
        self.favorite.set_active(photo.favorite);
        self.favorite.set_icon_name(if photo.favorite {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        });
        self.setting.set(false);
        self.previous.set_visible(self.index.get() > 0);
        self.next.set_visible(self.index.get() + 1 < count);
        // What played before stops.
        self.video.set_media_stream(gtk::MediaStream::NONE);
        self.turn.set(self.turn.get() + 1);
        self.have.set(0.0);
        self.asked.set(0);
        self.picture.fit();

        let video = (photo.kind == PhotoKind::Video)
            .then(|| photo.media_file_id.clone())
            .flatten()
            .zip(super::ister::server());
        if let Some((file, server)) = video {
            let url = server.photo_video_url(&photo.node_url, &file);
            self.video.set_file(Some(&gio::File::for_uri(&url)));
            self.stack.set_visible_child(&self.video);
            return;
        }
        self.stack.set_visible_child(&self.picture);
        // The small one is there at once; one that is sharp follows.
        self.fetch(photo, Some(Picture::Thumb(TILE as u32 * 2)));
    }

    /// Fetches `first`, and then what it takes to have the photo sharp in
    /// the size it is shown.
    fn fetch(self: &Rc<Self>, photo: Photo, first: Option<Picture>) {
        let turn = self.turn.get();
        // What is on its way looks again itself when it is there.
        if self.fetching.replace(turn) == turn {
            return;
        }
        let viewer = self.clone();
        glib::spawn_future_local(async move {
            let mut next = first.or_else(|| viewer.sharper());
            while let Some(size) = next {
                let found = turned_picture(&photo, size).await;
                if viewer.turn.get() != turn {
                    return;
                }
                if let Some((texture, orientation)) = found {
                    viewer.picture.set_texture(&texture, orientation);
                    viewer.have.set(viewer.picture.texture_width());
                }
                next = match size {
                    Picture::Thumb(width) => {
                        viewer.asked.set(covers::fitting(width, 1).0);
                        viewer.sharper()
                    }
                    // There is nothing beyond the photo itself.
                    _ => {
                        viewer.have.set(f64::INFINITY);
                        None
                    }
                };
            }
            viewer.fetching.set(0);
        });
    }

    fn sharper(&self) -> Option<Picture> {
        sharper(
            self.have.get(),
            self.asked.get(),
            self.picture.shown_width(),
            self.picture.is_zoomed(),
        )
    }

    /// The photo takes another size on screen: when that lasts, it may need
    /// a sharper picture.
    fn resized(self: &Rc<Self>) {
        if let Some(waiting) = self.settling.take() {
            waiting.remove();
        }
        let viewer = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(
            std::time::Duration::from_millis(150),
            move || {
                let Some(viewer) = viewer.upgrade() else {
                    return;
                };
                viewer.settling.take();
                if let Some(photo) = viewer.current().filter(|photo| photo.kind != PhotoKind::Video) {
                    viewer.fetch(photo, None);
                }
            },
        );
        self.settling.replace(Some(source));
    }

    fn turn(self: &Rc<Self>, by: i64) {
        let index = self.index.get() as i64 + by;
        if index >= 0 && (index as usize) < self.photos.borrow().len() {
            self.index.set(index as usize);
            self.show();
        }
    }

    /// Takes the photo in view out of the row, as when it went to the trash.
    fn drop_current(self: &Rc<Self>) {
        let left = {
            let mut photos = self.photos.borrow_mut();
            if self.index.get() < photos.len() {
                photos.remove(self.index.get());
            }
            photos.len()
        };
        if left > 0 && self.index.get() >= left {
            self.index.set(left - 1);
        }
        self.show();
        changed();
    }

    /// Has the server do something with the photo in view; `gone` when it
    /// leaves the row by it. `told` is said when it worked.
    fn act<F, Fut>(self: &Rc<Self>, failure: String, told: Option<String>, gone: bool, work: F)
    where
        F: FnOnce(IsterServer, String) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = girens_model::Result<()>> + Send + 'static,
    {
        let (Some(photo), Some(server)) = (self.current(), super::ister::server()) else {
            return;
        };
        let viewer = self.clone();
        glib::spawn_future_local(async move {
            match runtime::run(work(server, photo.id)).await {
                Ok(()) => {
                    if let Some(told) = told {
                        crate::notify::message(&told);
                    }
                    if gone {
                        viewer.drop_current();
                    } else {
                        changed();
                    }
                }
                Err(err) => crate::notify::failure(&failure, &err),
            }
        });
    }

    fn stop_slideshow(&self) {
        if let Some(source) = self.slideshow.take() {
            source.remove();
        }
    }
}

/// Shows what is known about a photo.
fn present_info(parent: &impl IsA<gtk::Widget>, photo: Photo) {
    let Some(server) = super::ister::server() else {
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
    let page = adw::ToolbarView::new();
    page.add_top_bar(&adw::HeaderBar::new());
    page.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build(),
    ));
    let dialog = adw::Dialog::builder()
        .title(gettext("Details"))
        .content_width(420)
        .content_height(520)
        .child(&page)
        .build();
    let row = glib::clone!(
        #[weak]
        list,
        move |name: String, value: Option<String>| {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                list.append(
                    &adw::ActionRow::builder()
                        .title(name)
                        .subtitle(glib::markup_escape_text(&value))
                        .subtitle_selectable(true)
                        .css_classes(["property"])
                        .build(),
                );
            }
        }
    );
    row(gettext("Name"), Some(photo.file_name.clone()));
    row(gettext("Taken"), Some(moment(&photo.taken_at)));
    glib::spawn_future_local(async move {
        let id = photo.id.clone();
        let detail = runtime::run(async move { server.photo(&id).await }).await;
        let Ok(Some(detail)) = detail else {
            return;
        };
        let megabytes = detail.size_bytes / 1_048_576.0;
        row(
            gettext("Size"),
            Some(girens_core::util::detail_line([
                photo
                    .width
                    .zip(photo.height)
                    .map(|(width, height)| format!("{width} × {height}")),
                Some(format!("{megabytes:.1} MB")),
            ])),
        );
        row(
            gettext("Camera"),
            Some(girens_core::util::detail_line([detail.make.clone(), detail.model.clone()])),
        );
        row(gettext("Lens"), detail.lens.clone());
        row(
            gettext("Exposure"),
            Some(girens_core::util::detail_line([
                detail.f_number.map(|number| format!("ƒ/{number}")),
                detail.exposure_time.as_ref().map(|time| format!("{time} s")),
                detail.iso.map(|iso| format!("ISO {iso}")),
                detail.focal_length.map(|length| format!("{length} mm")),
            ])),
        );
        row(
            gettext("Place"),
            detail.place.as_ref().map(|place| {
                girens_core::util::detail_line([
                    Some(place.name.clone()),
                    place.state.clone(),
                    place.country.clone(),
                ])
            }),
        );
        row(gettext("Folder"), Some(detail.folder.clone()));
        row(
            gettext("Sent by"),
            detail.uploaded_by.as_ref().map(|who| who.name.clone()),
        );
        row(
            gettext("Albums"),
            Some(
                detail
                    .albums
                    .iter()
                    .map(|album| album.name.clone())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
        );
    });
    dialog.present(Some(parent));
}

/// Asks which album the photo `id` goes in, and puts it there.
fn present_add_to_album(parent: &impl IsA<gtk::Widget>, ids: Vec<String>) {
    let Some(server) = super::ister::server() else {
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
    let page = adw::ToolbarView::new();
    page.add_top_bar(&adw::HeaderBar::new());
    page.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build(),
    ));
    let dialog = adw::Dialog::builder()
        .title(gettext("Add to Album"))
        .content_width(380)
        .content_height(440)
        .child(&page)
        .build();
    let put = Rc::new(glib::clone!(
        #[weak]
        dialog,
        #[strong]
        server,
        move |album: String, name: String| {
            let (server, ids) = (server.clone(), ids.clone());
            glib::spawn_future_local(async move {
                let added = runtime::run(async move {
                    server.add_photos_to_album(&album, &ids).await
                })
                .await;
                match added {
                    Ok(()) => {
                        crate::notify::message(&gettext_f("Added to “{}”", &[&name]));
                        changed();
                    }
                    Err(err) => {
                        crate::notify::failure(&crate::messages::could_not_add_album(), &err)
                    }
                }
                dialog.close();
            });
        }
    ));
    glib::spawn_future_local(glib::clone!(
        #[weak]
        list,
        async move {
            let albums = {
                let server = server.clone();
                runtime::run(async move { server.photo_albums().await }).await
            };
            // A new one first, then the ones there are.
            let new = adw::ActionRow::builder()
                .title(gettext("New Album…"))
                .activatable(true)
                .build();
            new.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
            new.connect_activated(glib::clone!(
                #[strong]
                put,
                #[strong]
                server,
                move |row| {
                    let parent: gtk::Widget = row.clone().upcast();
                    let (put, server) = (put.clone(), server.clone());
                    glib::spawn_future_local(async move {
                        let Some(name) =
                            ask_name(&parent, &gettext("New Album"), &gettext("C_reate"), "").await
                        else {
                            return;
                        };
                        let made = {
                            let name = name.clone();
                            runtime::run(async move { server.create_photo_album(&name).await }).await
                        };
                        match made {
                            Ok(album) => put(album.id, album.name),
                            Err(err) => crate::notify::failure(
                                &gettext("Could not create the album"),
                                &err,
                            ),
                        }
                    });
                }
            ));
            list.append(&new);
            for album in albums.unwrap_or_default() {
                if !album.can_contribute {
                    continue;
                }
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&album.name))
                    .subtitle(photo_count(album.photo_count))
                    .activatable(true)
                    .build();
                row.connect_activated(glib::clone!(
                    #[strong]
                    put,
                    move |_| put(album.id.clone(), album.name.clone())
                ));
                list.append(&row);
            }
        }
    ));
    dialog.present(Some(parent));
}

/// Asks where to, and writes the file of the photo as the camera made it.
fn save_original(parent: &impl IsA<gtk::Widget>, photo: Photo) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let window = parent.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::builder()
        .title(gettext("Save Photo"))
        .initial_name(&photo.file_name)
        .modal(true)
        .build();
    glib::spawn_future_local(async move {
        let Ok(file) = dialog.save_future(window.as_ref()).await else {
            return;
        };
        let Some(path) = file.path() else {
            return;
        };
        let url = server.photo_url(&photo.node_url, &photo.id, Picture::Original);
        let saved = runtime::run(async move { covers::fetch_url(url, &path).await }).await;
        match saved {
            Ok(()) => crate::notify::message(&gettext("Photo saved")),
            Err(err) => crate::notify::failure(&gettext("Could not save the photo"), &err),
        }
    });
}

/// The viewer of one of a row of photos. `title` gets when it was taken
/// and `tools` what goes in the header bar.
pub fn viewer(
    photos: Rc<Vec<Photo>>,
    index: usize,
    context: Context,
    title: &gtk::Label,
    tools: &gtk::Box,
) -> gtk::Widget {
    let picture = ZoomPicture::default();
    let video = gtk::Video::builder().autoplay(true).build();
    let stack = gtk::Stack::builder().hexpand(true).vexpand(true).build();
    stack.add_child(&picture);
    stack.add_child(&video);
    let side = |icon: &str, tip: String, align: gtk::Align| {
        gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(tip)
            .halign(align)
            .valign(gtk::Align::Center)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["osd", "circular", "photo-turn"])
            .build()
    };
    let previous = side("go-previous-symbolic", gettext("Previous"), gtk::Align::Start);
    let next = side("go-next-symbolic", gettext("Next"), gtk::Align::End);
    let root = gtk::Overlay::builder()
        .child(&stack)
        .focusable(true)
        .css_classes(["photo-viewer"])
        .build();
    root.add_overlay(&previous);
    root.add_overlay(&next);
    let favorite = gtk::ToggleButton::builder()
        .icon_name("non-starred-symbolic")
        .tooltip_text(gettext("Favorite"))
        .build();

    let state = Rc::new(Viewer {
        photos: RefCell::new(photos.as_ref().clone()),
        index: Cell::new(index),
        context,
        title: title.clone(),
        stack,
        picture,
        turn: Cell::new(0),
        fetching: Cell::new(0),
        have: Cell::new(0.0),
        asked: Cell::new(0),
        settling: RefCell::new(None),
        video,
        favorite: favorite.clone(),
        setting: Cell::new(false),
        previous: previous.clone(),
        next: next.clone(),
        root: root.clone(),
        slideshow: RefCell::new(None),
    });
    let weak = Rc::downgrade(&state);
    state.picture.connect_size_changed(move || {
        if let Some(viewer) = weak.upgrade() {
            viewer.resized();
        }
    });
    previous.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |_| state.turn(-1)
    ));
    next.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |_| state.turn(1)
    ));
    favorite.connect_toggled(glib::clone!(
        #[strong]
        state,
        move |button| {
            if state.setting.get() {
                return;
            }
            let favorite = button.is_active();
            button.set_icon_name(if favorite {
                "starred-symbolic"
            } else {
                "non-starred-symbolic"
            });
            if let Some(photo) = state.photos.borrow_mut().get_mut(state.index.get()) {
                photo.favorite = favorite;
            }
            state.act(
                crate::messages::could_not_change_favorite(),
                None,
                false,
                move |server, id| async move { server.set_photo_favorite(&[id], favorite).await },
            );
        }
    ));

    // What can be done with the photo, by where it is looked at from.
    let actions = gio::SimpleActionGroup::new();
    let add = |name: &str, run: Box<dyn Fn(&Rc<Viewer>)>| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(glib::clone!(
            #[strong]
            state,
            move |_, _| run(&state)
        ));
        actions.add_action(&action);
    };
    add(
        "info",
        Box::new(|viewer| {
            if let Some(photo) = viewer.current() {
                present_info(&viewer.root, photo);
            }
        }),
    );
    add(
        "add-to-album",
        Box::new(|viewer| {
            if let Some(photo) = viewer.current() {
                present_add_to_album(&viewer.root, vec![photo.id]);
            }
        }),
    );
    add(
        "save",
        Box::new(|viewer| {
            if let Some(photo) = viewer.current() {
                save_original(&viewer.root, photo);
            }
        }),
    );
    add(
        "trash",
        Box::new(|viewer| {
            viewer.act(
                gettext("Could not move the photo to the trash"),
                Some(gettext("Moved to the trash")),
                true,
                |server, id| async move { server.trash_photos(&[id]).await },
            )
        }),
    );
    add(
        "restore",
        Box::new(|viewer| {
            viewer.act(
                gettext("Could not put the photo back"),
                Some(gettext("Photo put back")),
                true,
                |server, id| async move { server.restore_photos(&[id]).await },
            )
        }),
    );
    add(
        "purge",
        Box::new(|viewer| {
            let viewer = viewer.clone();
            glib::spawn_future_local(async move {
                let parent: gtk::Widget = viewer.root.clone().upcast();
                let sure = confirm(
                    &parent,
                    &gettext("Delete This Photo for Good?"),
                    &gettext("It cannot be brought back."),
                    &gettext("_Delete"),
                )
                .await;
                if sure {
                    viewer.act(
                        gettext("Could not delete the photo"),
                        None,
                        true,
                        |server, id| async move { server.purge_photos(Some(&[id])).await },
                    );
                }
            });
        }),
    );
    add("zoom-in", Box::new(|viewer| viewer.picture.zoom_in()));
    add("zoom-out", Box::new(|viewer| viewer.picture.zoom_out()));
    add("zoom-fit", Box::new(|viewer| viewer.picture.fit()));
    if let Some(album) = state.context.album.clone() {
        let id = album.id.clone();
        add(
            "remove-from-album",
            Box::new(move |viewer| {
                let album = id.clone();
                viewer.act(
                    gettext("Could not take the photo out of the album"),
                    None,
                    true,
                    move |server, id| async move {
                        server.remove_photos_from_album(&album, &[id]).await
                    },
                )
            }),
        );
        let id = album.id.clone();
        add(
            "set-cover",
            Box::new(move |viewer| {
                let album = id.clone();
                viewer.act(
                    gettext("Could not set the cover of the album"),
                    Some(gettext("This is the cover of the album now")),
                    false,
                    move |server, id| async move {
                        server.set_photo_album_cover(&album, Some(&id)).await
                    },
                )
            }),
        );
    }
    root.insert_action_group("photo", Some(&actions));

    let menu = gio::Menu::new();
    let first = gio::Menu::new();
    first.append(Some(&gettext("Details")), Some("photo.info"));
    menu.append_section(None, &first);
    if state.context.trash {
        let trash = gio::Menu::new();
        trash.append(Some(&gettext("Put Back")), Some("photo.restore"));
        trash.append(Some(&gettext("Delete for Good…")), Some("photo.purge"));
        menu.append_section(None, &trash);
    } else {
        let keep = gio::Menu::new();
        keep.append(Some(&gettext("Add to Album…")), Some("photo.add-to-album"));
        if let Some(album) = &state.context.album {
            if album.can_contribute {
                keep.append(
                    Some(&gettext("Remove from This Album")),
                    Some("photo.remove-from-album"),
                );
            }
            if album.can_manage {
                keep.append(Some(&gettext("Use as Album Cover")), Some("photo.set-cover"));
            }
        }
        keep.append(Some(&gettext("Save a Copy…")), Some("photo.save"));
        menu.append_section(None, &keep);
        let away = gio::Menu::new();
        away.append(Some(&gettext("Move to Trash")), Some("photo.trash"));
        menu.append_section(None, &away);
    }
    let more = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(gettext("More"))
        .menu_model(&menu)
        .build();
    more.insert_action_group("photo", Some(&actions));

    // One after the other, by themselves.
    let slideshow = gtk::ToggleButton::builder()
        .icon_name("media-playback-start-symbolic")
        .tooltip_text(gettext("Slideshow"))
        .build();
    slideshow.connect_toggled(glib::clone!(
        #[strong]
        state,
        move |button| {
            state.stop_slideshow();
            if !button.is_active() {
                return;
            }
            let source = glib::timeout_add_local(
                std::time::Duration::from_secs(4),
                glib::clone!(
                    #[strong]
                    state,
                    move || {
                        let count = state.photos.borrow().len();
                        if count > 0 {
                            state.index.set((state.index.get() + 1) % count);
                            state.show();
                        }
                        glib::ControlFlow::Continue
                    }
                ),
            );
            state.slideshow.replace(Some(source));
        }
    ));
    tools.append(&slideshow);
    if !state.context.trash {
        tools.append(&favorite);
    }
    tools.append(&more);

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        state,
        move |_, key, _, _| {
            match key {
                gdk::Key::Right | gdk::Key::space | gdk::Key::Page_Down => state.turn(1),
                gdk::Key::Left | gdk::Key::BackSpace | gdk::Key::Page_Up => state.turn(-1),
                gdk::Key::Home => {
                    state.index.set(0);
                    state.show();
                }
                gdk::Key::End => {
                    let count = state.photos.borrow().len();
                    state.index.set(count.saturating_sub(1));
                    state.show();
                }
                gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => state.picture.zoom_in(),
                gdk::Key::minus | gdk::Key::KP_Subtract => state.picture.zoom_out(),
                gdk::Key::_0 | gdk::Key::KP_0 => state.picture.fit(),
                gdk::Key::i => {
                    let _ = state.root.activate_action("photo.info", None);
                }
                gdk::Key::Delete if !state.context.trash => {
                    let _ = state.root.activate_action("photo.trash", None);
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    root.add_controller(keys);
    root.connect_map(|root| {
        root.grab_focus();
    });
    root.connect_unmap(glib::clone!(
        #[strong]
        state,
        #[weak]
        slideshow,
        move |_| {
            // Nothing plays or turns on while the page is away.
            slideshow.set_active(false);
            state.stop_slideshow();
            state.video.set_media_stream(gtk::MediaStream::NONE);
        }
    ));
    state.show();
    root.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(taken_at: &str) -> Photo {
        Photo {
            id: taken_at.to_owned(),
            kind: PhotoKind::Image,
            taken_at: taken_at.to_owned(),
            width: None,
            height: None,
            duration_ms: None,
            blur_hash: None,
            favorite: false,
            node_url: String::new(),
            media_file_id: None,
            has_preview: false,
            file_name: String::new(),
            trashed_at: None,
        }
    }

    #[test]
    fn photos_are_laid_out_by_month_in_rows() {
        let month = |name: &str, count, photos| Month {
            name: name.to_owned(),
            count,
            photos,
            asked: false,
        };
        let months = [
            month("2024-05", 3, Some(vec![photo("a"), photo("b"), photo("c")])),
            // Not there yet, but it has its place.
            month("2024-04", 4, None),
            month("2024-03", 1, Some(vec![photo("d")])),
        ];
        let laid: Vec<String> = months
            .iter()
            .enumerate()
            .flat_map(|(index, month)| rows(month, index, 2))
            .map(|row| match row {
                Row::Month(index) => months[index].name.clone(),
                Row::Photos(index, start, count) => format!("{index}:{start}+{count}"),
            })
            .collect();
        assert_eq!(laid, ["2024-05", "0:0+2", "0:2+1", "2024-04", "1:0+2", "1:2+2", "2024-03", "2:0+1"]);
        assert_eq!(months[0].rows(2), 3);

        // Looking at one of them goes on with what is there.
        let (around, place) = photos_around(&months, 2, 0);
        assert_eq!((around.len(), around[place].id.as_str()), (4, "d"));
    }

    #[test]
    fn the_photo_itself_is_only_fetched_to_look_closer() {
        // The tile is what there is first; the window decides what follows.
        assert_eq!(sharper(320.0, 320, 1100.0, false), Some(Picture::Thumb(1100)));
        assert_eq!(sharper(1280.0, 1280, 1100.0, false), None);
        assert_eq!(sharper(1280.0, 1280, 2750.0, true), Some(Picture::Full));
        // Sharp enough, also from close by.
        assert_eq!(sharper(1280.0, 1280, 1300.0, true), None);
        // A screen larger than anything the server keeps.
        assert_eq!(sharper(1920.0, 1920, 3840.0, false), Some(Picture::Full));
        // The server had less than was asked, or nothing at all.
        assert_eq!(sharper(1536.0, 1920, 1900.0, false), Some(Picture::Full));
        assert_eq!(sharper(0.0, 320, 0.0, false), Some(Picture::Full));
        assert_eq!(sharper(f64::INFINITY, 1920, 9000.0, true), None);
    }

    #[test]
    fn a_month_and_a_length_are_put_in_words() {
        assert_eq!(length(65_000.0), "1:05");
        assert_eq!(month_name("nonsense"), "nonsense");
        assert!(month_name("2024-05").contains("2024"));
    }
}
