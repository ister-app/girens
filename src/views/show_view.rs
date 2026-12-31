//! The page of a show, a season, an episode or a film: its details over its
//! wide picture, then the episodes of the chosen season, as one virtualised
//! list. Episodes are fetched per season, when it is chosen.

use girens_model::ItemId;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind, StreamKind};
use gtk::{gdk, gio, glib, CompositeTemplate};

use super::extras;
use super::row_list::{self, RowWidget};
use super::{List, ShowViewItem};
use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::player::{Event, Player};
use crate::session::Session;
use crate::{images, runtime, util};

enum Row {
    /// The details of the show; always the first row.
    Header,
    /// Shown while the episodes are fetched.
    Loading(i32),
    Episode(Box<Item>),
    /// Who is in it and what is like it; the last row.
    Footer,
}

/// How many lines of what a show is about are there before it is asked for.
const SUMMARY_LINES: i32 = 4;
/// From how many seasons they are chosen from a list.
const MANY_SEASONS: usize = 8;
/// From how many characters a description gets a button for the rest.
const LONG_SUMMARY: usize = 320;

/// What the rows that choose what a video plays with choose from.
#[derive(Default)]
pub struct Choices {
    /// The item, with its files as the server gave them.
    item: Option<Item>,
    /// The files in the order of the row: the one that plays first.
    files: Vec<ItemId>,
    audio: Vec<ItemId>,
    subtitles: Vec<ItemId>,
}

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/show_view.ui")]
    pub struct ShowView {
        #[template_child]
        pub _list_view: TemplateChild<gtk::ListView>,
        #[template_child]
        pub _header: TemplateChild<gtk::Box>,
        #[template_child]
        pub _scrolled_window: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub _backdrop: TemplateChild<gtk::Picture>,
        #[template_child]
        pub _hero: TemplateChild<gtk::Box>,
        #[template_child]
        pub _cover_size: TemplateChild<gtk::Box>,
        #[template_child]
        pub _parents_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _progress_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _progress_bar: TemplateChild<gtk::ProgressBar>,
        #[template_child]
        pub _progress_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _play_content: TemplateChild<adw::ButtonContent>,
        #[template_child]
        pub _restart_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _choices_box: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub _version_info: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub _audio_info: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub _version_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub _audio_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub _subtitle_row: TemplateChild<adw::ComboRow>,
        /// What the rows above choose from, and of which item.
        pub choices: RefCell<Choices>,
        /// Set while the rows are filled: what is selected then was not
        /// chosen by the user.
        pub filling_choices: Cell<bool>,
        #[template_child]
        pub _seasons_heading: TemplateChild<gtk::Label>,
        /// Whether the window is too narrow for the picture next to the text.
        pub narrow: Cell<bool>,
        /// The shape of the picture: that of a still for an episode, of a
        /// sleeve for an artist.
        pub shape: Cell<super::super::Shape>,
        #[template_child]
        pub _cover_frame: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub _albums_heading: TemplateChild<gtk::Label>,
        #[template_child]
        pub _albums_box: TemplateChild<gtk::FlowBox>,
        #[template_child]
        pub _appears_heading: TemplateChild<gtk::Label>,
        #[template_child]
        pub _appears_box: TemplateChild<gtk::FlowBox>,
        #[template_child]
        pub _credits_heading: TemplateChild<gtk::Label>,
        #[template_child]
        pub _credits_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _books_heading: TemplateChild<gtk::Label>,
        #[template_child]
        pub _books_box: TemplateChild<gtk::FlowBox>,
        #[template_child]
        pub _tracks_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _title_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _subtitle_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _description_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _whole_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _cover_image: TemplateChild<gtk::Picture>,
        #[template_child]
        pub _play_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _shuffle_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _season_box: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub _rating_bin: TemplateChild<adw::Bin>,
        #[template_child]
        pub _more_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub _footer: TemplateChild<gtk::Box>,
        #[template_child]
        pub _cast_heading: TemplateChild<gtk::Label>,
        #[template_child]
        pub _cast_scroller: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub _cast_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub _related_heading: TemplateChild<adw::Bin>,
        #[template_child]
        pub _related_list: TemplateChild<List>,
        pub extras_task: RefCell<Option<glib::JoinHandle<()>>>,
        pub store: OnceCell<gio::ListStore>,
        pub rating_key: Cell<Option<ItemId>>,
        /// Episodes of the seasons that were looked at, by rating key of the
        /// season.
        pub episodes: RefCell<HashMap<ItemId, Vec<Item>>>,
        /// The season whose episodes are shown or being fetched.
        pub season: Cell<Option<ItemId>>,
        pub task: RefCell<Option<glib::JoinHandle<()>>>,
        pub season_task: RefCell<Option<glib::JoinHandle<()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ShowView {
        const NAME: &'static str = "show_view";
        type Type = super::ShowView;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            List::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ShowView {
        fn constructed(&self) {
            self.parent_constructed();
            let view = self.obj();
            let header = self._header.get();
            // Moves the mark of the playing track among the tracks of an
            // artist: the lines are told so themselves, as on an album.
            crate::player::connect_now_playing(glib::clone!(
                #[weak(rename_to = tracks)]
                self._tracks_box,
                move || {
                    let mut child = tracks.first_child();
                    while let Some(widget) = child {
                        if let Some(rows) = widget.downcast_ref::<gtk::ListBox>() {
                            let mut row = rows.first_child();
                            while let Some(line) = row {
                                if let Some(item) = line.first_child().and_downcast_ref::<super::super::AlbumItem>() {
                                    item.mark_playing();
                                }
                                row = line.next_sibling();
                            }
                        }
                        child = widget.next_sibling();
                    }
                }
            ));
            view.connect_choices();
            row_list::stay_on_focus(
                &self._scrolled_window,
                &[header.upcast_ref(), self._footer.upcast_ref()],
            );
            self._whole_button.connect_clicked(glib::clone!(
                #[weak(rename_to = label)]
                self._description_label,
                move |button| {
                    if label.lines() == SUMMARY_LINES {
                        label.set_lines(-1);
                        label.set_ellipsize(gtk::pango::EllipsizeMode::None);
                        button.set_label(&crate::messages::less());
                    } else {
                        label.set_lines(SUMMARY_LINES);
                        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        button.set_label(&gettext("More"));
                    }
                }
            ));
            // What it is part of is a link there; its key is the address.
            self._parents_label.connect_activate_link(|label, key| {
                let _ = label.activate_action("win.show-show-by-id", Some(&key.to_variant()));
                glib::Propagation::Stop
            });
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
            let footer = self._footer.get();
            let store = row_list::setup(
                &self._list_view,
                move |row: &Row, previous: Option<gtk::Widget>| match row {
                    Row::Header => RowWidget::shared(&header),
                    Row::Loading(number) => crate::views::bones::episode_row(*number),
                    Row::Footer => RowWidget::shared(&footer),
                    Row::Episode(episode) => match previous.and_downcast::<ShowViewItem>() {
                        Some(item) => {
                            item.set_episode(episode);
                            RowWidget::activatable(&item)
                        }
                        None => RowWidget::activatable(&ShowViewItem::new(episode)),
                    },
                },
                glib::clone!(
                    #[weak]
                    view,
                    move |row: &Row| {
                        if let Row::Episode(episode) = row {
                            let key = episode.rating_key.as_str().to_variant();
                            let _ = view.activate_action("win.play-item", Some(&key));
                        }
                    }
                ),
            );
            let _ = self.store.set(store);
        }
    }

    impl WidgetImpl for ShowView {}
    impl BinImpl for ShowView {}
}

glib::wrapper! {
    pub struct ShowView(ObjectSubclass<imp::ShowView>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for ShowView {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl ShowView {
    /// The title of what is shown, for the header bar to follow.
    pub fn title_label(&self) -> gtk::Label {
        self.imp()._title_label.get()
    }

    /// The show that is currently displayed.
    pub fn rating_key(&self) -> Option<ItemId> {
        self.imp().rating_key.get()
    }

    fn store(&self) -> &gio::ListStore {
        self.imp().store.get().expect("set in constructed")
    }

    /// Lays the top of the page out for a window that is narrow or not.
    pub fn set_narrow(&self, narrow: bool) {
        let imp = self.imp();
        imp.narrow.set(narrow);
        imp._hero.set_orientation(if narrow {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        });
        imp._hero.set_spacing(if narrow { 16 } else { 28 });
        use super::Shape;
        let (width, height) = match (imp.shape.get(), narrow) {
            (Shape::Wide, true) => (240, 135),
            (Shape::Wide, false) => (336, 189),
            (Shape::Poster, true) => (150, 225),
            (Shape::Poster, false) => (220, 330),
            (Shape::Square, true) => (150, 150),
            (Shape::Square, false) => (220, 220),
        };
        imp._cover_size.set_size_request(width, height);
        // As wide as the page where that is narrow.
        imp._choices_box.set_halign(if narrow {
            gtk::Align::Fill
        } else {
            gtk::Align::Start
        });
        imp._choices_box.set_width_request(if narrow { -1 } else { 420 });
    }

    /// Has the rows that choose the file, the sound and the subtitles do
    /// so, and follow what is chosen in the player.
    fn connect_choices(&self) {
        let imp = self.imp();
        imp._version_row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |row| {
                let imp = view.imp();
                if imp.filling_choices.get() {
                    return;
                }
                let chosen = {
                    let choices = imp.choices.borrow();
                    choices
                        .item
                        .as_ref()
                        .map(|item| item.rating_key)
                        .zip(choices.files.get(row.selected() as usize).copied())
                };
                if let (Some((item, file)), Some(player)) = (chosen, Player::current()) {
                    player.choose_file(item, file);
                    // Not from inside the row telling what was chosen: it
                    // gets other lines.
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        view,
                        move || view.show_choices(None)
                    ));
                }
            }
        ));
        imp._audio_row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |row| {
                let stream = view
                    .imp()
                    .choices
                    .borrow()
                    .audio
                    .get(row.selected() as usize)
                    .copied();
                if let Some(stream) = stream {
                    view.choose_stream(StreamKind::Audio, Some(stream));
                }
            }
        ));
        imp._subtitle_row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |row| {
                // The first line is for none.
                let stream = match row.selected() {
                    0 => None,
                    nth => match view.imp().choices.borrow().subtitles.get(nth as usize - 1) {
                        Some(stream) => Some(*stream),
                        None => return,
                    },
                };
                view.choose_stream(StreamKind::Subtitle, stream);
            }
        ));
        if let Some(player) = Player::current() {
            player.connect(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |event| {
                    if !matches!(event, Event::StreamsChanged) {
                        return;
                    }
                    let shown = view
                        .imp()
                        .choices
                        .borrow()
                        .item
                        .as_ref()
                        .map(|item| item.rating_key);
                    if shown.is_some() && shown == crate::player::now_playing() {
                        view.reload_choices();
                    }
                }
            ));
        }
    }

    /// Chooses the sound or the subtitles of the file that is shown.
    fn choose_stream(&self, kind: StreamKind, stream: Option<ItemId>) {
        let imp = self.imp();
        if imp.filling_choices.get() {
            return;
        }
        let of = {
            let choices = imp.choices.borrow();
            choices
                .item
                .as_ref()
                .map(|item| item.rating_key)
                .zip(choices.files.get(imp._version_row.selected() as usize).copied())
        };
        let (Some((item, file)), Some(player)) = (of, Player::current()) else {
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                if let Err(err) = player.choose_stream(item, file, kind, stream).await {
                    crate::notify::failure(&crate::messages::change_stream(), &err);
                }
                view.reload_choices();
            }
        ));
    }

    /// Asks the server what is chosen now, and shows that.
    fn reload_choices(&self) {
        let (Some(server), Some(key)) = (Session::current().server(), self.rating_key()) else {
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let item = runtime::run(async move { server.item(key).await }).await;
                if let (Ok(item), true) = (item, view.rating_key() == Some(key)) {
                    view.show_choices(Some(&item));
                }
            }
        ));
    }

    /// Fills the rows that choose what `item` plays with, or fills them
    /// again for the item they are of. They are out of sight for what is
    /// not a video.
    fn show_choices(&self, item: Option<&Item>) {
        let imp = self.imp();
        let item = item
            .cloned()
            .or_else(|| imp.choices.borrow_mut().item.take());
        let mut item = item.filter(|item| {
            matches!(item.kind, ItemKind::Movie | ItemKind::Episode | ItemKind::Clip)
        });
        if let (Some(item), Some(player)) = (item.as_mut(), Player::current()) {
            player.as_it_plays(item);
        }
        let file = item.as_ref().and_then(|item| item.media.first());
        let streams = |kind| -> Vec<&girens_model::model::Stream> {
            file.into_iter()
                .flat_map(|file| file.parts.iter())
                .flat_map(|part| part.streams.iter())
                .filter(|stream| stream.kind() == kind)
                .collect()
        };
        let (audio, subtitles) = (streams(StreamKind::Audio), streams(StreamKind::Subtitle));
        let files: Vec<String> = item
            .iter()
            .flat_map(|item| item.media.iter())
            .map(crate::player::file_title)
            .collect();
        let strings = |titles: Vec<String>| {
            gtk::StringList::new(&titles.iter().map(String::as_str).collect::<Vec<_>>())
        };
        let selected = |streams: &[&girens_model::model::Stream]| {
            streams.iter().position(|stream| stream.selected)
        };

        let any = !files.is_empty();
        // One file or one sound is told, in a row that chooses nothing.
        imp._version_info.set_visible(files.len() == 1);
        imp._version_info
            .set_subtitle(&glib::markup_escape_text(files.first().map_or("", String::as_str)));
        imp._audio_info.set_visible(audio.len() == 1);
        imp._audio_info.set_subtitle(&glib::markup_escape_text(
            &audio.first().map(|stream| crate::player::stream_title(stream)).unwrap_or_default(),
        ));
        imp.filling_choices.set(true);
        imp._version_row.set_visible(files.len() > 1);
        imp._version_row.set_model(Some(&strings(files)));
        imp._version_row.set_selected(0);
        imp._audio_row.set_visible(audio.len() > 1);
        imp._audio_row.set_model(Some(&strings(
            audio.iter().map(|stream| crate::player::stream_title(stream)).collect(),
        )));
        imp._audio_row
            .set_selected(selected(&audio).unwrap_or(0) as u32);
        imp._subtitle_row.set_visible(!subtitles.is_empty());
        imp._subtitle_row.set_model(Some(&strings(
            std::iter::once(gettext("None"))
                .chain(subtitles.iter().map(|stream| crate::player::stream_title(stream)))
                .collect(),
        )));
        imp._subtitle_row
            .set_selected(selected(&subtitles).map_or(0, |nth| nth as u32 + 1));
        imp.filling_choices.set(false);
        // Not what the rows say of themselves: one inside a box that is out
        // of sight says it is out of sight too.
        imp._choices_box.set_visible(any);

        let choices = Choices {
            files: item.iter().flat_map(|item| item.media.iter()).map(|file| file.id).collect(),
            audio: audio.iter().map(|stream| stream.id).collect(),
            subtitles: subtitles.iter().map(|stream| stream.id).collect(),
            item,
        };
        imp.choices.replace(choices);
    }

    /// Loads and shows the show, season, episode or film with this rating key.
    pub fn show(&self, rating_key: ItemId) {
        let imp = self.imp();
        imp.rating_key.set(Some(rating_key));
        imp._title_label.set_text("");
        imp._subtitle_label.set_text("");
        imp._description_label.set_text("");
        imp._parents_label.set_visible(false);
        imp._progress_box.set_visible(false);
        imp._restart_button.set_visible(false);
        imp._seasons_heading.set_visible(false);
        imp._albums_heading.set_visible(false);
        imp._albums_box.set_visible(false);
        imp._albums_box.remove_all();
        imp._appears_heading.set_visible(false);
        imp._appears_box.set_visible(false);
        imp._appears_box.remove_all();
        imp._credits_heading.set_visible(false);
        imp._credits_box.set_visible(false);
        while let Some(child) = imp._credits_box.first_child() {
            imp._credits_box.remove(&child);
        }
        imp._books_heading.set_visible(false);
        imp._books_box.set_visible(false);
        imp._books_box.remove_all();
        self.show_tracks(Vec::new());
        imp._cover_image.set_paintable(gdk::Paintable::NONE);
        imp._backdrop.set_paintable(gdk::Paintable::NONE);
        imp.episodes.borrow_mut().clear();
        imp.season.set(None);
        if let Some(task) = imp.season_task.take() {
            task.abort();
        }
        while let Some(button) = imp._season_box.first_child() {
            imp._season_box.remove(&button);
        }
        imp._season_box.set_visible(false);
        imp._rating_bin.set_child(gtk::Widget::NONE);
        imp._more_button.set_menu_model(gtk::gio::MenuModel::NONE);
        imp._shuffle_button.set_visible(false);
        for part in [
            imp._cast_heading.upcast_ref::<gtk::Widget>(),
            imp._cast_scroller.upcast_ref(),
            imp._related_heading.upcast_ref(),
            imp._related_list.upcast_ref(),
        ] {
            part.set_visible(false);
        }
        if let Some(task) = imp.extras_task.take() {
            task.abort();
        }
        row_list::restart(
            &imp._list_view,
            self.store(),
            Row::Header,
            (0..6).map(Row::Loading).collect(),
        );

        let target = rating_key.as_str().to_variant();
        imp._play_button.set_action_target_value(Some(&target));
        imp._play_button.set_action_name(Some("win.play-item"));
        imp._restart_button.set_action_target_value(Some(&target));
        imp._restart_button
            .set_action_name(Some("win.play-item-from-beginning"));
        imp._shuffle_button.set_action_target_value(Some(&target));
        imp._shuffle_button
            .set_action_name(Some("win.shuffle-by-id"));
        self.load(rating_key, true);
    }

    /// Asks again what the page shows, after something about it changed:
    /// what is on it stays until the answer is there, and so does the
    /// season that was chosen.
    pub fn refresh(&self) {
        if let Some(key) = self.rating_key() {
            self.load(key, false);
        }
    }

    fn load(&self, rating_key: ItemId, first: bool) {
        let imp = self.imp();
        let Some(server) = Session::current().server() else {
            return;
        };
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                let loaded = {
                    let server = server.clone();
                    runtime::run(async move {
                        let item = server.item(rating_key).await?;
                        // A film or an episode is all there is of it.
                        let mut item = item;
                        let children = match item.kind {
                            ItemKind::Show | ItemKind::Season => server.children(rating_key).await?,
                            ItemKind::Artist => {
                                let (albums, tracks) = tokio::try_join!(
                                    server.children(rating_key),
                                    server.all_leaves(rating_key)
                                )?;
                                item.leaf_count = Some(tracks.len() as u32);
                                with_other_albums(&server, albums, &tracks).await
                            }
                            _ => Vec::new(),
                        };
                        Ok::<_, girens_model::Error>((item, children))
                    })
                    .await
                };
                let (show, children) = match loaded {
                    Ok(loaded) => loaded,
                    Err(err) => {
                        if !first {
                            log::warn!("Could not ask for {rating_key} again: {err}");
                            return;
                        }
                        row_list::replace_from(view.store(), 1, Vec::<Row>::new());
                        let retry = glib::clone!(
                            #[weak]
                            view,
                            move || view.show(rating_key)
                        );
                        crate::notify::failure_with_retry(
                            &crate::messages::load_show(),
                            &err,
                            retry,
                        );
                        return;
                    }
                };
                view.fill(&show, children, first);
                if !first {
                    return;
                }
                view.load_extras(&show);
                let imp = view.imp();
                let (cover, shape) = (show.thumb.clone(), imp.shape.get());
                let art = show.art.clone();
                let key = show.rating_key;
                if let Some(thumb) = cover {
                    let size = match shape {
                        super::Shape::Wide => (336, 189),
                        super::Shape::Square => (220, 220),
                        super::Shape::Poster => (220, 330),
                    };
                    if let Some(texture) = images::cover(&server, key, &thumb, size).await {
                        imp._cover_image.set_paintable(Some(&texture));
                    }
                }
                if let Some(art) = art {
                    if let Some(texture) = images::cover(&server, key, &art, (1280, 720)).await {
                        imp._backdrop.set_paintable(Some(&texture));
                    }
                }
            }
        ));
        if let Some(previous) = imp.task.replace(Some(task)) {
            previous.abort();
        }
    }

    /// `children` are the seasons of the show, or directly its episodes when
    /// the library does not use seasons, or the episodes of a season.
    fn fill(&self, show: &Item, children: Vec<Item>, first: bool) {
        let imp = self.imp();
        let kind = show.kind;
        imp._title_label.set_text(&show.title);
        imp.shape.set(match kind {
            ItemKind::Episode | ItemKind::Clip => super::Shape::Wide,
            ItemKind::Artist => super::Shape::Square,
            _ => super::Shape::Poster,
        });
        // An artist is pictured in a circle, as on a tile.
        if kind == ItemKind::Artist {
            imp._cover_frame.add_css_class("round");
        } else {
            imp._cover_frame.remove_css_class("round");
        }
        self.set_narrow(imp.narrow.get());

        // What it is part of.
        let link = |key: Option<ItemId>, title: Option<&str>| match (key, title) {
            (Some(key), Some(title)) if !title.is_empty() => Some(format!(
                "<a href=\"{}\">{}</a>",
                glib::markup_escape_text(key.as_str()),
                glib::markup_escape_text(title)
            )),
            _ => None,
        };
        let parents: Vec<String> = match kind {
            ItemKind::Episode => [
                link(show.grandparent_rating_key, show.grandparent_title.as_deref()),
                link(show.parent_rating_key, show.parent_title.as_deref()),
            ]
            .into_iter()
            .flatten()
            .collect(),
            ItemKind::Season => link(show.parent_rating_key, show.parent_title.as_deref())
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        imp._parents_label.set_markup(&parents.join(" · "));
        imp._parents_label.set_visible(!parents.is_empty());

        let seasons = show
            .child_count
            .filter(|count| *count > 0 && kind == ItemKind::Show)
            .map(|count| ngettext_f("{} season", "{} seasons", count));
        let episodes = show.leaf_count.filter(|count| *count > 0).map(|count| {
            if kind == ItemKind::Artist {
                super::album_view::song_count(count)
            } else {
                ngettext_f("{} episode", "{} episodes", count)
            }
        });
        let albums = (kind == ItemKind::Artist && !children.is_empty())
            .then(|| super::album_view::album_count(children.len() as u32));
        let length = show
            .duration
            .filter(|duration| *duration > 0 && kind.is_playable())
            .map(super::album_view::playing_time);
        let number = match kind {
            ItemKind::Episode => show.season_episode().map(|number| number.to_uppercase()),
            _ => None,
        };
        let released = match kind {
            ItemKind::Episode => show
                .originally_available_at
                .as_deref()
                .and_then(util::format_date),
            _ => show.year.map(|year| year.to_string()),
        };
        let genres: Vec<&str> = show.genres.iter().take(3).map(|genre| genre.tag.as_str()).collect();
        // What people at large think of it, with a star before it.
        let thought = show
            .audience_rating
            .filter(|rating| *rating > 0.0)
            .map(|rating| format!("★ {rating:.1}"));
        imp._subtitle_label.set_text(&util::detail_line([
            number,
            released,
            seasons,
            albums,
            episodes,
            length,
            show.content_rating.clone(),
            thought,
            (!genres.is_empty()).then(|| genres.join(", ")),
            show.studio.clone(),
            show.status.clone(),
        ]));
        imp._subtitle_label
            .set_visible(!imp._subtitle_label.text().is_empty());

        // How far the user is.
        let progress = super::cover_box::progress(show);
        let played = show.is_watched() && progress.is_none();
        imp._progress_box.set_visible(progress.is_some() || played);
        imp._progress_bar.set_visible(progress.is_some());
        imp._progress_bar.set_fraction(progress.unwrap_or(0.0));
        imp._progress_label.set_text(&match (played, kind.is_playable(), show.duration) {
            (true, ..) => gettext("Played"),
            (false, true, Some(duration)) if duration > show.view_offset => gettext_f(
                "{} left",
                &[&super::album_view::playing_time(duration - show.view_offset)],
            ),
            (false, false, _) => match (show.viewed_leaf_count, show.leaf_count) {
                (Some(viewed), Some(total)) => gettext_f(
                    "{0} of {1} played",
                    &[&viewed.to_string(), &total.to_string()],
                ),
                _ => String::new(),
            },
            _ => String::new(),
        });

        // Going on where the user was is what the first button does.
        let resumes = kind.is_playable() && show.view_offset > 0;
        imp._play_content.set_label(&if resumes {
            gettext_f("Resume from {}", &[&util::format_duration(show.view_offset)])
        } else {
            gettext("Play")
        });
        imp._play_button.set_action_name(Some(if resumes {
            "win.resume-item"
        } else {
            "win.play-item"
        }));
        imp._restart_button.set_visible(resumes);
        self.show_choices(Some(show));
        // Someone of a cast has the page of an artist. Without albums
        // there is nothing of them to play, and one the server has no
        // item for cannot be rated or put anywhere either.
        let plays = kind != ItemKind::Artist || show.child_count != Some(0);
        let known = !show.rating_key.as_str().starts_with(crate::backend::PERSON);
        imp._play_button.set_visible(plays);
        imp._shuffle_button.set_visible(
            plays && matches!(kind, ItemKind::Show | ItemKind::Season | ItemKind::Artist),
        );
        imp._rating_bin.set_visible(known);
        imp._more_button.set_visible(known);

        let summary = show.summary.as_deref().unwrap_or_default();
        if first || imp._description_label.text() != summary {
            imp._description_label.set_text(summary);
            imp._description_label.set_visible(!summary.is_empty());
            // A long description shows its first lines, and the rest when asked.
            imp._description_label.set_lines(SUMMARY_LINES);
            imp._description_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            imp._whole_button.set_label(&gettext("More"));
            imp._whole_button
                .set_visible(summary.chars().count() > LONG_SUMMARY);
        }
        if first {
            imp._rating_bin
                .set_child(Some(&extras::stars(show.rating_key, show.user_rating)));
        }
        imp._more_button
            .set_menu_model(Some(&super::cover_box::menu(show, true)));

        if kind == ItemKind::Artist {
            self.show_albums(show.rating_key, &children);
        }
        if !matches!(kind, ItemKind::Show | ItemKind::Season) {
            row_list::replace_from(self.store(), 1, vec![Row::Footer]);
            return;
        }

        if children.iter().all(|child| child.kind == ItemKind::Episode) {
            self.show_episodes(&children);
            return;
        }

        // One toggle per season, like tabs.
        let seasons: Vec<&Item> = children
            .iter()
            .filter(|child| child.kind == ItemKind::Season)
            .collect();
        // The season that was chosen stays; a page that opens shows the
        // first season the user has not finished.
        let chosen = imp
            .season
            .get()
            .filter(|chosen| seasons.iter().any(|season| season.rating_key == *chosen))
            .or_else(|| {
                seasons
                    .iter()
                    .find(|season| !season.is_watched())
                    .map(|season| season.rating_key)
            })
            .or_else(|| seasons.first().map(|season| season.rating_key));
        // What was fetched of the seasons may be out of date.
        imp.episodes.borrow_mut().clear();
        while let Some(button) = imp._season_box.first_child() {
            imp._season_box.remove(&button);
        }
        imp._season_box.set_visible(seasons.len() > 1);
        imp._seasons_heading.set_visible(seasons.len() > 1);
        imp.season.set(None);
        if seasons.len() > MANY_SEASONS {
            self.offer_seasons(&seasons, chosen, !first);
            return;
        }
        let mut group: Option<gtk::ToggleButton> = None;
        let mut active: Option<gtk::ToggleButton> = None;
        for season in &seasons {
            let button = gtk::ToggleButton::with_label(&util::season_name(season));
            // A season that was played to the end says so.
            if season.is_watched() {
                let content = adw::ButtonContent::builder()
                    .label(util::season_name(season))
                    .icon_name("object-select-symbolic")
                    .build();
                button.set_child(Some(&content));
                button.set_tooltip_text(Some(&gettext("Played")));
            }
            button.add_css_class("season-choice");
            match &group {
                Some(first) => button.set_group(Some(first)),
                None => group = Some(button.clone()),
            }
            let key = season.rating_key;
            let quiet = !first;
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |button| {
                    if button.is_active() {
                        // Only the season that shows when the page is asked
                        // again keeps its rows meanwhile.
                        let again = quiet && view.imp().season.get().is_none();
                        view.show_season(key, again);
                    }
                }
            ));
            if Some(key) == chosen {
                active = Some(button.clone());
            }
            imp._season_box.append(&button);
        }
        // Activating the toggle loads its season.
        if let Some(active) = active.or(group) {
            active.set_active(true);
        }
    }

    /// The albums of the artist `own`, and under a heading of their own
    /// those of others the artist is on, as tiles.
    fn show_albums(&self, own: ItemId, albums: &[Item]) {
        let imp = self.imp();
        let width = if imp.narrow.get() { 140 } else { super::COVER_WIDTH };
        // An album that does not say whose it is, is taken for the artist's.
        let (others, mine): (Vec<&Item>, Vec<&Item>) = albums
            .iter()
            .partition(|album| album.parent_rating_key.is_some_and(|key| key != own));
        let fill = |heading: &gtk::Label, tiles: &gtk::FlowBox, albums: &[&Item], whose: bool| {
            tiles.remove_all();
            for album in albums {
                let mut shown = (*album).clone();
                if !whose {
                    // An album of the artist says when it came out, not
                    // once more whose it is.
                    shown.parent_title = album.year.map(|year| year.to_string());
                    shown.parent_rating_key = None;
                }
                let tile = super::CoverBox::new(false);
                tile.set_item(&shown, width, false);
                let child = gtk::FlowBoxChild::builder()
                    .child(&tile)
                    .focusable(false)
                    .build();
                tiles.append(&child);
            }
            heading.set_visible(!albums.is_empty());
            tiles.set_visible(!albums.is_empty());
        };
        fill(&imp._albums_heading, &imp._albums_box, &mine, false);
        fill(&imp._appears_heading, &imp._appears_box, &others, true);
    }

    /// The books an artist wrote, as tiles under the albums.
    fn show_books(&self, books: &[Item]) {
        let imp = self.imp();
        let width = if imp.narrow.get() { 140 } else { super::COVER_WIDTH };
        imp._books_box.remove_all();
        for book in books {
            let tile = super::CoverBox::new(false);
            tile.set_item(book, width, false);
            let child = gtk::FlowBoxChild::builder().child(&tile).focusable(false).build();
            imp._books_box.append(&child);
        }
        imp._books_heading.set_visible(!books.is_empty());
        imp._books_box.set_visible(!books.is_empty());
    }

    /// The films and series an artist is in, a line for each: its poster,
    /// its name, and under it the year, in how many episodes the artist is
    /// and who the artist plays.
    fn show_credits(&self, credits: &[girens_model::Credit]) {
        let imp = self.imp();
        while let Some(child) = imp._credits_box.first_child() {
            imp._credits_box.remove(&child);
        }
        imp._credits_heading.set_visible(!credits.is_empty());
        imp._credits_box.set_visible(!credits.is_empty());
        if credits.is_empty() {
            return;
        }
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .margin_start(6)
            .margin_end(6)
            .css_classes(["track-list"])
            .build();
        let server = Session::current().server();
        for credit in credits {
            let item = &credit.item;
            let poster = gtk::Picture::builder()
                .content_fit(gtk::ContentFit::Cover)
                .width_request(44)
                .height_request(66)
                .can_shrink(true)
                .overflow(gtk::Overflow::Hidden)
                .valign(gtk::Align::Center)
                .css_classes(["queue-cover", "album-cover"])
                .build();
            let title = gtk::Label::builder()
                .label(&item.title)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let detail = util::detail_line([
                item.year.map(|year| year.to_string()),
                (credit.episodes > 0).then(|| ngettext_f("{} episode", "{} episodes", credit.episodes)),
                credit.role.clone(),
            ]);
            let detail = gtk::Label::builder()
                .label(&detail)
                .visible(!detail.is_empty())
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["caption", "dim-label"])
                .build();
            let texts = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .valign(gtk::Align::Center)
                .hexpand(true)
                .spacing(2)
                .build();
            texts.append(&title);
            texts.append(&detail);
            let line = gtk::Box::builder().spacing(12).margin_start(4).margin_end(4).build();
            line.append(&poster);
            line.append(&texts);
            // A film has a page as a series has.
            let row = gtk::ListBoxRow::builder()
                .child(&line)
                .action_name("win.show-show-by-id")
                .action_target(&item.rating_key.as_str().to_variant())
                .build();
            rows.append(&row);
            if let (Some(thumb), Some(server)) = (item.thumb.clone(), server.clone()) {
                let key = item.rating_key;
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    poster,
                    async move {
                        if let Some(texture) = images::cover(&server, key, &thumb, (44, 66)).await {
                            poster.set_paintable(Some(&texture));
                        }
                    }
                ));
            }
        }
        imp._credits_box.append(&rows);
    }

    /// The tracks of an artist above the albums: a tab for each of `lists`
    /// that has any, and the tracks of the chosen one as lines, the first
    /// few until more are asked for.
    fn show_tracks(&self, lists: Vec<(String, Vec<Item>)>) {
        /// How many lines show before more are asked for.
        const FEW: usize = 5;
        let imp = self.imp();
        while let Some(child) = imp._tracks_box.first_child() {
            imp._tracks_box.remove(&child);
        }
        let lists: Vec<(usize, String, Vec<Item>)> = lists
            .into_iter()
            .enumerate()
            .filter(|(_, (_, tracks))| !tracks.is_empty())
            .map(|(place, (title, tracks))| (place, title, tracks))
            .collect();
        imp._tracks_box.set_visible(!lists.is_empty());
        if lists.is_empty() {
            return;
        }
        let tabs = adw::ToggleGroup::builder()
            .halign(gtk::Align::Start)
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .margin_bottom(6)
            .css_classes(["round"])
            .build();
        for (place, title, _) in &lists {
            tabs.add(adw::Toggle::builder().name(place.to_string()).label(title).build());
        }
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .margin_start(6)
            .margin_end(6)
            .css_classes(["track-list"])
            .build();
        // A track plays its list: the rest of it follows.
        let artist = self.rating_key();
        rows.connect_row_activated(glib::clone!(
            #[weak]
            tabs,
            move |rows, row| {
                let track = row.child().and_downcast::<super::AlbumItem>().and_then(|line| line.rating_key());
                if let (Some(artist), Some(list), Some(track)) = (artist, tabs.active_name(), track) {
                    let target = (artist.as_str(), list.as_str(), track.as_str()).to_variant();
                    let _ = rows.activate_action("win.play-artist-list", Some(&target));
                }
            }
        ));
        let more = gtk::Button::builder()
            .label(gettext("More"))
            .halign(gtk::Align::Start)
            .margin_start(12)
            .css_classes(["flat"])
            .build();
        let whole = Rc::new(Cell::new(false));
        let fill = Rc::new(glib::clone!(
            #[weak]
            tabs,
            #[weak]
            rows,
            #[weak]
            more,
            #[strong]
            whole,
            move || {
                let chosen = tabs.active_name();
                let Some((place, _, tracks)) =
                    lists.iter().find(|(place, _, _)| chosen.as_deref() == Some(place.to_string().as_str()))
                else {
                    return;
                };
                rows.remove_all();
                let shown = if whole.get() { tracks.len() } else { FEW.min(tracks.len()) };
                for (rank, track) in tracks.iter().take(shown).enumerate() {
                    let line = super::AlbumItem::default();
                    // The first list is by how often, the third by how well.
                    line.set_ranked(track, rank as u32 + 1, *place == 0, *place == 2);
                    let row = gtk::ListBoxRow::builder().child(&line).css_classes(["ranked-track"]).build();
                    rows.append(&row);
                }
                more.set_visible(tracks.len() > FEW);
                more.set_label(&if whole.get() { crate::messages::less() } else { gettext("More") });
            }
        ));
        tabs.connect_active_name_notify(glib::clone!(
            #[strong]
            fill,
            #[strong]
            whole,
            move |_| {
                whole.set(false);
                fill();
            }
        ));
        more.connect_clicked(glib::clone!(
            #[strong]
            fill,
            move |_| {
                whole.set(!whole.get());
                fill();
            }
        ));
        fill();
        imp._tracks_box.append(&tabs);
        imp._tracks_box.append(&rows);
        imp._tracks_box.append(&more);
    }

    /// Many seasons are chosen from a list, with a button to the one
    /// before and the one after: a row of buttons would fill the page.
    fn offer_seasons(&self, seasons: &[&Item], chosen: Option<ItemId>, quiet: bool) {
        let names: Vec<String> = seasons.iter().map(|season| util::season_name(season)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let keys: Vec<ItemId> = seasons.iter().map(|season| season.rating_key).collect();
        let count = keys.len() as u32;
        let list = gtk::DropDown::from_strings(&names);
        if let Some(at) = chosen.and_then(|chosen| keys.iter().position(|key| *key == chosen)) {
            list.set_selected(at as u32);
        }
        let before = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text(crate::i18n::gettext("Previous"))
            .build();
        let after = gtk::Button::builder()
            .icon_name("go-next-symbolic")
            .tooltip_text(crate::i18n::gettext("Next"))
            .build();
        for (button, forward) in [(&before, false), (&after, true)] {
            button.connect_clicked(glib::clone!(
                #[weak]
                list,
                move |_| {
                    let at = list.selected();
                    let to = if forward { at + 1 } else { at.saturating_sub(1) };
                    if to < count {
                        list.set_selected(to);
                    }
                }
            ));
        }
        let chosen = glib::clone!(
            #[weak(rename_to = view)]
            self,
            #[weak]
            before,
            #[weak]
            after,
            move |list: &gtk::DropDown| {
                let at = list.selected();
                before.set_sensitive(at > 0);
                after.set_sensitive(at + 1 < count);
                if let Some(key) = keys.get(at as usize) {
                    let again = quiet && view.imp().season.get().is_none();
                    view.show_season(*key, again);
                }
            }
        );
        chosen(&list);
        list.connect_selected_notify(chosen);
        let row = gtk::Box::builder().css_classes(["linked"]).build();
        row.append(&before);
        row.append(&list);
        row.append(&after);
        self.imp()._season_box.append(&row);
    }

    /// Shows a season, fetching its episodes the first time.
    /// With `quiet` the rows that are there stay until the new ones are.
    fn show_season(&self, season: ItemId, quiet: bool) {
        let imp = self.imp();
        imp.season.set(Some(season));
        if let Some(task) = imp.season_task.take() {
            task.abort();
        }
        if let Some(episodes) = imp.episodes.borrow().get(&season) {
            self.show_episodes(episodes);
            return;
        }
        if !quiet {
            row_list::replace_from(self.store(), 1, (0..6).map(Row::Loading).collect());
        }
        let Some(server) = Session::current().server() else {
            return;
        };
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                match runtime::run(async move { server.children(season).await }).await {
                    Ok(episodes) => {
                        let imp = view.imp();
                        if imp.season.get() == Some(season) {
                            view.show_episodes(&episodes);
                        }
                        imp.episodes.borrow_mut().insert(season, episodes);
                    }
                    Err(err) => {
                        row_list::replace_from(view.store(), 1, Vec::<Row>::new());
                        let retry = glib::clone!(
                            #[weak]
                            view,
                            move || view.show_season(season, false)
                        );
                        crate::notify::failure_with_retry(
                            &crate::messages::load_episodes(),
                            &err,
                            retry,
                        );
                    }
                }
            }
        ));
        imp.season_task.replace(Some(task));
    }

    /// Fetches who is in it and what is like it, for under the episodes.
    fn load_extras(&self, show: &Item) {
        let imp = self.imp();
        let Some(server) = Session::current().server() else {
            return;
        };
        let key = show.rating_key;
        let artist = show.kind == ItemKind::Artist;
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                // The page is as good without them: a failure is not told.
                if artist {
                    let found = runtime::run(async move { server.artist_discover(key, 10).await }).await;
                    let found = found.unwrap_or_default();
                    view.show_tracks(vec![
                        (crate::messages::most_played(), found.most_played),
                        (crate::messages::recently_played(), found.recently_played),
                        (crate::messages::highest_rated(), found.highest_rated),
                        (gettext("Recently added"), found.recently_added),
                    ]);
                    view.show_books(&found.books);
                    view.show_credits(&found.credits);
                    return;
                }
                let (cast, related) = runtime::run(async move {
                    tokio::join!(server.cast(key), server.related(key, 16))
                })
                .await;
                let imp = view.imp();
                let cast = cast.unwrap_or_default();
                extras::fill_cast(&imp._cast_box, &cast);
                imp._cast_heading.set_visible(!cast.is_empty());
                imp._cast_scroller.set_visible(!cast.is_empty());
                let related = related.unwrap_or_default();
                imp._related_heading.set_visible(!related.is_empty());
                // Films and shows by their poster, in a row as high as any.
                imp._related_list.set_visible(!related.is_empty());
                imp._related_list.set_items(related);
            }
        ));
        if let Some(previous) = imp.extras_task.replace(Some(task)) {
            previous.abort();
        }
    }

    fn show_episodes(&self, episodes: &[Item]) {
        let rows = episodes
            .iter()
            .map(|episode| Row::Episode(Box::new(episode.clone())))
            .chain([Row::Footer])
            .collect();
        // The header stays; only the episodes are exchanged.
        row_list::replace_from(self.store(), 1, rows);
    }
}

/// The albums of an artist with those the server leaves out of them but
/// that hold `tracks` of the artist, as compilations: all that plays for
/// the artist can be found on the page then.
async fn with_other_albums(
    server: &crate::backend::Server,
    mut albums: Vec<Item>,
    tracks: &[Item],
) -> Vec<Item> {
    let mut missing: Vec<ItemId> = tracks
        .iter()
        .filter_map(|track| track.parent_rating_key)
        .filter(|key| !albums.iter().any(|album| album.rating_key == *key))
        .collect();
    missing.sort();
    missing.dedup();
    let mut more = Vec::new();
    for key in missing {
        match server.item(key).await {
            Ok(album) => more.push(album),
            Err(err) => log::warn!("Could not load album {key}: {err}"),
        }
    }
    more.sort_by_key(|album| std::cmp::Reverse(album.year));
    albums.extend(more);
    albums
}
