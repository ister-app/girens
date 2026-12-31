//! A cover tile: poster, title, watched badge, progress and context menu.

use girens_model::ItemId;
use std::cell::{Cell, RefCell};

use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::prelude::*;
use gtk::{gdk, gio, glib, CompositeTemplate};

use crate::i18n::gettext;
use crate::images;
use crate::session::Session;

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/cover_box.ui")]
    pub struct CoverBox {
        #[template_child]
        pub _title_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _subtitle_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _progress_bar: TemplateChild<gtk::ProgressBar>,
        #[template_child]
        pub _watched_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _cover_image: TemplateChild<gtk::Picture>,
        #[template_child]
        pub _cover_frame: TemplateChild<gtk::Box>,
        #[template_child]
        pub _placeholder_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub popover_menu: TemplateChild<gtk::PopoverMenu>,
        #[template_child]
        pub _downloaded_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _menu_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _play_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _picture_frame: TemplateChild<gtk::Overlay>,
        /// In a row every picture is as high as the next, and as wide as
        /// its shape asks; in a grid every tile is as wide as the next.
        pub by_height: Cell<bool>,
        #[template_child]
        pub _long_press: TemplateChild<gtk::GestureLongPress>,
        #[template_child]
        pub _right_click: TemplateChild<gtk::GestureClick>,
        /// Inside a show page episodes show their own still and no link back.
        pub in_show_view: Cell<bool>,
        pub stills: Cell<bool>,
        /// The shape of the picture of the item on show.
        pub shape: Cell<Shape>,
        /// Told whether the picture of a video turned out to be wider than
        /// tall, once it is loaded; see [`CoverBox::connect_picture_loaded`].
        pub on_picture_loaded: RefCell<Option<Box<dyn Fn(bool)>>>,
        pub image_task: RefCell<Option<glib::JoinHandle<()>>>,
        /// The item on show, kept for the context menu.
        pub item: RefCell<Option<Item>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CoverBox {
        const NAME: &'static str = "cover_box";
        type Type = super::CoverBox;
        type ParentType = gtk::Button;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for CoverBox {
        fn constructed(&self) {
            self.parent_constructed();
            let cover = self.obj();

            // The line under the name can be a link to the artist, whose
            // key is its address.
            self._subtitle_label.connect_activate_link(|label, artist| {
                let _ = label.activate_action("win.show-artist-by-id", Some(&artist.to_variant()));
                glib::Propagation::Stop
            });

            self._long_press.connect_pressed(glib::clone!(
                #[weak]
                cover,
                move |gesture, x, y| {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    cover.show_menu(x, y);
                }
            ));
            // Reached from the keyboard only: the tile is a button itself and
            // takes every click on it, so its menu button never sees one.
            self._menu_button.connect_clicked(glib::clone!(
                #[weak]
                cover,
                move |_| cover.show_menu_at_button()
            ));
            self._play_button.connect_clicked(glib::clone!(
                #[weak]
                cover,
                move |_| cover.play()
            ));
            // Claiming a press on the menu button keeps the tile from
            // activating; the menu opens on release, like any button.
            let menu_click = gtk::GestureClick::new();
            menu_click.set_propagation_phase(gtk::PropagationPhase::Capture);
            menu_click.connect_pressed(glib::clone!(
                #[weak]
                cover,
                move |gesture, _, x, y| {
                    if cover.is_on_menu_button(x, y) || cover.is_on_play_button(x, y) {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                    }
                }
            ));
            menu_click.connect_released(glib::clone!(
                #[weak]
                cover,
                move |_, _, x, y| {
                    if cover.is_on_menu_button(x, y) {
                        cover.show_menu_at_button();
                    } else if cover.is_on_play_button(x, y) {
                        cover.play();
                    }
                }
            ));
            cover.add_controller(menu_click);
            self._right_click.connect_released(glib::clone!(
                #[weak]
                cover,
                move |gesture, _, x, y| {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    cover.show_menu(x, y);
                }
            ));
        }

        fn dispose(&self) {
            self.obj().unbind();
        }
    }

    impl WidgetImpl for CoverBox {}
    impl ButtonImpl for CoverBox {}
}

glib::wrapper! {
    pub struct CoverBox(ObjectSubclass<imp::CoverBox>)
        @extends gtk::Button, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for CoverBox {
    fn default() -> Self {
        glib::Object::new()
    }
}

/// The shape of the picture on a tile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shape {
    /// Taller than wide, like the poster of a film.
    #[default]
    Poster,
    /// Like the cover of an album.
    Square,
    /// A frame of a video. The tile is wider than the others, or little of
    /// the frame would be left.
    Wide,
}

impl Shape {
    /// Width and height of the picture on a tile of the usual `width`.
    pub fn size(self, width: i32) -> (i32, i32) {
        match self {
            Shape::Poster => (width, width * 3 / 2),
            Shape::Square => (width, width),
            Shape::Wide => (width * 8 / 5, width * 9 / 10),
        }
    }

    /// Width and height of a picture that is `height` high.
    pub fn size_for_height(self, height: i32) -> (i32, i32) {
        match self {
            Shape::Poster => (height * 2 / 3, height),
            Shape::Square => (height, height),
            Shape::Wide => (height * 16 / 9, height),
        }
    }

    /// The size to fetch a picture of this shape in: enough for a tile of
    /// the usual size in a row or a grid.
    pub fn fetch_size(self) -> (i32, i32) {
        match self {
            Shape::Wide => (352, 198),
            shape => shape.size(super::COVER_WIDTH),
        }
    }
}

/// What a tile shows for an item of each kind.
struct Presentation {
    title: String,
    subtitle: Option<String>,
    /// The artist the line under the name leads to.
    link: Option<ItemId>,
    shape: Shape,
    /// `win.` action and its rating key.
    action: Option<(&'static str, ItemId)>,
    /// Cache key and server path of the image.
    image: Option<(ItemId, String)>,
}

/// The shape of the tile of `item`; see [`present`].
pub fn shape_of(item: &Item, stills: bool) -> Shape {
    present(item, false, stills).shape
}

/// With `stills` an episode outside its show has its own picture, not the
/// poster of the show.
fn present(item: &Item, in_show_view: bool, stills: bool) -> Presentation {
    let year = || item.year.map(|year| year.to_string());
    let parent = || item.parent_title.clone().unwrap_or_default();
    let own_image = || item.thumb.clone().map(|thumb| (item.rating_key, thumb));
    // Among stills, what has a wide picture of its own is shown by that.
    let backdrop = stills
        && item.art.is_some()
        && matches!(item.kind, ItemKind::Movie | ItemKind::Show | ItemKind::Season);

    let (title, subtitle, shape) = match item.kind {
        // Among the episodes of its own season an episode is told by its
        // own name and picture; elsewhere by those of its show.
        ItemKind::Episode if in_show_view => (item.title.clone(), item.season_episode(), Shape::Wide),
        ItemKind::Episode => (
            item.grandparent_title.clone().unwrap_or_default(),
            Some(match item.season_episode() {
                Some(number) => format!("{number} - {}", item.title),
                None => item.title.clone(),
            }),
            if stills { Shape::Wide } else { Shape::Poster },
        ),
        ItemKind::Season => (parent(), Some(crate::util::season_name(item)), Shape::Poster),
        // A book comes as an album, with a cover that stands upright; it is
        // told by its own name, with who wrote it under it.
        ItemKind::Album if item.rating_key.as_str().starts_with("book-") => {
            (item.title.clone(), item.parent_title.clone(), Shape::Poster)
        }
        ItemKind::Album => (item.title.clone(), item.parent_title.clone(), Shape::Square),
        // A chapter stands for its book: the book by name, with the
        // chapter that plays under it.
        ItemKind::Track if item.rating_key.as_str().starts_with("chapter-") => (
            item.parent_title.clone().unwrap_or_else(|| item.title.clone()),
            Some(item.title.clone()),
            Shape::Poster,
        ),
        ItemKind::Track => (
            item.title.clone(),
            item.performers().or_else(|| item.parent_title.clone()),
            Shape::Square,
        ),
        // How much there is in a playlist, as far as the server told.
        ItemKind::Playlist => (
            item.title.clone(),
            item.leaf_count
                .filter(|count| *count > 0)
                .map(|count| crate::i18n::ngettext_f("{} item", "{} items", count)),
            Shape::Square,
        ),
        ItemKind::Artist | ItemKind::Photo => (item.title.clone(), None, Shape::Square),
        _ if backdrop => (item.title.clone(), year(), Shape::Wide),
        _ => (item.title.clone(), year(), Shape::Poster),
    };
    let shape = if backdrop { Shape::Wide } else { shape };

    // Who made an album or a track, or wrote a book, is one click away.
    let link = match item.kind {
        ItemKind::Album => item.parent_rating_key,
        ItemKind::Track => item.grandparent_rating_key,
        _ => None,
    };

    let action = match item.kind {
        // Among the episodes that follow what plays, an episode plays.
        ItemKind::Episode if in_show_view => Some(("win.play-item", item.rating_key)),
        // A chapter stands for its book, which is what it opens: a book
        // is taken as a whole.
        ItemKind::Track if item.rating_key.as_str().starts_with("chapter-") && item.parent_rating_key.is_some() => {
            item.parent_rating_key.map(|book| ("win.show-album-by-id", book))
        }
        ItemKind::Clip | ItemKind::Track => Some(("win.play-item", item.rating_key)),
        // A film, a season and an episode have a page, as a show has: what
        // it is about and who is in it.
        ItemKind::Movie | ItemKind::Episode | ItemKind::Season => {
            Some(("win.show-show-by-id", item.rating_key))
        }
        ItemKind::Playlist => Some(("win.show-playlist-by-id", item.rating_key)),
        ItemKind::Photo if item.is_photo_album() => {
            Some(("win.show-photo-album-by-id", item.rating_key))
        }
        ItemKind::Photo => Some(("win.show-photo-by-id", item.rating_key)),
        ItemKind::Show => Some(("win.show-show-by-id", item.rating_key)),
        ItemKind::Artist => Some(("win.show-artist-by-id", item.rating_key)),
        ItemKind::Album => Some(("win.show-album-by-id", item.rating_key)),
        _ => None,
    };

    let image = match item.kind {
        ItemKind::Playlist => item
            .composite
            .clone()
            .map(|composite| (item.rating_key, composite))
            .or_else(own_image),
        // Outside a show page an episode is shown with the poster of its
        // show, unless it is to have its own picture.
        ItemKind::Episode if !in_show_view && !stills => item
            .grandparent_rating_key
            .zip(item.grandparent_thumb.clone())
            .or_else(own_image),
        _ if backdrop => item.art.clone().map(|art| (item.rating_key, art)),
        _ => own_image(),
    };

    Presentation {
        title,
        subtitle,
        link,
        shape,
        action,
        image,
    }
}

/// What can be done with `item`, for the menu of its tile, of its row and
/// of its page: the same everywhere.
/// Whether `item` is a book with nothing to listen to: one to read.
fn only_read(item: &Item) -> bool {
    item.rating_key.as_str().starts_with("book-") && item.leaf_count == Some(0)
}

/// How far the user is in `item`, between nothing and all of it: the place
/// in a film or an episode, the part that was played of a show, a season or
/// an album. `None` where there is nothing to show of that.
pub fn progress(item: &Item) -> Option<f64> {
    // Of a book the server tells how far the user is in all of it.
    if let Some(progress) = item.progress {
        return Some(progress.clamp(0.0, 1.0)).filter(|progress| *progress > 0.0);
    }
    if matches!(item.kind, ItemKind::Movie | ItemKind::Episode | ItemKind::Clip | ItemKind::Track) {
        return match (item.view_offset, item.duration) {
            (offset, Some(duration)) if offset > 0 && duration > 0 => {
                Some((offset as f64 / duration as f64).min(1.0))
            }
            _ => None,
        };
    }
    match (item.viewed_leaf_count, item.leaf_count) {
        (Some(viewed), Some(total)) if viewed > 0 && viewed < total => {
            Some(f64::from(viewed) / f64::from(total))
        }
        _ => None,
    }
}

pub fn menu(item: &Item, in_show_view: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    let new_section = || {
        let section = gio::Menu::new();
        menu.append_section(None, &section);
        section
    };
    // Labels are passed translated: xgettext only finds literal
    // `gettext("…")` calls.
    let add = |section: &gio::Menu, label: &str, action: &str, key: ItemId| {
        let entry = gio::MenuItem::new(Some(label), None);
        entry.set_action_and_target_value(Some(action), Some(&key.as_str().to_variant()));
        section.append_item(&entry);
    };
    let photo = item.kind == ItemKind::Photo;
    let playlist = item.kind == ItemKind::Playlist;
    let many = matches!(
        item.kind,
        ItemKind::Album | ItemKind::Artist | ItemKind::Show | ItemKind::Season | ItemKind::Playlist
    );
    let watched = item.is_watched();
    let started = item.view_offset != 0 || item.viewed_leaf_count.is_some_and(|seen| seen > 0);
    let book = item.rating_key.as_str().starts_with("book-");

    // Playing it.
    let play = new_section();
    if !photo && !only_read(item) {
        add(&play, &gettext("Play"), "win.play-item", item.rating_key);
        // A book or a podcast is followed in its order.
        let followed = ["book-", "podcast-"]
            .iter()
            .any(|prefix| item.rating_key.as_str().starts_with(prefix));
        if many && !followed {
            add(&play, &gettext("Shuffle"), "win.shuffle-by-id", item.rating_key);
        }
        if matches!(item.kind, ItemKind::Episode | ItemKind::Movie) && item.view_offset != 0 {
            add(
                &play,
                &gettext("Start from the beginning"),
                "win.play-item-from-beginning",
                item.rating_key,
            );
        }
        if !playlist && crate::player::can_enqueue() {
            add(&play, &gettext("Play next"), "win.queue-next-by-id", item.rating_key);
            add(
                &play,
                &gettext("Add to play queue"),
                "win.queue-add-by-id",
                item.rating_key,
            );
        }
    }

    // Where it belongs.
    let places = new_section();
    match item.kind {
        ItemKind::Album if !book => {
            if let Some(artist) = item.parent_rating_key {
                add(&places, &gettext("Go to artist view"), "win.show-artist-by-id", artist);
            }
        }
        ItemKind::Track => {
            if let Some(album) = item.parent_rating_key {
                add(&places, &gettext("Go to album view"), "win.show-album-by-id", album);
            }
            if let Some(artist) = item.grandparent_rating_key {
                add(&places, &gettext("Go to artist view"), "win.show-artist-by-id", artist);
            }
            for guest in &item.guests {
                let label = format!("{}: {}", gettext("Go to artist view"), guest.title);
                add(&places, &label, "win.show-artist-by-id", guest.rating_key);
            }
        }
        ItemKind::Episode if !in_show_view => {
            add(&places, &gettext("Go to episode"), "win.show-show-by-id", item.rating_key);
            if let Some(show) = item.grandparent_rating_key {
                add(&places, &gettext("Go to show view"), "win.show-show-by-id", show);
            }
        }
        ItemKind::Episode => {
            add(&places, &gettext("Go to episode"), "win.show-show-by-id", item.rating_key);
        }
        ItemKind::Season if !in_show_view => {
            if let Some(show) = item.parent_rating_key {
                add(&places, &gettext("Go to show view"), "win.show-show-by-id", show);
            }
        }
        _ => {}
    }

    // What the server keeps of it.
    let state = new_section();
    if !photo && !playlist {
        if !watched || item.view_offset != 0 {
            add(
                &state,
                &gettext("Mark as Played"),
                "win.mark-as-played-by-id",
                item.rating_key,
            );
        }
        if watched || started {
            add(
                &state,
                &gettext("Mark as Unplayed"),
                "win.mark-as-unplayed-by-id",
                item.rating_key,
            );
        }
        add(
            &state,
            &gettext("Add to playlist…"),
            "win.add-to-playlist-by-id",
            item.rating_key,
        );
    }
    let offline = crate::sync::Sync::current().is_downloaded(item.rating_key);
    // Photos are looked at, not kept offline.
    let can_download = crate::session::Session::current().can_download();
    if !offline && can_download && !photo {
        add(&state, &gettext("Sync"), "win.sync-by-id", item.rating_key);
    }

    let more = new_section();
    if item.rating_key.as_str().starts_with("podcast-") && super::ister::server().is_some() {
        // The other order than the one the episodes are in now.
        match item.newest_first {
            Some(true) => add(
                &more,
                &gettext("Oldest Episodes First"),
                "win.podcast-oldest-first-by-id",
                item.rating_key,
            ),
            Some(false) => add(
                &more,
                &gettext("Newest Episodes First"),
                "win.podcast-newest-first-by-id",
                item.rating_key,
            ),
            None => {}
        }
        add(
            &more,
            &gettext("Unfollow…"),
            "win.unfollow-podcast-by-id",
            item.rating_key,
        );
    }
    if super::ister::has_history(item.rating_key) {
        add(&more, &gettext("Play history…"), "win.history-by-id", item.rating_key);
    }
    if super::ister::has_artwork(item.rating_key) {
        add(&more, &gettext("Choose artwork…"), "win.artwork-by-id", item.rating_key);
    }
    if super::ister::has_refresh(item.rating_key) {
        add(&more, &gettext("Fetch details again"), "win.fetch-details-by-id", item.rating_key);
    }
    if super::ister::has_file_diagnostics(item.rating_key) {
        add(&more, &gettext("File on the server…"), "win.diagnose-by-id", item.rating_key);
    }
    // What another player of the user can be told to start.
    if crate::remote::Link::tied()
        && matches!(
            item.kind,
            ItemKind::Movie
                | ItemKind::Show
                | ItemKind::Season
                | ItemKind::Episode
                | ItemKind::Album
                | ItemKind::Track
        )
    {
        add(
            &more,
            &gettext("Play on another device…"),
            "win.play-on-by-id",
            item.rating_key,
        );
    }
    menu
}

impl CoverBox {
    pub fn new(in_show_view: bool) -> Self {
        let cover = Self::default();
        cover.set_in_show_view(in_show_view);
        cover
    }

    /// Whether the tile is among the episodes of one season, which changes
    /// how the next episode it is given is shown.
    pub fn set_in_show_view(&self, in_show_view: bool) {
        self.imp().in_show_view.set(in_show_view);
    }

    /// Whether the next episode it is given is shown with its own picture,
    /// also outside its show.
    pub fn set_stills(&self, stills: bool) {
        self.imp().stills.set(stills);
    }

    /// Has `callback` told, whenever the picture of a film or clip is
    /// loaded, whether it is wider than tall: a frame instead of a poster.
    pub fn connect_picture_loaded(&self, callback: impl Fn(bool) + 'static) {
        self.imp().on_picture_loaded.replace(Some(Box::new(callback)));
    }

    /// Gives the picture the size for tiles of `width`. With `wide`, what
    /// would be a poster is a frame of a video.
    pub fn resize(&self, width: i32, wide: bool) {
        let imp = self.imp();
        let shape = match imp.shape.get() {
            Shape::Poster if wide => Shape::Wide,
            shape => shape,
        };
        // In a row the height is a fifth more than the width of a tile in
        // a grid: a poster is narrower there, a still wider.
        let (width, height) = if imp.by_height.get() {
            shape.size_for_height(super::list::row_height(width))
        } else {
            shape.size(width)
        };
        imp._cover_frame.set_size_request(width, height);
        self.place_menu_button();
    }

    /// Puts the button for the menu in the corner of the picture. Of a
    /// round picture the corner is cut off, so there it moves inward until
    /// the whole of it lies on the circle.
    fn place_menu_button(&self) {
        /// Half the width of the button.
        const BUTTON: f64 = 17.0;
        let imp = self.imp();
        let margin = if imp._picture_frame.has_css_class("round") {
            let radius = f64::from(imp._cover_frame.width_request()) / 2.0;
            // On the diagonal the button is the furthest from the middle.
            let inward = (radius - BUTTON) * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
            inward.ceil().max(0.0) as i32 + 2
        } else {
            6
        };
        imp._menu_button.set_margin_top(margin);
        imp._menu_button.set_margin_end(margin);
    }

    /// Shows `item`. A tile can be reused for another item at any time. See
    /// [`Self::resize`] for `width` and `wide`.
    pub fn set_item(&self, item: &Item, width: i32, wide: bool) {
        let imp = self.imp();
        self.unbind();
        self.remove_css_class("skeleton");
        self.set_sensitive(true);
        let in_show_view = imp.in_show_view.get();
        let presentation = present(item, in_show_view, imp.stills.get());

        imp._title_label.set_text(&presentation.title);
        imp._title_label.set_tooltip_text(Some(&presentation.title));
        // A film without a year keeps the line of it, so that the tiles of
        // a grid of films are equally tall.
        let keeps_line = matches!(item.kind, ItemKind::Movie | ItemKind::Clip);
        imp._subtitle_label
            .set_visible(presentation.subtitle.is_some() || keeps_line);
        match &presentation.subtitle {
            Some(subtitle) => {
                match &presentation.link {
                    Some(artist) => imp._subtitle_label.set_markup(&format!(
                        "<a href=\"{}\">{}</a>",
                        glib::markup_escape_text(artist.as_str()),
                        glib::markup_escape_text(subtitle)
                    )),
                    None => imp._subtitle_label.set_text(subtitle),
                }
                imp._subtitle_label.set_tooltip_text(Some(subtitle));
            }
            None => {
                imp._subtitle_label.set_text("\u{a0}");
                imp._subtitle_label.set_tooltip_text(None);
            }
        }

        match progress(item) {
            Some(fraction) => {
                imp._progress_bar.set_fraction(fraction);
                imp._progress_bar.set_visible(true);
            }
            None => imp._progress_bar.set_visible(false),
        }
        // An artist is pictured in a circle, with the name centred.
        let round = item.kind == ItemKind::Artist;
        if round {
            imp._picture_frame.add_css_class("round");
        } else {
            imp._picture_frame.remove_css_class("round");
        }
        self.place_menu_button();
        let align = if round { 0.5 } else { 0.0 };
        imp._title_label.set_xalign(align);
        imp._subtitle_label.set_xalign(align);

        // A song is played over and over: only what is followed, like the
        // episode of a podcast, tells it was heard.
        let song = item.kind == ItemKind::Track
            && !item.rating_key.as_str().starts_with("podcast")
            && !item.rating_key.as_str().starts_with("chapter");
        let has_watched_state = !song
            && !matches!(
                item.kind,
                ItemKind::Playlist | ItemKind::Album | ItemKind::Artist | ItemKind::Photo
            );
        // There is nothing to do with a photo but open it.
        imp._menu_button.set_visible(item.kind != ItemKind::Photo);
        imp._play_button
            .set_visible(item.kind != ItemKind::Photo && !round && !only_read(item));
        imp._watched_image
            .set_visible(has_watched_state && item.is_watched());

        match presentation.action {
            Some((action, key)) => {
                self.set_action_target_value(Some(&key.as_str().to_variant()));
                self.set_action_name(Some(action));
            }
            None => self.set_action_name(None),
        }
        // The menu is built when it is opened, see `show_menu`.
        imp.item.replace(Some(item.clone()));

        // Only films and clips come with a frame for a poster.
        let video = matches!(item.kind, ItemKind::Movie | ItemKind::Clip);
        imp.shape.set(presentation.shape);
        self.resize(width, wide && video);
        imp._downloaded_image
            .set_visible(crate::sync::Sync::current().is_downloaded(item.rating_key));

        imp._cover_image.set_paintable(gdk::Paintable::NONE);
        // Until the picture is there, and for an item that has none, the
        // tile shows what kind of thing it is.
        imp._placeholder_image.set_icon_name(Some(match item.kind {
            ItemKind::Show | ItemKind::Season | ItemKind::Episode => "video-display-symbolic",
            ItemKind::Album if item.rating_key.as_str().starts_with("book-") => {
                "girens-book-symbolic"
            }
            _ if item.rating_key.as_str().starts_with("podcast-") => {
                "audio-input-microphone-symbolic"
            }
            ItemKind::Artist | ItemKind::Album | ItemKind::Track => "audio-x-generic-symbolic",
            ItemKind::Playlist => "view-list-symbolic",
            ItemKind::Photo => "image-x-generic-symbolic",
            _ => "camera-video-symbolic",
        }));
        imp._placeholder_image.set_visible(true);
        let Some((key, thumb)) = presentation.image else {
            return;
        };
        // The colours of the picture while it is on its way, where the
        // server told them.
        let blur = if item.art.as_deref() == Some(thumb.as_str()) {
            item.art_blur_hash.as_deref()
        } else if item.thumb.as_deref() == Some(thumb.as_str()) {
            item.thumb_blur_hash.as_deref()
        } else {
            item.cover_blur_hash()
        };
        if let Some(texture) = blur.and_then(crate::blurhash::texture) {
            imp._cover_image.set_paintable(Some(&texture));
            imp._placeholder_image.set_visible(false);
        }
        // The usual width, also when the tile is narrower: the same picture
        // then serves a window of any size.
        let size = presentation.shape.fetch_size();
        let session = Session::current();
        let server = session.server();
        let machine = session.machine_identifier();
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = cover)]
            self,
            async move {
                // Without a connection only covers that were seen before
                // are available.
                let texture = match (&server, &machine) {
                    (Some(server), _) => images::cover(server, key, &thumb, size).await,
                    (None, Some(machine)) => images::cached(machine, key).await,
                    (None, None) => None,
                };
                if let Some(texture) = texture {
                    let imp = cover.imp();
                    imp._cover_image.set_paintable(Some(&texture));
                    imp._placeholder_image.set_visible(false);
                    if video {
                        if let Some(callback) = imp.on_picture_loaded.borrow().as_ref() {
                            callback(texture.width() > texture.height() * 5 / 4);
                        }
                    }
                }
            }
        ));
        imp.image_task.replace(Some(task));
    }

    /// Shows a series of comics, which opens its own page and has no menu.
    pub fn set_series(&self, series: &girens_ister::books::Series, width: i32) {
        let item = Item {
            rating_key: ItemId::new(&series.id),
            kind: ItemKind::Show,
            title: series.name.clone(),
            year: series.year,
            thumb: series.cover.clone(),
            thumb_blur_hash: series.cover_blur.clone(),
            ..Item::default()
        };
        self.set_item(&item, width, false);
        let imp = self.imp();
        imp.item.replace(None);
        imp._placeholder_image.set_icon_name(Some("girens-comic-symbolic"));
        for only_for_items in [
            imp._menu_button.upcast_ref::<gtk::Widget>(),
            imp._play_button.upcast_ref(),
            imp._watched_image.upcast_ref(),
        ] {
            only_for_items.set_visible(false);
        }
        self.set_action_name(None);
        self.set_action_target_value(Some(&series.id.to_variant()));
        self.set_action_name(Some("win.show-series"));
    }

    /// Shows an empty tile of the size of a real one with a picture of
    /// `shape`, for a list that is still loading.
    pub fn set_placeholder(&self, width: i32, shape: Shape, round: bool, wide: bool) {
        let imp = self.imp();
        self.unbind();
        self.set_sensitive(false);
        self.set_action_name(None);
        imp.item.replace(None);

        // Empty labels keep their line, so the tile is as tall as a real one.
        for label in [&imp._title_label, &imp._subtitle_label] {
            label.set_text("\u{a0}");
            label.set_tooltip_text(None);
            label.set_visible(true);
        }
        imp._progress_bar.set_visible(false);
        imp._watched_image.set_visible(false);
        imp._menu_button.set_visible(false);
        imp._play_button.set_visible(false);
        if round {
            imp._picture_frame.add_css_class("round");
        } else {
            imp._picture_frame.remove_css_class("round");
        }
        self.add_css_class("skeleton");
        self.place_menu_button();
        imp._downloaded_image.set_visible(false);
        imp._cover_image.set_paintable(gdk::Paintable::NONE);
        imp._placeholder_image.set_visible(false);
        imp.shape.set(shape);
        self.resize(width, wide && shape == Shape::Poster);
    }

    /// Stops loading the image of the current item.
    pub fn unbind(&self) {
        if let Some(task) = self.imp().image_task.take() {
            task.abort();
        }
    }

    /// Whether a point of the tile lies on its menu button.
    fn is_on_menu_button(&self, x: f64, y: f64) -> bool {
        self.is_on(self.imp()._menu_button.upcast_ref(), x, y)
    }

    fn is_on_play_button(&self, x: f64, y: f64) -> bool {
        self.is_on(self.imp()._play_button.upcast_ref(), x, y)
    }

    fn is_on(&self, button: &gtk::Widget, x: f64, y: f64) -> bool {
        self.pick(x, y, gtk::PickFlags::DEFAULT)
            .is_some_and(|hit| &hit == button || hit.is_ancestor(button))
    }

    /// Whether the pictures of a row are equally high (`true`) or the
    /// tiles of a grid equally wide.
    pub fn set_by_height(&self, by_height: bool) {
        self.imp().by_height.set(by_height);
    }

    /// Plays what the tile shows, without opening its page.
    fn play(&self) {
        let key = self.imp().item.borrow().as_ref().map(|item| item.rating_key);
        if let Some(key) = key {
            let _ = self.activate_action("win.play-item", Some(&key.as_str().to_variant()));
        }
    }

    /// Opens the menu under its button.
    fn show_menu_at_button(&self) {
        let button = &self.imp()._menu_button;
        let at = button
            .compute_point(self, &gtk::graphene::Point::new(0.0, 0.0))
            .map(|point| (f64::from(point.x()) + 12.0, f64::from(point.y()) + 24.0))
            .unwrap_or((16.0, 16.0));
        self.show_menu(at.0, at.1);
    }

    fn show_menu(&self, x: f64, y: f64) {
        let imp = self.imp();
        let Some(item) = imp.item.borrow().clone() else {
            return;
        };
        let popover = &imp.popover_menu;
        popover.set_menu_model(Some(&menu(&item, imp.in_show_view.get())));
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 10, 10)));
        popover.popup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind) -> Item {
        Item {
            rating_key: "1".into(),
            kind,
            title: "Title".into(),
            year: Some(2020),
            thumb: Some("/own".into()),
            ..Item::default()
        }
    }

    #[test]
    fn a_movie_opens_its_page_and_shows_its_year() {
        let tile = present(&item(ItemKind::Movie), false, false);
        assert_eq!((tile.title.as_str(), tile.subtitle.as_deref()), ("Title", Some("2020")));
        assert_eq!(tile.action, Some(("win.show-show-by-id", "1".into())));
        assert_eq!(tile.image, Some(("1".into(), "/own".into())));
    }

    #[test]
    fn an_episode_is_named_after_its_show_and_pictured_by_it() {
        let episode = Item {
            grandparent_title: Some("Show".into()),
            grandparent_rating_key: Some("9".into()),
            grandparent_thumb: Some("/show".into()),
            parent_index: Some(2),
            index: Some(5),
            ..item(ItemKind::Episode)
        };
        let tile = present(&episode, false, false);
        assert_eq!(tile.title, "Show");
        assert_eq!(tile.subtitle.as_deref(), Some("s02e05 - Title"));
        // Cached under the show, so that all its episodes share one file.
        assert_eq!(tile.image, Some(("9".into(), "/show".into())));
        assert_eq!(tile.action, Some(("win.show-show-by-id", "1".into())));
        // On the page of the show itself, its own still, and smaller.
        let in_show = present(&episode, true, false);
        assert_eq!(in_show.image, Some(("1".into(), "/own".into())));
        assert!(in_show.shape.size(200).1 < tile.shape.size(200).1);
        // Among many of the same show too, but under the name of the show.
        let still = present(&episode, false, true);
        assert_eq!(still.image, in_show.image);
        assert_eq!(still.title, "Show");
        assert_eq!(still.shape.size(200), in_show.shape.size(200));
        // Without a poster of the show, its own picture after all.
        let alone = Item {
            grandparent_thumb: None,
            ..episode
        };
        assert_eq!(present(&alone, false, false).image, Some(("1".into(), "/own".into())));
    }

    #[test]
    fn what_holds_other_things_opens_its_page() {
        let opens = |kind| present(&item(kind), false, false).action.map(|(action, _)| action);
        assert_eq!(opens(ItemKind::Show), Some("win.show-show-by-id"));
        assert_eq!(opens(ItemKind::Artist), Some("win.show-artist-by-id"));
        assert_eq!(opens(ItemKind::Album), Some("win.show-album-by-id"));
        assert_eq!(opens(ItemKind::Playlist), Some("win.show-playlist-by-id"));
        // A track by itself, as among what the user was listening to, plays.
        assert_eq!(opens(ItemKind::Track), Some("win.play-item"));
        // A chapter opens its book: a book is taken as a whole.
        let chapter = Item {
            rating_key: "chapter-1".into(),
            parent_rating_key: Some("book-7".into()),
            ..item(ItemKind::Track)
        };
        assert_eq!(present(&chapter, false, false).action, Some(("win.show-album-by-id", "book-7".into())));
        // A season opens its own page, under the name of its show.
        let season = Item {
            parent_rating_key: Some("7".into()),
            parent_title: Some("Show".into()),
            ..item(ItemKind::Season)
        };
        let tile = present(&season, false, false);
        assert_eq!(tile.action, Some(("win.show-show-by-id", "1".into())));
        assert_eq!((tile.title.as_str(), tile.subtitle.as_deref()), ("Show", Some("Title")));
    }

    #[test]
    fn a_playlist_is_pictured_by_what_is_in_it() {
        let playlist = Item {
            composite: Some("/composite".into()),
            ..item(ItemKind::Playlist)
        };
        assert_eq!(present(&playlist, false, false).image, Some(("1".into(), "/composite".into())));
        // A photo that holds no file is an album of photos.
        assert_eq!(
            present(&item(ItemKind::Photo), false, false).action,
            Some(("win.show-photo-album-by-id", "1".into()))
        );
    }
}
