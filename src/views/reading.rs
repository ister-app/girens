//! Reading on an Ister server: the comics by series, the page of a series
//! with its volumes, and the viewer that turns the pages of a comic.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use girens_core::backend::Server;
use girens_core::covers;
use girens_ister::books::{Book, File, Format};
use girens_ister::IsterServer;
use girens_model::ItemId;
use gtk::{gdk, gio, glib};

use super::cover_box::Shape;
use super::COVER_WIDTH;
use crate::i18n::{gettext, gettext_f};
use crate::session::Session;
use crate::{images, runtime};

/// How a comic reader writes down where the user is; the other players
/// of Ister read and write the same.
const COMIC: &str = "ister-comic:v1";
/// How many series are asked for at a time.
const SERIES_PAGE: u32 = 100;
/// The widest a page of a comic is asked for, in pixels.
const PAGE_WIDTH: u32 = 1800;

/// A tile as the lists of items have them, for what is not an item: a
/// picture with rounded corners, a name and a line under it.
pub fn tile(
    title: &str,
    subtitle: Option<&str>,
    shape: Shape,
    image: Option<(ItemId, String)>,
    progress: Option<f64>,
) -> gtk::Button {
    let (width, height) = shape.size(COVER_WIDTH);
    let frame = gtk::Box::builder()
        .width_request(width)
        .height_request(height)
        .build();
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .build();
    let framed = gtk::Overlay::builder()
        .child(&frame)
        .overflow(gtk::Overflow::Hidden)
        .halign(gtk::Align::Center)
        .css_classes(["cover-picture", "tile-empty"])
        .build();
    framed.add_overlay(&picture);
    if let Some(progress) = progress.filter(|progress| *progress > 0.0 && *progress < 1.0) {
        let bar = gtk::ProgressBar::builder()
            .fraction(progress)
            .valign(gtk::Align::End)
            .css_classes(["osd"])
            .build();
        framed.add_overlay(&bar);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&framed);
    let name = gtk::Label::builder()
        .label(title)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(1)
        .xalign(0.0)
        .margin_top(6)
        .build();
    content.append(&name);
    let line = gtk::Label::builder()
        .label(subtitle.unwrap_or_default())
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(1)
        .xalign(0.0)
        .css_classes(["caption", "dim-label"])
        .build();
    content.append(&line);
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["flat", "cover-tile"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .build();
    if let (Some((key, thumb)), Some(server)) = (image, Session::current().server()) {
        glib::spawn_future_local(glib::clone!(
            #[weak]
            picture,
            async move {
                if let Some(texture) = images::cover(&server, key, &thumb, (width, height)).await {
                    picture.set_paintable(Some(&texture));
                }
            }
        ));
    }
    button
}

/// A box that lays tiles next to each other and wraps them.
fn tiles() -> gtk::FlowBox {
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

fn spinner() -> adw::Spinner {
    adw::Spinner::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .width_request(32)
        .height_request(32)
        .build()
}

/// The series of the comic library `library`.
pub fn comics_page(library: &str) -> gtk::Widget {
    let stack = gtk::Stack::new();
    let waiting = spinner();
    stack.add_child(&waiting);
    let list = tiles();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&list)
        .build();
    stack.add_child(&scrolled);
    let empty = adw::StatusPage::builder()
        .icon_name("girens-comic-symbolic")
        .title(gettext("No Comics"))
        .description(gettext("This library is empty."))
        .build();
    stack.add_child(&empty);

    let Some(server) = super::ister::server() else {
        stack.set_visible_child(&empty);
        return stack.upcast();
    };
    let library = library.to_owned();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        stack,
        #[weak]
        list,
        #[weak]
        scrolled,
        #[weak]
        empty,
        async move {
            let mut offset = 0;
            loop {
                let (server, library) = (server.clone(), library.clone());
                let asked = runtime::run(async move {
                    server.comic_series(&library, offset, SERIES_PAGE).await
                })
                .await;
                let (found, total) = match asked {
                    Ok(answer) => answer,
                    Err(err) => {
                        crate::notify::failure(&crate::messages::load_library(), &err);
                        break;
                    }
                };
                if found.is_empty() {
                    break;
                }
                offset += found.len() as u32;
                for series in found {
                    let year = series.year.map(|year| year.to_string());
                    let image = series
                        .cover
                        .clone()
                        .map(|cover| (ItemId::new(&series.id), cover));
                    let button = tile(&series.name, year.as_deref(), Shape::Poster, image, None);
                    button.set_action_name(Some("win.show-series"));
                    button.set_action_target_value(Some(&series.id.to_variant()));
                    list.insert(&button, -1);
                }
                stack.set_visible_child(&scrolled);
                if offset >= total {
                    break;
                }
            }
            if list.first_child().is_none() {
                stack.set_visible_child(&empty);
            }
        }
    ));
    stack.upcast()
}

/// What a volume says under its name: which one it is and how far the
/// user is.
fn volume_line(book: &Book) -> Option<String> {
    // Not when the book is named after it already.
    let named = book.item.title.to_lowercase().starts_with(&gettext("Volume {}").replace("{}", "").to_lowercase());
    let number = book.series_index.filter(|_| !named).map(|index| {
        let number = if index.fract() == 0.0 {
            format!("{index:.0}")
        } else {
            index.to_string()
        };
        gettext_f("Volume {}", &[&number])
    });
    let read = if book.finished {
        Some(gettext("Read"))
    } else {
        book.fraction
            .filter(|fraction| *fraction > 0.0)
            .map(|fraction| format!("{:.0}%", fraction * 100.0))
    };
    let line = girens_core::util::detail_line([number, read]);
    (!line.is_empty()).then_some(line)
}

/// The page of a series: what it is, and its volumes. `title` gets its
/// name for the header bar.
pub fn series_page(id: &str, title: &gtk::Label) -> gtk::Widget {
    let stack = gtk::Stack::new();
    let waiting = spinner();
    stack.add_child(&waiting);
    let Some(server) = super::ister::server() else {
        return stack.upcast();
    };

    let cover = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .build();
    let cover_frame = gtk::Overlay::builder()
        .child(&gtk::Box::builder().width_request(150).height_request(225).build())
        .overflow(gtk::Overflow::Hidden)
        .valign(gtk::Align::Start)
        .css_classes(["cover-picture", "tile-empty"])
        .build();
    cover_frame.add_overlay(&cover);
    let name = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .css_classes(["title-1"])
        .build();
    let details = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    let summary = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .lines(8)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .margin_top(6)
        .build();
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    words.append(&name);
    words.append(&details);
    words.append(&summary);
    let head = gtk::Box::builder()
        .spacing(18)
        .margin_top(24)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .build();
    head.append(&cover_frame);
    head.append(&words);
    let volumes = tiles();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&head);
    page.append(&volumes);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&adw::Clamp::builder().maximum_size(1000).child(&page).build())
        .build();
    stack.add_child(&scrolled);

    let id = id.to_owned();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        stack,
        #[weak]
        scrolled,
        // Nothing else holds the label: the header bar only follows it.
        #[strong]
        title,
        async move {
            let general = Session::current().server();
            let asked = {
                let id = id.clone();
                runtime::run(async move { server.series(&id).await }).await
            };
            let series = match asked {
                Ok(series) => series,
                Err(err) => {
                    crate::notify::failure(&crate::messages::load_item(), &err);
                    return;
                }
            };
            title.set_label(&series.name);
            name.set_label(&series.name);
            let count = series.books.len() as u32;
            details.set_label(&girens_core::util::detail_line([
                series.year.map(|year| year.to_string()),
                Some(crate::messages::volume( count)),
            ]));
            summary.set_label(series.summary.as_deref().unwrap_or_default());
            summary.set_visible(series.summary.is_some());
            for book in &series.books {
                let image = book
                    .item
                    .thumb
                    .clone()
                    .map(|thumb| (book.item.rating_key, thumb));
                let button = tile(
                    &book.item.title,
                    volume_line(book).as_deref(),
                    Shape::Poster,
                    image,
                    book.fraction,
                );
                button.set_action_name(Some("win.read-by-id"));
                button.set_action_target_value(Some(&book.item.rating_key.as_str().to_variant()));
                volumes.insert(&button, -1);
            }
            stack.set_visible_child(&scrolled);
            if let (Some(thumb), Some(general)) = (series.cover.clone(), general) {
                if let Some(texture) =
                    images::cover(&general, ItemId::new(&series.id), &thumb, Shape::Poster.size(COVER_WIDTH)).await
                {
                    cover.set_paintable(Some(&texture));
                }
            }
        }
    ));
    stack.upcast()
}

/// The values of a position a reader wrote down as `<kind>;key=value;…`,
/// when it is of this kind.
pub fn position(location: Option<&str>, kind: &str) -> Option<Vec<(String, String)>> {
    let rest = location?.strip_prefix(kind)?.strip_prefix(';')?;
    Some(
        rest.split(';')
            .filter_map(|part| part.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect(),
    )
}

/// The value of `key` in what [`position`] gave.
pub fn value<'a>(position: &'a [(String, String)], key: &str) -> Option<&'a str> {
    position
        .iter()
        .find(|(known, _)| known == key)
        .map(|(_, value)| value.as_str())
}

/// The page a comic of `pages` pages opens at.
fn first_page(book: &Book, pages: u32) -> u32 {
    if book.finished || pages == 0 {
        return 0;
    }
    let written = position(book.location.as_deref(), COMIC)
        .and_then(|position| value(&position, "page")?.parse::<u32>().ok());
    let page = written.unwrap_or_else(|| {
        // Written down by another reader: the part of the book it was at.
        (book.fraction.unwrap_or(0.0) * f64::from(pages)) as u32
    });
    page.min(pages - 1)
}

/// What the viewer of a comic works with.
struct Comic {
    /// None while there is no server: a kept comic is read without one.
    server: Option<IsterServer>,
    general: Option<Server>,
    book: Book,
    file: File,
    pages: u32,
    page: Cell<u32>,
    right_to_left: Cell<bool>,
    picture: gtk::Picture,
    counter: gtk::Label,
    slider: gtk::Scale,
    /// Whether the slider is moved by the viewer itself.
    sliding: Cell<bool>,
    /// The position that is still to be written down.
    unsaved: RefCell<Option<glib::SourceId>>,
}

impl Comic {
    /// Where the picture of a page is kept, fetching it when it is not there.
    async fn fetch(&self, index: u32) -> Option<std::path::PathBuf> {
        // A kept comic has its pages here, as they are.
        if let Some(page) = girens_core::shelf::page(&self.file.id, index) {
            return Some(page);
        }
        let (server, general) = (self.server.as_ref()?, self.general.as_ref()?);
        let name = format!("page{index}w{PAGE_WIDTH}");
        let target = covers::photo_target(general, &self.file.id, &name);
        let url = server.comic_page_url(&self.file.node_url, &self.file.id, index, Some(PAGE_WIDTH));
        let file = target.clone();
        let fetched = runtime::run(async move { covers::fetch_url(url, &file).await }).await;
        match fetched {
            Ok(()) => Some(target),
            Err(err) => {
                log::warn!("Could not download page {index} of a comic: {err}");
                None
            }
        }
    }

    /// Shows page `index`, from 0.
    fn show(self: &Rc<Self>, index: u32) {
        let index = index.min(self.pages.saturating_sub(1));
        self.page.set(index);
        self.counter.set_label(&gettext_f(
            "{0} of {1}",
            &[&(index + 1).to_string(), &self.pages.to_string()],
        ));
        self.sliding.set(true);
        self.slider.set_value(f64::from(index + 1));
        self.sliding.set(false);
        let comic = self.clone();
        glib::spawn_future_local(async move {
            let Some(path) = comic.fetch(index).await else {
                if comic.page.get() == index {
                    crate::notify::message(&gettext("Could not load the page"));
                }
                return;
            };
            let texture = gio::spawn_blocking(move || gdk::Texture::from_filename(path).ok())
                .await
                .ok()
                .flatten();
            if comic.page.get() != index {
                return;
            }
            if let Some(texture) = texture {
                comic.picture.set_paintable(Some(&texture));
            }
            // The next one is ready when the user turns the page.
            if index + 1 < comic.pages {
                let _ = comic.fetch(index + 1).await;
            }
        });
        self.save_soon();
    }

    /// Goes `by` pages on, in reading order.
    fn turn(self: &Rc<Self>, by: i32) {
        let page = i64::from(self.page.get()) + i64::from(by);
        if page >= 0 && page < i64::from(self.pages) {
            self.show(page as u32);
        }
    }

    /// Writes down where the user is, once they stay on a page a moment.
    fn save_soon(self: &Rc<Self>) {
        if let Some(waiting) = self.unsaved.take() {
            waiting.remove();
        }
        let comic = self.clone();
        let source = glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
            comic.unsaved.take();
            comic.save();
        });
        self.unsaved.replace(Some(source));
    }

    fn save(&self) {
        let page = self.page.get();
        let fraction = f64::from(page + 1) / f64::from(self.pages.max(1));
        let location = format!("{COMIC};page={page};pct={fraction:.6}");
        save_position(self.server.clone(), self.book.item.rating_key, location, fraction);
    }
}

/// Writes down where the user is in a book: on this device when the book
/// is kept here, and at the server when there is one. What the server did
/// not hear is told when the book is opened with it again.
pub fn save_position(server: Option<IsterServer>, book: ItemId, location: String, fraction: f64) {
    let id = book.to_string();
    let kept = girens_core::shelf::note_position(&id, &location, fraction, false);
    let Some(server) = server else {
        return;
    };
    glib::spawn_future_local(async move {
        let place = location.clone();
        let saved = runtime::run(async move {
            server.set_reading_progress(book, &place, fraction).await
        })
        .await;
        match saved {
            Ok(()) if kept => {
                girens_core::shelf::note_position(&id, &location, fraction, true);
            }
            Ok(()) => {}
            Err(err) => log::warn!("Could not write down where the book is read: {err}"),
        }
    });
}

/// A kept book as the readers want it, from what is written down about it.
fn kept_book(file: &str, note: &girens_core::shelf::Note) -> Book {
    Book {
        item: girens_model::model::Item {
            rating_key: ItemId::new(&note.book),
            key: note.book.clone(),
            kind: girens_model::model::ItemKind::Album,
            title: note.title.clone(),
            parent_title: note.author.clone(),
            ..Default::default()
        },
        series: None,
        series_index: None,
        files: vec![File {
            id: file.to_owned(),
            node_url: note.node.clone(),
            format: if note.pages.is_some() { Format::Cbz } else { Format::Epub },
            pages: note.pages,
            read_aloud: note.read_aloud,
        }],
        listens: false,
        location: note.location.clone(),
        fraction: note.progress,
        finished: false,
        right_to_left: note.right_to_left,
    }
}

/// The button that keeps what is read on this device, or lets it go.
fn keep_button(server: Option<IsterServer>, book: &Book, file: &File) -> gtk::ToggleButton {
    let kept = girens_core::shelf::note(&file.id).is_some();
    let button = gtk::ToggleButton::builder()
        .icon_name("folder-download-symbolic")
        .active(kept)
        .build();
    let tell = |button: &gtk::ToggleButton| {
        button.set_tooltip_text(Some(&if button.is_active() {
            gettext("Kept on this device; press to remove it")
        } else {
            gettext("Keep on this device")
        }));
    };
    tell(&button);
    // Without the server there is nothing to fetch; removing still works.
    button.set_sensitive(kept || server.is_some());
    let (book, file) = (book.clone(), file.clone());
    // Set while the button is put back by the code itself.
    let quiet = Rc::new(Cell::new(false));
    button.connect_toggled(move |button| {
        tell(button);
        if quiet.get() {
            return;
        }
        if !button.is_active() {
            girens_core::shelf::forget(&file.id);
            crate::notify::message(&gettext("Removed from this device"));
            button.set_sensitive(server.is_some());
            return;
        }
        let Some(server) = server.clone() else {
            return;
        };
        button.set_sensitive(false);
        let (book, file) = (book.clone(), file.clone());
        let quiet = quiet.clone();
        let button = button.clone();
        glib::spawn_future_local(async move {
            let author = book.item.parent_title.clone();
            let kept = if file.format == Format::Epub {
                let epub = girens_core::shelf::Epub {
                    book: book.item.rating_key.to_string(),
                    file: file.id.clone(),
                    node: file.node_url.clone(),
                    title: book.item.title.clone(),
                    author,
                    read_aloud: file.read_aloud,
                    location: book.location.clone(),
                    progress: book.fraction,
                };
                runtime::run(async move { girens_core::shelf::keep_epub(&server, epub).await }).await
            } else {
                let comic = girens_core::shelf::ComicToKeep {
                    book: book.item.rating_key.to_string(),
                    file: file.id.clone(),
                    node: file.node_url.clone(),
                    title: book.item.title.clone(),
                    author,
                    right_to_left: book.right_to_left,
                    location: book.location.clone(),
                    progress: book.fraction,
                };
                girens_core::shelf::keep_comic(&server, comic).await
            };
            button.set_sensitive(true);
            match kept {
                Ok(()) => crate::notify::message(&crate::messages::kept_on_device()),
                Err(err) => {
                    crate::notify::failure(&crate::messages::keep_on_device(), &err);
                    quiet.set(true);
                    button.set_active(false);
                    quiet.set(false);
                }
            }
        });
    });
    button
}

/// The viewer of the comic in `file` of `book`; `tools` gets what goes in
/// the header bar.
async fn comic(
    server: Option<IsterServer>,
    general: Option<Server>,
    book: Book,
    file: File,
    tools: &gtk::Box,
) -> gtk::Widget {
    let known = girens_core::shelf::pages(&file.id).or(file.pages.filter(|pages| *pages > 0));
    let pages = match (known, server.clone()) {
        (Some(pages), _) => pages,
        (None, Some(server)) => {
            let (node, id) = (file.node_url.clone(), file.id.clone());
            runtime::run(async move { server.comic_manifest(&node, &id).await })
                .await
                .map(|manifest| manifest.pages())
                .unwrap_or(0)
        }
        (None, None) => 0,
    };
    if pages == 0 {
        return adw::StatusPage::builder()
            .icon_name("girens-comic-symbolic")
            .title(gettext("Nothing to Read"))
            .description(gettext("The server found no pages in this comic."))
            .build()
            .upcast();
    }

    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(true)
        .hexpand(true)
        .vexpand(true)
        .build();
    let slider = gtk::Scale::builder()
        .adjustment(&gtk::Adjustment::new(1.0, 1.0, f64::from(pages), 1.0, 10.0, 0.0))
        .hexpand(true)
        .round_digits(0)
        .build();
    let counter = gtk::Label::builder().css_classes(["numeric"]).build();
    let state = Rc::new(Comic {
        right_to_left: Cell::new(book.right_to_left),
        page: Cell::new(0),
        server,
        general,
        file,
        pages,
        picture: picture.clone(),
        counter: counter.clone(),
        slider: slider.clone(),
        sliding: Cell::new(false),
        unsaved: RefCell::new(None),
        book,
    });

    // The bar under the page: back, where the user is, forward.
    let previous = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(gettext("Previous page"))
        .css_classes(["flat"])
        .build();
    let next = gtk::Button::builder()
        .icon_name("go-next-symbolic")
        .tooltip_text(gettext("Next page"))
        .css_classes(["flat"])
        .build();
    let bar = gtk::Box::builder()
        .spacing(6)
        .margin_start(12)
        .margin_end(12)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    bar.append(&previous);
    bar.append(&slider);
    bar.append(&counter);
    bar.append(&next);
    // The arrows point the way the pages turn.
    let direct = glib::clone!(
        #[weak]
        slider,
        #[weak]
        previous,
        #[weak]
        next,
        move |right_to_left: bool| {
            slider.set_inverted(right_to_left);
            let (back, on) = if right_to_left {
                ("go-next-symbolic", "go-previous-symbolic")
            } else {
                ("go-previous-symbolic", "go-next-symbolic")
            };
            previous.set_icon_name(back);
            next.set_icon_name(on);
            let bar = previous.parent().and_downcast::<gtk::Box>();
            if let Some(bar) = bar {
                // Back is at the side the pages come from.
                if right_to_left {
                    bar.reorder_child_after(&previous, Some(&next));
                    bar.reorder_child_after(&next, gtk::Widget::NONE);
                } else {
                    bar.reorder_child_after(&previous, gtk::Widget::NONE);
                    bar.reorder_child_after(&next, bar.last_child().as_ref());
                }
            }
        }
    );
    direct(state.right_to_left.get());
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
    slider.connect_value_changed(glib::clone!(
        #[strong]
        state,
        move |slider| {
            if !state.sliding.get() {
                state.show(slider.value().round().max(1.0) as u32 - 1);
            }
        }
    ));

    // In the header bar: which way the pages turn.
    let direction = gtk::ToggleButton::builder()
        .icon_name("format-text-direction-rtl-symbolic")
        .tooltip_text(gettext("Read from right to left"))
        .active(state.right_to_left.get())
        .build();
    direction.connect_toggled(glib::clone!(
        #[strong]
        state,
        move |button| {
            let right_to_left = button.is_active();
            state.right_to_left.set(right_to_left);
            direct(right_to_left);
            // For this user, for the whole series, on all their devices.
            if let (Some((series, _)), Some(server)) =
                (state.book.series.clone(), state.server.clone())
            {
                glib::spawn_future_local(async move {
                    let saved = runtime::run(async move {
                        server.set_series_direction(&series, Some(right_to_left)).await
                    })
                    .await;
                    if let Err(err) = saved {
                        log::warn!("Could not write down the reading direction: {err}");
                    }
                });
            }
        }
    ));
    tools.append(&direction);

    let view = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .focusable(true)
        .css_classes(["comic-reader"])
        .build();
    view.append(&picture);
    view.append(&bar);

    // A click on a side of the page turns it that way.
    let click = gtk::GestureClick::new();
    click.connect_released(glib::clone!(
        #[strong]
        state,
        #[weak]
        picture,
        move |_, _, x, _| {
            let width = f64::from(picture.width());
            let on_the_right = x > width / 2.0;
            let forward = on_the_right != state.right_to_left.get();
            state.turn(if forward { 1 } else { -1 });
        }
    ));
    picture.add_controller(click);

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        state,
        move |_, key, _, _| {
            let sideways = if state.right_to_left.get() { -1 } else { 1 };
            match key {
                gdk::Key::Right | gdk::Key::KP_Right => state.turn(sideways),
                gdk::Key::Left | gdk::Key::KP_Left => state.turn(-sideways),
                gdk::Key::space | gdk::Key::Page_Down | gdk::Key::Down => state.turn(1),
                gdk::Key::BackSpace | gdk::Key::Page_Up | gdk::Key::Up => state.turn(-1),
                gdk::Key::Home => state.show(0),
                gdk::Key::End => state.show(state.pages - 1),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    view.add_controller(keys);
    view.connect_map(|view| {
        view.grab_focus();
    });
    // Leaving the page writes down where the user is at once.
    view.connect_unmap(glib::clone!(
        #[strong]
        state,
        move |_| {
            if let Some(waiting) = state.unsaved.take() {
                waiting.remove();
                state.save();
            }
        }
    ));

    let start = first_page(&state.book, pages);
    state.show(start);
    view.upcast()
}

/// The page that reads the book `book`: a viewer for a comic, the reader
/// for an e-book. `title` gets its name and `tools` what goes in the
/// header bar.
pub fn reader_page(book: ItemId, title: &gtk::Label, tools: &gtk::Box) -> gtk::Widget {
    let holder = adw::Bin::builder().child(&spinner()).build();
    // Neither is there without a connection; a kept book is read anyway.
    let (server, general) = (super::ister::server(), Session::current().server());
    glib::spawn_future_local(glib::clone!(
        #[weak]
        holder,
        // Nothing else holds the label: the header bar only follows it.
        #[strong]
        title,
        #[weak]
        tools,
        async move {
            let id = book.to_string();
            let kept = girens_core::shelf::all()
                .into_iter()
                .find(|(_, note)| note.book == id);
            let asked = match server.clone() {
                Some(server) => {
                    // Where the user got to without the server is told to
                    // it first.
                    let behind = girens_core::shelf::pending(&id);
                    let told = id.clone();
                    runtime::run(async move {
                        if let Some((location, progress)) = behind {
                            if server.set_reading_progress(book, &location, progress).await.is_ok() {
                                girens_core::shelf::note_position(&told, &location, progress, true);
                            }
                        }
                        server.book_to_read(book).await
                    })
                    .await
                }
                None => Err(girens_model::Error::Server("there is no server".into())),
            };
            let book = match (asked, kept) {
                (Ok(book), _) => book,
                // The server is not there: what is kept is read as it is.
                (Err(_), Some((file, note))) => kept_book(&file, &note),
                (Err(err), None) => {
                    crate::notify::failure(&crate::messages::load_item(), &err);
                    return;
                }
            };
            title.set_label(&book.item.title);
            // An e-book is read as text; a comic or a pdf by its pages.
            let file = book
                .files
                .iter()
                .find(|file| file.format == Format::Epub)
                .or_else(|| {
                    book.files
                        .iter()
                        .find(|file| matches!(file.format, Format::Cbz | Format::Pdf))
                })
                .cloned();
            // A kept file goes before another of the same book.
            let file = book
                .files
                .iter()
                .find(|file| girens_core::shelf::note(&file.id).is_some())
                .cloned()
                .or(file);
            if let Some(file) = &file {
                tools.append(&keep_button(server.clone(), &book, file));
            }
            let view = match file {
                Some(file) if file.format == Format::Epub => {
                    super::epub::reader(server, book, file, &tools).await
                }
                Some(file) => comic(server, general, book, file, &tools).await,
                None => adw::StatusPage::builder()
                    .icon_name("girens-book-symbolic")
                    .title(gettext("Nothing to Read"))
                    .description(crate::messages::book_has_no_file_can())
                    .build()
                    .upcast(),
            };
            holder.set_child(Some(&view));
        }
    ));
    holder.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_is_read_by_its_kind() {
        let written = position(Some("ister-comic:v1;page=12;pct=0.500000"), COMIC).unwrap();
        assert_eq!(value(&written, "page"), Some("12"));
        assert_eq!(value(&written, "pct"), Some("0.500000"));
        assert!(position(Some("ister:v1;spine=a"), COMIC).is_none());
        assert!(position(None, COMIC).is_none());
    }
}
