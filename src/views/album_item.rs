//! One track in an album.

use std::cell::{Cell, RefCell};

use adw::subclass::prelude::*;
use girens_model::model::Item;
use gtk::prelude::*;
use gtk::{gio, glib, CompositeTemplate};

use crate::i18n::gettext;
use crate::util;

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/album_item.ui")]
    pub struct AlbumItem {
        #[template_child]
        pub _title_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _time_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _index_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub _index_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub _playing_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _music_clip_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub _cover_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _state_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _detail_label: TemplateChild<gtk::Label>,
        /// The track the row shows.
        pub track: RefCell<Option<Item>>,
        /// Whether the menu leads to the album: in a playlist, where the
        /// tracks come from anywhere.
        pub album_link: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AlbumItem {
        const NAME: &'static str = "album_item";
        type Type = super::AlbumItem;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for AlbumItem {
        fn constructed(&self) {
            self.parent_constructed();
            let row = self.obj();

            // The menu depends on the track and on what is playing, so it is
            // made when it is asked for.
            self._menu_button.set_create_popup_func(glib::clone!(
                #[weak]
                row,
                move |button| button.set_menu_model(row.menu().as_ref())
            ));
            self._menu_button.connect_active_notify(|button| {
                if button.is_active() {
                    button.add_css_class("open");
                } else {
                    button.remove_css_class("open");
                }
            });

            let click = gtk::GestureClick::builder()
                .button(gtk::gdk::BUTTON_SECONDARY)
                .build();
            click.connect_pressed(glib::clone!(
                #[weak]
                row,
                move |click, _, _, _| {
                    click.set_state(gtk::EventSequenceState::Claimed);
                    row.imp()._menu_button.popup();
                }
            ));
            row.add_controller(click);

            // On a touch screen there is no secondary click.
            let press = gtk::GestureLongPress::builder().touch_only(true).build();
            press.connect_pressed(glib::clone!(
                #[weak]
                row,
                move |press, _, _| {
                    press.set_state(gtk::EventSequenceState::Claimed);
                    row.imp()._menu_button.popup();
                }
            ));
            row.add_controller(press);
        }
    }
    impl WidgetImpl for AlbumItem {}
    impl BoxImpl for AlbumItem {}
}

glib::wrapper! {
    pub struct AlbumItem(ObjectSubclass<imp::AlbumItem>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Default for AlbumItem {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl AlbumItem {
    /// The track the row shows.
    pub fn rating_key(&self) -> Option<girens_model::ItemId> {
        self.imp().track.borrow().as_ref().map(|track| track.rating_key)
    }

    /// Shows `track`; the row can be reused for another one at any time.
    /// With `album_link` its menu leads to the album it is on.
    pub fn set_track(&self, track: &Item, album_link: bool) {
        let imp = self.imp();
        imp.album_link.set(album_link);
        if track.view_count == 0 {
            imp._index_label.add_css_class("unplayed");
        } else {
            imp._index_label.remove_css_class("unplayed");
        }
        imp._title_label.set_text(&track.title);
        imp.track.replace(Some(track.clone()));
        self.mark_playing();
        imp._index_label.set_text(
            &track
                .index
                .map(|index| index.to_string())
                .unwrap_or_default(),
        );
        imp._time_label
            .set_text(&util::format_duration(track.duration.unwrap_or(0)));

        // An episode of a podcast: when it came out, and how much is left
        // of one that was begun.
        let detail = if followed(track) {
            let length = track.duration.unwrap_or(0);
            let left = (track.view_offset > 0 && length > track.view_offset)
                .then(|| crate::messages::time_left(&util::format_duration(length - track.view_offset)));
            util::detail_line([
                track.pending.then(crate::messages::not_fetched_yet),
                track
                    .originally_available_at
                    .as_deref()
                    .and_then(util::format_date),
                left,
            ])
        } else {
            String::new()
        };
        imp._detail_label.set_text(&detail);
        imp._detail_label.set_visible(!detail.is_empty());
        if track.pending {
            imp._title_label.add_css_class("dim-label");
        } else {
            imp._title_label.remove_css_class("dim-label");
        }

        imp._cover_image.set_visible(album_link);
        if album_link {
            imp._cover_image.set_paintable(gtk::gdk::Paintable::NONE);
            imp._cover_image.set_icon_name(Some("folder-music-symbolic"));
            if let (Some(thumb), Some(server)) = (
                track.cover().map(str::to_owned),
                crate::session::Session::current().server(),
            ) {
                let key = track.parent_rating_key.unwrap_or(track.rating_key);
                let shown = track.rating_key;
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = row)]
                    self,
                    async move {
                        let texture = crate::images::cover(&server, key, &thumb, (72, 72)).await;
                        // The row may show another track by now.
                        let still = row
                            .imp()
                            .track
                            .borrow()
                            .as_ref()
                            .is_some_and(|track| track.rating_key == shown);
                        if let (true, Some(texture)) = (still, texture) {
                            row.imp()._cover_image.set_paintable(Some(&texture));
                        }
                    }
                ));
            }
        }

        // A track with a music video gets a button to play that instead.
        let clip = track
            .primary_extra_key
            .as_deref()
            .and_then(util::rating_key_from_path);
        imp._music_clip_button.set_visible(clip.is_some());
        match clip {
            Some(clip) => {
                imp._music_clip_button
                    .set_action_target_value(Some(&clip.as_str().to_variant()));
                imp._music_clip_button
                    .set_action_name(Some("win.play-item"));
            }
            None => imp._music_clip_button.set_action_name(None),
        }
    }

    /// On the page of an album of `album_artist`: under the name of a track
    /// of someone else, or with someone else, whose it is.
    pub fn show_other_artist(&self, album_artist: Option<&str>) {
        let imp = self.imp();
        let track = imp.track.borrow();
        let Some(track) = track.as_ref().filter(|track| !followed(track)) else {
            return;
        };
        let performers = track.performers();
        let artist = performers
            .as_deref()
            .filter(|artist| !artist.is_empty() && Some(*artist) != album_artist);
        imp._detail_label.set_text(artist.unwrap_or_default());
        imp._detail_label.set_visible(artist.is_some());
    }

    /// Shows `track` as number `rank` of a list of its artist: with its
    /// cover, and under its name the album it is on. A list by how often
    /// it was played (`plays`) tells that where its length is, one by how
    /// it was rated (`stars`) its stars before the album.
    pub fn set_ranked(&self, track: &Item, rank: u32, plays: bool, stars: bool) {
        let mut shown = track.clone();
        shown.index = Some(rank);
        self.set_track(&shown, true);
        let imp = self.imp();
        // The number is a place in the list here, not whether it was played.
        imp._index_label.remove_css_class("unplayed");
        let rated = track
            .user_rating
            .filter(|rating| stars && *rating > 0.0)
            .map(|rating| {
                let full = (rating / 2.0).round().clamp(1.0, 5.0) as usize;
                format!("{}{}", "★".repeat(full), "☆".repeat(5 - full))
            });
        let detail = util::detail_line([rated, track.parent_title.clone()]);
        imp._detail_label.set_text(&detail);
        imp._detail_label.set_visible(!detail.is_empty());
        if plays {
            imp._time_label.set_text(&format!("▶ {}", track.view_count));
        }
    }

    /// What can be done with the track, for its menu.
    fn menu(&self) -> Option<gio::Menu> {
        let imp = self.imp();
        let track = imp.track.borrow();
        let track = track.as_ref()?;
        let key = track.rating_key.as_str().to_variant();
        let section = |entries: &[(String, &str, &glib::Variant)]| {
            let section = gio::Menu::new();
            for (label, action, target) in entries {
                let entry = gio::MenuItem::new(Some(label), None);
                entry.set_action_and_target_value(Some(action), Some(target));
                section.append_item(&entry);
            }
            section
        };

        let menu = gio::Menu::new();
        if crate::player::can_enqueue() {
            menu.append_section(
                None,
                &section(&[
                    (gettext("Play next"), "win.queue-next-by-id", &key),
                    (gettext("Add to play queue"), "win.queue-add-by-id", &key),
                ]),
            );
        }
        let mut entries = vec![(
            gettext("Add to playlist…"),
            "win.add-to-playlist-by-id",
            key.clone(),
        )];
        if crate::remote::Link::tied() {
            entries.push((
                gettext("Play on another device…"),
                "win.play-on-by-id",
                key.clone(),
            ));
        }
        if let (true, Some(album)) = (imp.album_link.get(), track.parent_rating_key) {
            entries.push((
                gettext("Go to album view"),
                "win.show-album-by-id",
                album.as_str().to_variant(),
            ));
        }
        let entries: Vec<_> = entries
            .iter()
            .map(|(label, action, target)| (label.clone(), *action, target))
            .collect();
        menu.append_section(None, &section(&entries));
        if super::ister::has_history(track.rating_key) {
            menu.append_section(
                None,
                &section(&[(gettext("Play history…"), "win.history-by-id", &key)]),
            );
        }
        // On the page of a playlist: its place in it.
        if let Some(entry) = track.playlist_item_id {
            let entry = entry.as_str().to_variant();
            menu.append_section(
                None,
                &section(&[
                    (gettext("Move up"), "playlist.up", &entry),
                    (gettext("Move down"), "playlist.down", &entry),
                    (gettext("Remove from playlist"), "playlist.remove", &entry),
                ]),
            );
        }
        menu.append_section(
            None,
            &section(&[if track.view_count == 0 {
                (gettext("Mark as Played"), "win.mark-as-played-by-id", &key)
            } else {
                (gettext("Mark as Unplayed"), "win.mark-as-unplayed-by-id", &key)
            }]),
        );
        Some(menu)
    }

    /// Marks the row when its track is the one that is playing, and tells
    /// whether it plays or waits.
    pub fn mark_playing(&self) {
        let imp = self.imp();
        let track = imp.track.borrow().as_ref().map(|track| track.rating_key);
        if track.is_some() && crate::player::now_playing() == track {
            imp._title_label.add_css_class("now-playing");
            imp._playing_image
                .set_icon_name(Some(if crate::player::now_paused() {
                    "media-playback-pause-symbolic"
                } else {
                    "media-playback-start-symbolic"
                }));
            imp._index_stack.set_visible_child(&*imp._playing_image);
        } else {
            imp._title_label.remove_css_class("now-playing");
            // What is followed shows its state where a song has its number.
            let state = imp.track.borrow().as_ref().and_then(|track| {
                if !followed(track) {
                    None
                } else if track.pending {
                    Some(("folder-download-symbolic", crate::messages::not_fetched_yet()))
                } else if track.is_watched() {
                    Some(("object-select-symbolic", crate::messages::played()))
                } else if track.view_offset > 0 {
                    Some(("media-playback-pause-symbolic", crate::messages::begun()))
                } else {
                    None
                }
            });
            match state {
                Some((icon, tooltip)) => {
                    imp._state_image.set_icon_name(Some(icon));
                    imp._state_image.set_tooltip_text(Some(&tooltip));
                    imp._index_stack.set_visible_child(&*imp._state_image);
                }
                None => imp._index_stack.set_visible_child(&*imp._index_label),
            }
        }
    }
}

/// Whether `track` is something one keeps up with rather than plays over
/// and over: an episode of a podcast or a chapter of a book.
fn followed(track: &Item) -> bool {
    let key = track.rating_key.as_str();
    key.starts_with("podcast") || key.starts_with("chapter-")
}
