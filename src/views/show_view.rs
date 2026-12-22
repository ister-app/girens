//! A show: its details, then the episodes of the chosen season, as one
//! virtualised list. Episodes are fetched per season, when it is chosen.

use girens_model::ItemId;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use adw::prelude::*;
use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::{gdk, gio, glib, CompositeTemplate};

use super::extras;
use super::row_list::{self, RowWidget};
use super::{List, ShowViewItem};
use crate::i18n::ngettext_f;
use crate::session::Session;
use crate::{images, runtime, util};

enum Row {
    /// The details of the show; always the first row.
    Header,
    /// Shown while the episodes are fetched.
    Loading,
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
        pub _related_heading: TemplateChild<gtk::Label>,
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
            self._whole_button.connect_clicked(glib::clone!(
                #[weak(rename_to = label)]
                self._description_label,
                move |button| {
                    label.set_lines(-1);
                    label.set_ellipsize(gtk::pango::EllipsizeMode::None);
                    button.set_visible(false);
                }
            ));
            let footer = self._footer.get();
            let store = row_list::setup(
                &self._list_view,
                move |row: &Row, previous: Option<gtk::Widget>| match row {
                    Row::Header => RowWidget::shared(&header),
                    Row::Loading => row_list::loading_row(),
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

    /// Loads and shows the show with this rating key.
    pub fn show(&self, rating_key: ItemId) {
        let imp = self.imp();
        imp.rating_key.set(Some(rating_key));
        imp._title_label.set_text("");
        imp._subtitle_label.set_text("");
        imp._description_label.set_text("");
        imp._cover_image.set_paintable(gdk::Paintable::NONE);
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
        imp._shuffle_button.set_visible(true);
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
            vec![Row::Loading],
        );

        let target = rating_key.as_str().to_variant();
        imp._play_button.set_action_target_value(Some(&target));
        imp._play_button.set_action_name(Some("win.play-item"));
        imp._shuffle_button.set_action_target_value(Some(&target));
        imp._shuffle_button
            .set_action_name(Some("win.shuffle-by-id"));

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
                        // A film is all there is of it.
                        let children = if item.kind == ItemKind::Movie {
                            Vec::new()
                        } else {
                            server.children(rating_key).await?
                        };
                        Ok::<_, girens_model::Error>((item, children))
                    })
                    .await
                };
                let (show, children) = match loaded {
                    Ok(loaded) => loaded,
                    Err(err) => {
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
                view.fill(&show, children);
                view.load_extras(&show);
                if let Some(thumb) = show.thumb.as_deref() {
                    if let Some(texture) = images::cover(&server, show.rating_key, thumb, super::Shape::Poster.size(super::COVER_WIDTH)).await {
                        view.imp()._cover_image.set_paintable(Some(&texture));
                    }
                }
            }
        ));
        if let Some(previous) = imp.task.replace(Some(task)) {
            previous.abort();
        }
    }

    /// `children` are the seasons of the show, or directly its episodes when
    /// the library does not use seasons.
    fn fill(&self, show: &Item, children: Vec<Item>) {
        let imp = self.imp();
        imp._title_label.set_text(&show.title);
        let seasons = show
            .child_count
            .filter(|count| *count > 0)
            .map(|count| ngettext_f("{} season", "{} seasons", count));
        let episodes = show
            .leaf_count
            .filter(|count| *count > 0)
            .map(|count| ngettext_f("{} episode", "{} episodes", count));
        imp._subtitle_label.set_text(&util::detail_line([
            show.year.map(|year| year.to_string()),
            seasons,
            episodes,
        ]));
        let summary = show.summary.as_deref().unwrap_or_default();
        imp._description_label.set_text(summary);
        // A long description shows its first lines, and the rest when asked.
        imp._description_label.set_lines(SUMMARY_LINES);
        imp._description_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        imp._whole_button
            .set_visible(summary.chars().count() > LONG_SUMMARY);
        imp._rating_bin
            .set_child(Some(&extras::stars(show.rating_key, show.user_rating)));
        imp._more_button
            .set_menu_model(Some(&super::cover_box::menu(show, true)));

        if show.kind == ItemKind::Movie {
            let length = show
                .duration
                .filter(|duration| *duration > 0)
                .map(super::album_view::playing_time);
            imp._subtitle_label.set_text(&util::detail_line([
                show.year.map(|year| year.to_string()),
                length,
            ]));
            imp._shuffle_button.set_visible(false);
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
        imp._season_box.set_visible(seasons.len() > 1);
        if seasons.len() > MANY_SEASONS {
            self.offer_seasons(&seasons);
            return;
        }
        let mut first: Option<gtk::ToggleButton> = None;
        for season in &seasons {
            let button = gtk::ToggleButton::with_label(&util::season_name(season));
            button.add_css_class("season-choice");
            match &first {
                Some(first) => button.set_group(Some(first)),
                None => first = Some(button.clone()),
            }
            let key = season.rating_key;
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |button| {
                    if button.is_active() {
                        view.show_season(key);
                    }
                }
            ));
            imp._season_box.append(&button);
        }
        // Activating the first toggle loads its season.
        if let Some(first) = first {
            first.set_active(true);
        }
    }

    /// Many seasons are chosen from a list, with a button to the one
    /// before and the one after: a row of buttons would fill the page.
    fn offer_seasons(&self, seasons: &[&Item]) {
        let names: Vec<String> = seasons.iter().map(|season| util::season_name(season)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let keys: Vec<ItemId> = seasons.iter().map(|season| season.rating_key).collect();
        let count = keys.len() as u32;
        let list = gtk::DropDown::from_strings(&names);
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
                    view.show_season(*key);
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
    fn show_season(&self, season: ItemId) {
        let imp = self.imp();
        imp.season.set(Some(season));
        if let Some(task) = imp.season_task.take() {
            task.abort();
        }
        if let Some(episodes) = imp.episodes.borrow().get(&season) {
            self.show_episodes(episodes);
            return;
        }
        row_list::replace_from(self.store(), 1, vec![Row::Loading]);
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
                            move || view.show_season(season)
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
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = view)]
            self,
            async move {
                // The page is as good without them: a failure is not told.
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
