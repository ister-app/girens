//! An album or playlist as one virtualised list: its header, then the
//! tracks. The rows are shared with the artist page, which lists several
//! albums.

use girens_model::ItemId;
use std::cell::{Cell, OnceCell, RefCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use girens_model::model::Item;
use gtk::{gdk, gio, glib, CompositeTemplate};

use super::row_list::{self, RowWidget};
use super::AlbumItem;
use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::session::Session;
use crate::{images, runtime, util};

/// A row of an album or artist page.
pub enum MusicRow {
    /// What follows the tracks of an album: what is like it.
    Widget(gtk::Widget),
    Album {
        album: Box<Item>,
        /// Whether this is the page of the album itself, which links to the
        /// artist; the page of an artist lists several albums.
        link_to_artist: bool,
        tracks: u32,
        /// Playing time of all tracks, in milliseconds.
        duration: u64,
    },
    Disc(u32),
    Track {
        track: Box<Item>,
        /// Whose album it is on: a track of someone else tells so.
        album_artist: Option<String>,
    },
    /// The header of the page of a playlist.
    Playlist {
        playlist: Box<Item>,
        items: u32,
        /// Playing time of everything in it, in milliseconds.
        duration: u64,
    },
    /// An item of the playlist with this rating key; playing it continues
    /// with what follows it there.
    Entry {
        playlist: ItemId,
        item: Box<Item>,
    },
    /// The place, counted from 0, of a track that is not there yet.
    Place(u32),
}

/// `12 songs`.
pub fn song_count(count: u32) -> String {
    ngettext_f("{} song", "{} songs", count)
}

/// `3 albums`.
pub fn album_count(count: u32) -> String {
    ngettext_f("{} album", "{} albums", count)
}

/// `40 items`, for a playlist: it may hold videos as well as music.
fn item_count(count: u32) -> String {
    ngettext_f("{} item", "{} items", count)
}

/// A playing time in words: `52 min`, `1 h 4 min`.
pub fn playing_time(milliseconds: u64) -> String {
    let minutes = (milliseconds / 60_000).max(1);
    if minutes < 60 {
        gettext_f("{} min", &[&minutes.to_string()])
    } else {
        gettext_f(
            "{0} h {1} min",
            &[&(minutes / 60).to_string(), &(minutes % 60).to_string()],
        )
    }
}

/// The rows for `album`: header, and tracks grouped per disc when there are
/// several discs.
pub fn album_rows(album: &Item, tracks: &[Item], link_to_artist: bool) -> Vec<MusicRow> {
    let mut tracks: Vec<&Item> = tracks.iter().collect();
    // The episodes of a podcast stay in the order of the server, which
    // is the one the user chose; not all of them have a number.
    if !album.rating_key.as_str().starts_with("podcast") {
        tracks.sort_by_key(|track| (track.parent_index.unwrap_or(1), track.index.unwrap_or(0)));
    }
    let several_discs = tracks
        .iter()
        .any(|track| track.parent_index.unwrap_or(1) != 1);

    let mut rows = vec![MusicRow::Album {
        album: Box::new(album.clone()),
        link_to_artist,
        tracks: tracks.len() as u32,
        duration: tracks.iter().filter_map(|track| track.duration).sum(),
    }];
    let mut current_disc = None;
    for track in tracks {
        let disc = track.parent_index.unwrap_or(1);
        if several_discs && current_disc != Some(disc) {
            current_disc = Some(disc);
            rows.push(MusicRow::Disc(disc));
        }
        rows.push(MusicRow::Track {
            track: Box::new(track.clone()),
            album_artist: album.parent_title.clone(),
        });
    }
    rows
}

/// How many items of a playlist, or episodes of a podcast, are fetched at
/// a time.
const PAGE: u32 = 100;

/// Whether what has this rating key can be so long that its rows come a
/// page at a time. An album comes whole.
fn is_podcast(rating_key: ItemId) -> bool {
    rating_key.as_str().starts_with("podcast-")
}

/// The empty rows of a page of which nothing is known yet.
fn bones() -> Vec<MusicRow> {
    (0..12).map(MusicRow::Place).collect()
}

/// The rows of a list of `total` of which `pages` are there, each with the
/// position it starts at. `row` makes the rows of a page.
fn rows_of(total: u32, pages: Vec<(u32, Vec<Item>)>, row: impl Fn(&[Item], u32) -> Vec<MusicRow>) -> Vec<MusicRow> {
    let mut rows: Vec<MusicRow> = (0..total).map(MusicRow::Place).collect();
    for (offset, items) in pages {
        for (position, made) in (offset as usize..).zip(row(&items, offset)) {
            if let Some(place) = rows.get_mut(position) {
                *place = made;
            }
        }
    }
    rows
}

/// The rows of episodes of a podcast, in the order of the server.
fn episode_rows(podcast: Option<String>, items: &[Item]) -> Vec<MusicRow> {
    items
        .iter()
        .map(|track| MusicRow::Track {
            track: Box::new(track.clone()),
            album_artist: podcast.clone(),
        })
        .collect()
}

/// The rows for items of the playlist `playlist`, the first of which is at
/// `offset` in it.
fn playlist_rows(playlist: ItemId, items: &[Item], offset: u32) -> Vec<MusicRow> {
    let rows = items.iter().enumerate().map(|(position, item)| {
        // A row shows a number and a title: here the place in the playlist,
        // and whose track or which episode it is.
        let mut shown = item.clone();
        shown.index = Some(offset + position as u32 + 1);
        shown.title = util::detail_line([
            Some(item.title.clone()),
            item.grandparent_title.clone(),
            item.season_episode(),
        ]);
        MusicRow::Entry {
            playlist,
            item: Box::new(shown),
        }
    });
    rows.collect()
}

/// Makes `list` show [`MusicRow`]s and returns its store.
pub fn setup_music_list(list: &gtk::ListView) -> gio::ListStore {
    let store = music_store(list);
    // Moves the mark of the playing track. The rows in view are told so
    // themselves: the list does not bind a row again for an item it already
    // shows, so announcing a change of the store would leave them as they are.
    crate::player::connect_now_playing(glib::clone!(
        #[weak]
        list,
        move || {
            let mut cell = list.first_child();
            while let Some(widget) = cell {
                let row = widget.first_child();
                if let Some(item) = row.and_downcast_ref::<AlbumItem>() {
                    item.mark_playing();
                } else if let Some(header) = row.and_downcast_ref::<AlbumHeader>() {
                    header.mark_playing();
                }
                cell = widget.next_sibling();
            }
        }
    ));
    store
}

/// Shows the new state of a track, such as played or not, in its row.
pub fn update_track(store: &gio::ListStore, track: &Item) {
    for position in 0..store.n_items() {
        let Some(object) = store.item(position).and_downcast::<glib::BoxedAnyObject>() else {
            continue;
        };
        let changed = match &*object.borrow::<MusicRow>() {
            MusicRow::Track {
                track: shown,
                album_artist,
            } if shown.rating_key == track.rating_key => {
                let mut track = track.clone();
                // An episode of a podcast is numbered by its place in the
                // list, which only the list knows.
                if track.rating_key.as_str().starts_with("podcast") {
                    track.index = shown.index;
                }
                Some(MusicRow::Track {
                    track: Box::new(track),
                    album_artist: album_artist.clone(),
                })
            }
            // The row of a playlist shows its own title and number.
            MusicRow::Entry { playlist, item } if item.rating_key == track.rating_key => {
                let mut item = item.clone();
                item.view_count = track.view_count;
                Some(MusicRow::Entry {
                    playlist: *playlist,
                    item,
                })
            }
            _ => None,
        };
        if let Some(changed) = changed {
            store.splice(position, 1, &[glib::BoxedAnyObject::new(changed)]);
        }
    }
}

/// Makes `button` play the album, artist or playlist `key`, or pause and
/// continue it while that is what plays.
pub fn show_play_button(button: &gtk::Button, content: &adw::ButtonContent, key: ItemId) {
    let playing = crate::player::playing_source() == Some(key);
    let (icon, label) = match (playing, crate::player::now_paused()) {
        (false, _) => ("media-playback-start-symbolic", gettext("Play")),
        (true, false) => ("media-playback-pause-symbolic", gettext("Pause")),
        (true, true) => ("media-playback-start-symbolic", gettext("Resume")),
    };
    content.set_icon_name(icon);
    content.set_label(&label);
    // Without a name first: the old action does not take the new target.
    button.set_action_name(None);
    if playing {
        button.set_action_target_value(None);
        button.set_action_name(Some("win.play-pause"));
    } else {
        button.set_action_target_value(Some(&key.as_str().to_variant()));
        button.set_action_name(Some("win.play-item"));
    }
}

fn music_store(list: &gtk::ListView) -> gio::ListStore {
    row_list::setup(
        list,
        |row: &MusicRow, previous: Option<gtk::Widget>| match row {
            MusicRow::Widget(widget) => RowWidget::shared(widget),
            MusicRow::Place(number) => row_list::place_row(*number),
            MusicRow::Album {
                album,
                link_to_artist,
                tracks,
                duration,
            } => RowWidget::inert(&AlbumHeader::new(
                album,
                *link_to_artist,
                *tracks,
                *duration,
            )),
            MusicRow::Disc(disc) => {
                let label = gtk::Label::new(Some(&gettext_f("Disc {}", &[&disc.to_string()])));
                label.add_css_class("heading");
                label.set_margin_top(10);
                label.set_margin_bottom(6);
                RowWidget::inert(&label)
            }
            MusicRow::Playlist {
                playlist,
                items,
                duration,
            } => RowWidget::inert(&AlbumHeader::for_playlist(playlist, *items, *duration)),
            MusicRow::Track { track, .. } | MusicRow::Entry { item: track, .. } => {
                // The tracks of a playlist come from anywhere.
                let album_link = matches!(row, MusicRow::Entry { .. });
                let item = previous.and_downcast::<AlbumItem>().unwrap_or_default();
                item.set_track(track, album_link);
                if let MusicRow::Track { album_artist, .. } = row {
                    item.show_other_artist(album_artist.as_deref());
                }
                RowWidget::activatable(&item)
            }
        },
        glib::clone!(
            #[weak]
            list,
            move |row: &MusicRow| match row {
                MusicRow::Track { track, .. } => {
                    let key = track.rating_key.as_str().to_variant();
                    // What the server does not have yet is fetched first.
                    let action = if track.pending { "win.fetch-pending-by-id" } else { "win.play-item" };
                    let _ = list.activate_action(action, Some(&key));
                }
                MusicRow::Entry { playlist, item } => {
                    let keys = (playlist.as_str(), item.rating_key.as_str()).to_variant();
                    let _ = list.activate_action("win.play-playlist-item", Some(&keys));
                }
                _ => {}
            }
        ),
    )
}

// The header of one album

mod header {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/album_header.ui")]
    pub struct AlbumHeader {
        #[template_child]
        pub _title_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _subtitle_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _cover_picture: TemplateChild<gtk::Image>,
        #[template_child]
        pub _cover_placeholder: TemplateChild<gtk::Image>,
        #[template_child]
        pub _artist_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _shuffle_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub _play_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _play_content: TemplateChild<adw::ButtonContent>,
        #[template_child]
        pub _hero: TemplateChild<gtk::Box>,
        #[template_child]
        pub _buttons: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub _rating_bin: TemplateChild<adw::Bin>,
        #[template_child]
        pub _summary_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _progress_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _progress_bar: TemplateChild<gtk::ProgressBar>,
        #[template_child]
        pub _progress_label: TemplateChild<gtk::Label>,
        /// Rating key of the album or playlist.
        pub key: Cell<Option<ItemId>>,
        pub cover_task: RefCell<Option<glib::JoinHandle<()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AlbumHeader {
        const NAME: &'static str = "album_header";
        type Type = super::AlbumHeader;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for AlbumHeader {
        fn dispose(&self) {
            if let Some(task) = self.cover_task.take() {
                task.abort();
            }
        }
    }

    impl WidgetImpl for AlbumHeader {}
    impl BoxImpl for AlbumHeader {}
}

glib::wrapper! {
    pub struct AlbumHeader(ObjectSubclass<header::AlbumHeader>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl AlbumHeader {
    fn new(album: &Item, link_to_artist: bool, tracks: u32, duration: u64) -> Self {
        let header: Self = glib::Object::new();
        let imp = header.imp();

        header.describe(
            album,
            &util::detail_line([
                album.year.map(|year| year.to_string()),
                (tracks > 0).then(|| {
                    if album.rating_key.as_str().starts_with("podcast-") {
                        ngettext_f("{} episode", "{} episodes", tracks)
                    } else if album.rating_key.as_str().starts_with("book-") {
                        ngettext_f("{} chapter", "{} chapters", tracks)
                    } else {
                        song_count(tracks)
                    }
                }),
                (duration > 0).then(|| playing_time(duration)),
            ]),
        );

        // A book may be there to read as well as to listen to, or only to
        // read.
        if album.rating_key.as_str().starts_with("book-") {
            imp._cover_placeholder
                .set_icon_name(Some("girens-book-symbolic"));
        } else if album.rating_key.as_str().starts_with("podcast-") {
            imp._cover_placeholder
                .set_icon_name(Some("audio-input-microphone-symbolic"));
        }
        if album.rating_key.as_str().starts_with("book-") {
            header.offer_reading(album.rating_key, tracks > 0);
        }

        // Whose it is, one click away: who made an album, who wrote a book.
        match (album.parent_rating_key, &album.parent_title) {
            (Some(artist), Some(name)) if link_to_artist => {
                imp._artist_label.set_markup(&format!(
                    "<a href=\"artist\">{}</a>",
                    glib::markup_escape_text(name)
                ));
                imp._artist_label.set_visible(true);
                imp._artist_label.connect_activate_link(move |label, _| {
                    let key = artist.as_str().to_variant();
                    let _ = label.activate_action("win.show-artist-by-id", Some(&key));
                    glib::Propagation::Stop
                });
            }
            (_, Some(name)) if !name.is_empty() => {
                imp._artist_label.set_text(name);
                imp._artist_label.set_visible(true);
            }
            _ => {}
        }
        let summary = album.summary.as_deref().unwrap_or_default().trim();
        imp._summary_label.set_text(summary);
        imp._summary_label.set_visible(!summary.is_empty());
        let progress = album.progress.filter(|progress| *progress > 0.0);
        imp._progress_box.set_visible(progress.is_some());
        if let Some(progress) = progress {
            let progress = progress.min(1.0);
            imp._progress_bar.set_fraction(progress);
            imp._progress_label
                .set_text(&format!("{}%", (progress * 100.0).round() as u32));
        }
        imp._rating_bin
            .set_child(Some(&super::extras::stars(album.rating_key, album.user_rating)));

        // The menu is made when it is asked for: what it offers depends on
        // what plays at that moment.
        let shown = album.clone();
        imp._menu_button.set_create_popup_func(move |button| {
            button.set_menu_model(Some(&super::cover_box::menu(&shown, false)));
        });

        header.load_cover(album.rating_key, album.thumb.clone());
        header
    }

    /// The header of the page of a playlist.
    fn for_playlist(playlist: &Item, items: u32, duration: u64) -> Self {
        let header: Self = glib::Object::new();
        let imp = header.imp();
        header.describe(
            playlist,
            &if items == 0 && playlist.smart {
                gettext("Nothing fits the rules of this playlist now")
            } else if items == 0 {
                gettext("This playlist is empty")
            } else {
                util::detail_line([
                    // One that fills itself says so.
                    playlist.smart.then(|| gettext("Dynamic")),
                    Some(item_count(items)),
                    (duration > 0).then(|| playing_time(duration)),
                ])
            },
        );
        imp._play_button.set_sensitive(items > 0);
        imp._shuffle_button.set_sensitive(items > 0);
        let summary = playlist.summary.as_deref().unwrap_or_default().trim();
        imp._summary_label.set_text(summary);
        imp._summary_label.set_visible(!summary.is_empty());

        let menu = super::cover_box::menu(playlist, false);
        // What is in a list that fills itself is not the user's to change;
        // where it can be made here it can be thrown away here as well.
        let own = gio::Menu::new();
        if !playlist.smart {
            own.append(Some(&gettext("Rename…")), Some("playlist.rename"));
        } else if super::smart_playlist::offered() {
            own.append(
                Some(&gettext("Edit…")),
                Some(&format!("win.edit-dynamic-playlist-by-id::{}", playlist.rating_key)),
            );
        }
        if !playlist.smart || super::smart_playlist::offered() {
            own.append(Some(&gettext("Delete…")), Some("playlist.delete"));
        }
        if own.n_items() > 0 {
            menu.append_section(None, &own);
        }
        imp._menu_button.set_menu_model(Some(&menu));
        imp._menu_button.set_visible(menu.n_items() > 0);

        // A playlist is pictured by the covers of what is in it.
        let image = playlist.composite.clone().or_else(|| playlist.thumb.clone());
        header.load_cover(playlist.rating_key, image);
        header
    }

    /// Adds a button that opens the reader, when the server has the book
    /// `key` to read. A book with nothing to listen to (`listens`) is not
    /// offered to play.
    fn offer_reading(&self, key: ItemId, listens: bool) {
        let Some(server) = super::ister::server() else {
            return;
        };
        let imp = self.imp();
        imp._play_button.set_visible(listens);
        // A book is never shuffled.
        imp._shuffle_button.set_visible(false);
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = header)]
            self,
            async move {
                let book = runtime::run(async move { server.book_to_read(key).await }).await;
                let Ok(book) = book else {
                    return;
                };
                if book.files.is_empty() {
                    return;
                }
                let imp = header.imp();
                let label = match book.fraction.filter(|read| *read > 0.0 && !book.finished) {
                    Some(read) => crate::messages::read_on( &[&format!("{:.0}", read * 100.0)]),
                    None => gettext("Read"),
                };
                let read = gtk::Button::builder()
                    .child(
                        &adw::ButtonContent::builder()
                            .icon_name("girens-book-symbolic")
                            .label(label)
                            .build(),
                    )
                    .css_classes(["pill"])
                    .action_name("win.read-by-id")
                    .action_target(&key.as_str().to_variant())
                    .build();
                // Reading is what a book without sound is for.
                if !listens {
                    read.add_css_class("suggested-action");
                }
                imp._buttons
                    .insert_child_after(&read, Some(&imp._play_button.get()));
            }
        ));
    }

    /// Fills in the title, the line below it and what the buttons play.
    fn describe(&self, item: &Item, details: &str) {
        let imp = self.imp();
        imp._title_label.set_text(&item.title);
        imp._subtitle_label.set_text(details);
        let target = item.rating_key.as_str().to_variant();
        imp.key.set(Some(item.rating_key));
        self.mark_playing();
        self.set_narrow(super::list::is_compact());
        imp._shuffle_button.set_action_target_value(Some(&target));
        imp._shuffle_button
            .set_action_name(Some("win.shuffle-by-id"));
        // A podcast or a book is followed in its order; the server
        // refuses to shuffle one.
        let key = target.str().unwrap_or_default();
        if key.starts_with("podcast") || key.starts_with("book-") {
            imp._shuffle_button.set_visible(false);
        }
    }

    /// Puts the cover over the text in a window too narrow for both.
    pub fn set_narrow(&self, narrow: bool) {
        let imp = self.imp();
        imp._hero.set_orientation(if narrow {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        });
        imp._hero.set_spacing(if narrow { 16 } else { 28 });
        imp._cover_picture
            .set_pixel_size(if narrow { 150 } else { 220 });
    }

    /// Turns the play button into one to pause with while this plays.
    fn mark_playing(&self) {
        let imp = self.imp();
        if let Some(key) = imp.key.get() {
            show_play_button(&imp._play_button, &imp._play_content, key);
        }
    }

    fn load_cover(&self, key: ItemId, thumb: Option<String>) {
        let header = self;
        let imp = self.imp();
        imp._cover_picture.set_paintable(gdk::Paintable::NONE);
        if let (Some(thumb), Some(server)) = (thumb, Session::current().server()) {
            let task = glib::spawn_future_local(glib::clone!(
                #[weak]
                header,
                async move {
                    if let Some(texture) = images::cover(&server, key, &thumb, (220, 220)).await {
                        let imp = header.imp();
                        imp._cover_picture.set_paintable(Some(&texture));
                        imp._cover_placeholder.set_visible(false);
                    }
                }
            ));
            imp.cover_task.replace(Some(task));
        }
    }
}

/// A page of the playlist or podcast `key`, from position `offset`.
async fn list_page(
    server: girens_core::backend::Server,
    key: ItemId,
    offset: u32,
) -> girens_model::Result<girens_model::Page<Item>> {
    runtime::run(async move {
        if is_podcast(key) {
            server.children_page(key, offset, PAGE).await
        } else {
            server.playlist_page(key, offset, PAGE).await
        }
    })
    .await
}

// The album page

/// A change to a playlist.
enum Edit {
    /// Takes an entry off it.
    Remove(ItemId),
    /// Puts an entry after another one, or first.
    Move(ItemId, Option<ItemId>),
    Rename(String),
    Delete,
}

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/album_view.ui")]
    pub struct AlbumView {
        #[template_child]
        pub _list_view: TemplateChild<gtk::ListView>,
        #[template_child]
        pub _scrolled_window: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub _backdrop: TemplateChild<gtk::Picture>,
        #[template_child]
        pub _footer: TemplateChild<gtk::Box>,
        #[template_child]
        pub _related_heading: TemplateChild<adw::Bin>,
        #[template_child]
        pub _related_list: TemplateChild<super::super::List>,
        pub store: OnceCell<gio::ListStore>,
        pub rating_key: Cell<Option<ItemId>>,
        pub task: RefCell<Option<glib::JoinHandle<()>>>,
        /// The title of the album or playlist, for the header bar; the
        /// header row of the list comes and goes with scrolling.
        pub title: gtk::Label,
        /// Whose episodes are listed, while that is a podcast.
        pub podcast: RefCell<Option<String>>,
        /// The pages that were asked for of a list that comes in pages, once
        /// it is known how long that is, and what fetches them.
        pub asked: RefCell<Option<std::collections::BTreeSet<u32>>>,
        pub pages: RefCell<Vec<glib::JoinHandle<()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AlbumView {
        const NAME: &'static str = "album_view";
        type Type = super::AlbumView;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            super::super::List::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for AlbumView {
        fn constructed(&self) {
            self.parent_constructed();
            // The wide picture stays behind while the page scrolls, and
            // fades as the top of the page leaves.
            self._scrolled_window.vadjustment().connect_value_changed(glib::clone!(
                #[weak(rename_to = backdrop)]
                self._backdrop,
                move |adjustment| backdrop.set_opacity((1.0 - adjustment.value() / 320.0).clamp(0.0, 1.0))
            ));
            self._related_heading.set_child(Some(&crate::views::list::shelf_heading(
                &gettext("More like this"),
                None,
                &self._related_list,
            )));
            let _ = self.store.set(setup_music_list(&self._list_view));
            row_list::connect_places(
                &self._scrolled_window,
                &self._list_view,
                glib::clone!(
                    #[weak(rename_to = view)]
                    self.obj(),
                    move |places| view.want(&places)
                ),
            );
            self.obj().setup_playlist_actions();
        }
    }

    impl WidgetImpl for AlbumView {}
    impl BinImpl for AlbumView {}
}

glib::wrapper! {
    pub struct AlbumView(ObjectSubclass<imp::AlbumView>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for AlbumView {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl AlbumView {
    /// The title of what is shown, for the header bar to follow.
    pub fn title_label(&self) -> gtk::Label {
        self.imp().title.clone()
    }

    /// What is currently displayed.
    pub fn rating_key(&self) -> Option<ItemId> {
        self.imp().rating_key.get()
    }

    /// Shows the new state of a track that may be listed here.
    pub fn update_item(&self, item: &Item) {
        if let Some(store) = self.imp().store.get() {
            update_track(store, item);
        }
        self.imp()._related_list.update_item(item);
    }

    /// Lays the top of the page out for a window that is narrow or not.
    pub fn set_narrow(&self, narrow: bool) {
        let mut cell = self.imp()._list_view.first_child();
        while let Some(widget) = cell {
            if let Some(header) = widget.first_child().and_downcast_ref::<AlbumHeader>() {
                header.set_narrow(narrow);
            }
            cell = widget.next_sibling();
        }
    }

    /// Shows the wide picture of the album or playlist behind the page,
    /// and after an album what is like it.
    fn load_extras(&self, item: &Item, related: bool) {
        let imp = self.imp();
        imp._backdrop.set_paintable(gdk::Paintable::NONE);
        imp._footer.set_visible(false);
        let Some(server) = Session::current().server() else {
            return;
        };
        let (key, art) = (item.rating_key, item.art.clone());
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let imp = view.imp();
                if related {
                    let like = {
                        let server = server.clone();
                        runtime::run(async move { server.related(key, 16).await }).await
                    };
                    // The page is as good without them: a failure is not told.
                    let like = like.unwrap_or_default();
                    if imp.rating_key.get() != Some(key) {
                        return;
                    }
                    imp._footer.set_visible(!like.is_empty());
                    imp._related_list.set_items(like);
                }
                if let Some(art) = art {
                    let texture = images::cover(&server, key, &art, (1280, 720)).await;
                    if imp.rating_key.get() == Some(key) {
                        imp._backdrop.set_paintable(texture.as_ref());
                    }
                }
            }
        ));
    }

    /// Loads and shows the playlist with this rating key. Its items come
    /// in a page at a time, as a playlist can be very long.
    pub fn show_playlist(&self, rating_key: ItemId) {
        self.load_long(rating_key, false);
    }

    /// What the menus of a playlist and of its rows do: `playlist.rename`,
    /// `playlist.delete`, and with the id of an entry `playlist.up`,
    /// `playlist.down` and `playlist.remove`.
    fn setup_playlist_actions(&self) {
        let group = gio::SimpleActionGroup::new();
        let plain = |name: &str, run: fn(&Self)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| run(&view)
            ));
            group.add_action(&action);
        };
        plain("rename", Self::ask_new_name);
        plain("delete", Self::ask_to_delete);
        let entry = |name: &str, run: fn(&Self, ItemId)| {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |_, parameter| {
                    if let Some(entry) = parameter.and_then(|value| value.get::<String>()) {
                        run(&view, ItemId::new(&entry));
                    }
                }
            ));
            group.add_action(&action);
        };
        entry("remove", |view, entry| view.edit(Edit::Remove(entry)));
        entry("up", |view, entry| view.move_entry(entry, false));
        entry("down", |view, entry| view.move_entry(entry, true));
        self.insert_action_group("playlist", Some(&group));
    }

    /// The entries of the playlist, in the order they are listed; `None`
    /// for one that is not there yet.
    fn entries(&self) -> Vec<Option<ItemId>> {
        let store = self.imp().store.get().expect("set in constructed");
        (0..store.n_items())
            .filter_map(|position| store.item(position).and_downcast::<glib::BoxedAnyObject>())
            .filter_map(|object| match &*object.borrow::<MusicRow>() {
                MusicRow::Entry { item, .. } => Some(item.playlist_item_id),
                MusicRow::Place(_) => Some(None),
                _ => None,
            })
            .collect()
    }

    /// Moves an entry one place up or down.
    fn move_entry(&self, entry: ItemId, down: bool) {
        let entries = self.entries();
        let Some(place) = entries.iter().position(|known| *known == Some(entry)) else {
            return;
        };
        // The server is told what the entry comes after.
        let next_to = match (down, place) {
            (true, place) if place + 1 < entries.len() => place + 1,
            (false, 1) => return self.edit(Edit::Move(entry, None)),
            (false, place) if place > 1 => place - 2,
            // It is at the end it is moved to already.
            _ => return,
        };
        match entries[next_to] {
            Some(after) => self.edit(Edit::Move(entry, Some(after))),
            // What is next to it is still on its way.
            None => self.want(&[next_to as u32]),
        }
    }

    fn ask_new_name(&self) {
        let name = gtk::Entry::builder()
            .text(self.imp().title.label())
            .activates_default(true)
            .build();
        let dialog = adw::AlertDialog::builder()
            .heading(gettext("Rename Playlist"))
            .extra_child(&name)
            .close_response("cancel")
            .default_response("rename")
            .build();
        dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("rename", &gettext("_Rename"))]);
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.connect_response(
            Some("rename"),
            glib::clone!(
                #[weak(rename_to = view)]
                self,
                #[weak]
                name,
                move |_, _| {
                    let name = name.text().trim().to_owned();
                    if !name.is_empty() {
                        view.edit(Edit::Rename(name));
                    }
                }
            ),
        );
        dialog.present(Some(self));
        name.grab_focus();
    }

    fn ask_to_delete(&self) {
        let dialog = adw::AlertDialog::builder()
            .heading(gettext_f(
                "Delete “{}”?",
                &[self.imp().title.label().as_str()],
            ))
            .body(gettext(
                "The playlist is removed from the server. What is on it stays in the library.",
            ))
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("delete", &gettext("_Delete"))]);
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.connect_response(
            Some("delete"),
            glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| view.edit(Edit::Delete)
            ),
        );
        dialog.present(Some(self));
    }

    /// Has the server change the playlist, and shows it as it is then.
    fn edit(&self, edit: Edit) {
        let (Some(server), Some(playlist)) =
            (Session::current().server(), self.imp().rating_key.get())
        else {
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let deleted = matches!(edit, Edit::Delete);
                let done = runtime::run(async move {
                    match edit {
                        Edit::Remove(entry) => server.remove_from_playlist(playlist, entry).await,
                        Edit::Move(entry, after) => {
                            server.move_in_playlist(playlist, entry, after).await
                        }
                        Edit::Rename(name) => server.rename_playlist(playlist, &name).await,
                        Edit::Delete => server.delete_playlist(playlist).await,
                    }
                })
                .await;
                match done {
                    Ok(()) => {
                        if deleted {
                            let _ = view.activate_action("win.back", None);
                        } else {
                            view.load_long(playlist, true);
                        }
                        let _ = view.activate_action("win.playlists-changed", None);
                    }
                    Err(err) => {
                        crate::notify::failure(&crate::messages::could_not_change_playlist(), &err)
                    }
                }
            }
        ));
    }

    /// Stops what is on its way for what was shown before. Gives the pages
    /// that were there.
    fn stop_pages(&self) -> std::collections::BTreeSet<u32> {
        let imp = self.imp();
        for page in imp.pages.take() {
            page.abort();
        }
        imp.asked.take().unwrap_or_default()
    }

    /// Fetches the pages that `places` are on, unless they were asked for.
    fn want(&self, places: &[u32]) {
        let imp = self.imp();
        let (Some(server), Some(key)) = (Session::current().server(), imp.rating_key.get()) else {
            return;
        };
        for page in places.iter().map(|place| place / PAGE) {
            let new = imp.asked.borrow_mut().as_mut().is_some_and(|asked| asked.insert(page));
            if !new {
                continue;
            }
            let server = server.clone();
            let task = glib::spawn_future_local(glib::clone!(
                #[weak(rename_to = view)]
                self,
                async move {
                    let imp = view.imp();
                    match list_page(server, key, page * PAGE).await {
                        Ok(found) => {
                            let store = imp.store.get().expect("set in constructed");
                            // The first row is the header.
                            let at = 1 + page * PAGE;
                            let rows = view.page_rows(key, &found.items, page * PAGE);
                            let count = rows.len() as u32;
                            if at + count <= store.n_items() {
                                let rows: Vec<glib::BoxedAnyObject> =
                                    rows.into_iter().map(glib::BoxedAnyObject::new).collect();
                                store.splice(at, count, &rows);
                            }
                        }
                        Err(err) => {
                            // Asked again once it comes in view again.
                            if let Some(asked) = imp.asked.borrow_mut().as_mut() {
                                asked.remove(&page);
                            }
                            let retry = glib::clone!(
                                #[weak]
                                view,
                                move || view.want(&[page * PAGE])
                            );
                            crate::notify::failure_with_retry(&crate::messages::load_playlist(), &err, retry);
                        }
                    }
                }
            ));
            imp.pages.borrow_mut().push(task);
        }
    }

    /// The rows for `items` of the playlist or podcast `key`, the first of
    /// which is at `offset` in it.
    fn page_rows(&self, key: ItemId, items: &[Item], offset: u32) -> Vec<MusicRow> {
        if is_podcast(key) {
            episode_rows(self.imp().podcast.borrow().clone(), items)
        } else {
            playlist_rows(key, items, offset)
        }
    }

    /// Loads a playlist or a podcast, which can be very long: its first
    /// page, with the place of everything after that. `quietly` keeps what
    /// is shown until the new state of it is in, as after a change to it.
    fn load_long(&self, rating_key: ItemId, quietly: bool) {
        let imp = self.imp();
        imp.rating_key.set(Some(rating_key));
        let store = imp.store.get().expect("set in constructed").clone();
        let before = self.stop_pages();
        if !quietly {
            imp.title.set_label("");
            row_list::replace_from(&store, 0, bones());
        }
        let Some(server) = Session::current().server() else {
            return;
        };
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let loaded = {
                    let asked = server.clone();
                    let (item, first) = tokio::join!(
                        runtime::run(async move { asked.item(rating_key).await }),
                        list_page(server.clone(), rating_key, 0)
                    );
                    item.and_then(|item| Ok((item, first?)))
                };
                let (item, first) = match loaded {
                    Ok(loaded) => loaded,
                    Err(err) if quietly && is_podcast(rating_key) => {
                        log::debug!("Could not list anew what is shown: {err}");
                        return;
                    }
                    Err(err) => {
                        row_list::replace_from(&store, 0, Vec::<MusicRow>::new());
                        let retry = glib::clone!(
                            #[weak]
                            view,
                            move || view.load_long(rating_key, false)
                        );
                        let what = if is_podcast(rating_key) {
                            crate::messages::load_album()
                        } else {
                            crate::messages::load_playlist()
                        };
                        crate::notify::failure_with_retry(&what, &err, retry);
                        return;
                    }
                };
                let total = first.total.max(first.items.len() as u32);
                let mut asked = std::collections::BTreeSet::from([0]);
                let mut pages = vec![(0, first.items)];
                // What was there is there again at once, wherever the user is.
                if quietly {
                    for page in before.into_iter().filter(|page| *page > 0 && page * PAGE < total) {
                        if let Ok(found) = list_page(server.clone(), rating_key, page * PAGE).await {
                            asked.insert(page);
                            pages.push((page * PAGE, found.items));
                        }
                    }
                }
                let imp = view.imp();
                imp.title.set_label(&item.title);
                let mut rows = Vec::new();
                if is_podcast(rating_key) {
                    imp.podcast.replace(item.parent_title.clone());
                    // How long it all takes is known when it is all there.
                    let whole = pages[0].1.len() as u32 >= total;
                    rows.push(MusicRow::Album {
                        link_to_artist: true,
                        tracks: total,
                        duration: match whole {
                            true => pages[0].1.iter().filter_map(|track| track.duration).sum(),
                            false => 0,
                        },
                        album: Box::new(item.clone()),
                    });
                } else {
                    rows.push(MusicRow::Playlist {
                        // What the server lists, which for a list that fills
                        // itself can be less than it claims to hold.
                        items: total,
                        duration: item.duration.unwrap_or(0),
                        playlist: Box::new(item.clone()),
                    });
                }
                rows.extend(rows_of(total, pages, |items, offset| {
                    view.page_rows(rating_key, items, offset)
                }));
                if is_podcast(rating_key) {
                    rows.push(MusicRow::Widget(imp._footer.get().upcast()));
                }
                imp.asked.replace(Some(asked));
                row_list::replace_from(&store, 0, rows);
                if !quietly || is_podcast(rating_key) {
                    view.load_extras(&item, is_podcast(rating_key));
                }
            }
        ));
        if let Some(previous) = imp.task.replace(Some(task)) {
            previous.abort();
        }
    }

    /// Loads and shows the album with this rating key.
    pub fn show(&self, rating_key: ItemId) {
        self.load(rating_key, false);
    }

    /// Asks again for what is shown and lists it anew, keeping what is
    /// there until the answer has come, and when none comes.
    pub fn reload(&self) {
        if let Some(rating_key) = self.imp().rating_key.get() {
            self.load(rating_key, true);
        }
    }

    fn load(&self, rating_key: ItemId, quiet: bool) {
        if is_podcast(rating_key) {
            return self.load_long(rating_key, quiet);
        }
        self.stop_pages();
        let imp = self.imp();
        imp.rating_key.set(Some(rating_key));
        let store = imp.store.get().expect("set in constructed").clone();
        if !quiet {
            imp.title.set_label("");
            row_list::replace_from(&store, 0, bones());
        }
        let Some(server) = Session::current().server() else {
            return;
        };
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let loaded = runtime::run(async move {
                    tokio::try_join!(server.item(rating_key), server.children(rating_key))
                })
                .await;
                match loaded {
                    Ok((album, tracks)) => {
                        view.imp().title.set_label(&album.title);
                        let mut rows = album_rows(&album, &tracks, true);
                        rows.push(MusicRow::Widget(view.imp()._footer.get().upcast()));
                        row_list::replace_from(&store, 0, rows);
                        view.load_extras(&album, true);
                    }
                    Err(err) if quiet => {
                        log::debug!("Could not list anew what is shown: {err}");
                    }
                    Err(err) => {
                        row_list::replace_from(&store, 0, Vec::<MusicRow>::new());
                        let retry = glib::clone!(
                            #[weak]
                            view,
                            move || view.show(rating_key)
                        );
                        crate::notify::failure_with_retry(
                            &crate::messages::load_album(),
                            &err,
                            retry,
                        );
                    }
                }
            }
        ));
        if let Some(previous) = imp.task.replace(Some(task)) {
            previous.abort();
        }
    }
}
