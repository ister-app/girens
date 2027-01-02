use girens_model::ItemId;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use girens_plex::myplex::Resource;
use girens_model::Error;
use gtk::{gdk, gio, glib, CompositeTemplate};

use crate::application::{Application, LaunchOptions};
use crate::config;
use crate::i18n::{gettext, gettext_f};
use crate::player::{Event, PlayTarget, Player, StartMode};
use crate::runtime;
use crate::session::Session;
use crate::store::SyncEntry;
use crate::sync::{self, Sync};
use crate::views::{
    self, Destination, DownloadMenu, LoginRequest, MediaControls, ProfileDialog, SyncDialog,
    SyncSettings,
};

/// Pause in typing after which a search starts.
const SEARCH_DELAY: std::time::Duration = std::time::Duration::from_millis(300);
/// Seconds between attempts to reach a server that went away.
const RECONNECT_INTERVAL: u32 = 10;
/// Pause in resizing after which the layout adapts to the new width.
const LAYOUT_DELAY: std::time::Duration = std::time::Duration::from_millis(200);

mod connection;
mod navigation;
mod playback;

use navigation::Location;

mod imp {
    use super::*;

    #[derive(CompositeTemplate)]
    #[template(resource = "/nl/g4d/Girens/main_window.ui")]
    pub struct PlexWindow {
        #[template_child(id = "_viewStack_frame")]
        pub frame_stack: TemplateChild<adw::ViewStack>,
        #[template_child]
        pub _login_view: TemplateChild<views::LoginView>,
        #[template_child]
        pub _loading_view: TemplateChild<views::LoadingView>,
        #[template_child]
        pub _split_view: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub _content_box_wrapper: TemplateChild<gtk::Box>,
        #[template_child]
        pub _sidebar_box: TemplateChild<views::SidebarBox>,
        #[template_child]
        pub _profile_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _offline_banner: TemplateChild<adw::Banner>,
        #[template_child]
        pub _menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub _avatar_image: TemplateChild<gtk::Image>,

        #[template_child]
        pub _nav: TemplateChild<adw::NavigationView>,
        /// The pages that lie on top of each other, the lowest first.
        pub pages: RefCell<Vec<navigation::Shown>>,
        /// The pages of the sidebar that were opened, to come back to.
        pub roots: RefCell<Vec<navigation::Shown>>,
        pub search_page: RefCell<Option<navigation::Shown>>,
        pub search_entry: RefCell<Option<gtk::SearchEntry>>,
        pub search_places: RefCell<Option<gtk::DropDown>>,
        pub player_page: OnceCell<navigation::Shown>,
        /// What is around the video, to hide its header bar.
        pub player_toolbar: OnceCell<adw::ToolbarView>,
        #[template_child]
        pub _busy_bar: TemplateChild<gtk::ProgressBar>,
        /// Keeps the busy bar moving while it is shown.
        pub busy_pulse: RefCell<Option<glib::SourceId>>,
        /// Where the video plays: one page, made here and not in the template.
        pub _player_view: views::PlayerView,
        #[template_child]
        pub _media_box_music: TemplateChild<views::MediaBoxMusic>,
        #[template_child]
        pub _sheet: TemplateChild<adw::BottomSheet>,

        #[template_child]
        pub _sync_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub _sync_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub _download_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub _remote_button: TemplateChild<gtk::MenuButton>,

        #[template_child]
        pub _menu_popover: TemplateChild<gtk::Popover>,
        #[template_child]
        pub _about_button: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub _shortcuts_button: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub _preferences_button: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub _sleep_button: TemplateChild<adw::ActionRow>,

        pub settings: gio::Settings,
        pub session: Rc<Session>,
        pub launch_options: RefCell<LaunchOptions>,
        /// The servers offered in the sidebar, in the same order.
        pub servers: RefCell<Vec<Resource>>,
        pub player: OnceCell<Player>,
        pub sync_dialog: OnceCell<SyncDialog>,
        /// The dialog with accounts and profiles, while it is open.
        pub accounts_dialog: glib::WeakRef<ProfileDialog>,
        pub music_controls: OnceCell<MediaControls>,
        /// Cookie of the idle inhibitor that is held while video plays.
        pub inhibit_cookie: Cell<Option<u32>>,
        /// Whether a video is loaded, and whether it is paused.
        pub video_playing: Cell<bool>,
        pub video_paused: Cell<bool>,
        /// Set while the page of a video waits for the user to choose where
        /// it starts, with nothing playing.
        pub resume_pending: Cell<bool>,
        /// Set once playback was ended for closing the window.
        pub closing: Cell<bool>,
        pub search_timeout: RefCell<Option<glib::SourceId>>,
        /// Set while the connection to the server is being checked or restored.
        pub checking_connection: Cell<bool>,
        /// Set while the server is tried again from the downloads.
        pub reconnecting: Cell<bool>,
        pub layout_timeout: RefCell<Option<glib::SourceId>>,
    }

    impl Default for PlexWindow {
        fn default() -> Self {
            let settings = gio::Settings::new(config::APP_ID);
            Self {
                frame_stack: TemplateChild::default(),
                _login_view: TemplateChild::default(),
                _loading_view: TemplateChild::default(),
                _split_view: TemplateChild::default(),
                _content_box_wrapper: TemplateChild::default(),
                _sidebar_box: TemplateChild::default(),
                _profile_button: TemplateChild::default(),
                _offline_banner: TemplateChild::default(),
                _menu_button: TemplateChild::default(),
                _avatar_image: TemplateChild::default(),
                _nav: TemplateChild::default(),
                pages: RefCell::default(),
                roots: RefCell::default(),
                search_page: RefCell::new(None),
                search_entry: RefCell::new(None),
                search_places: RefCell::new(None),
                player_page: OnceCell::new(),
                player_toolbar: OnceCell::new(),
                _busy_bar: TemplateChild::default(),
                busy_pulse: RefCell::new(None),
                _player_view: views::PlayerView::default(),
                _media_box_music: TemplateChild::default(),
                _sheet: TemplateChild::default(),
                _sync_button: TemplateChild::default(),
                _sync_image: TemplateChild::default(),
                _download_button: TemplateChild::default(),
                _remote_button: TemplateChild::default(),
                _menu_popover: TemplateChild::default(),
                _about_button: TemplateChild::default(),
                _shortcuts_button: TemplateChild::default(),
                _preferences_button: TemplateChild::default(),
                _sleep_button: TemplateChild::default(),
                session: Session::current(),
                settings,
                launch_options: RefCell::default(),
                servers: RefCell::default(),
                player: OnceCell::new(),
                sync_dialog: OnceCell::new(),
                accounts_dialog: glib::WeakRef::new(),
                music_controls: OnceCell::new(),
                inhibit_cookie: Cell::new(None),
                video_playing: Cell::new(false),
                video_paused: Cell::new(false),
                resume_pending: Cell::new(false),
                closing: Cell::new(false),
                search_timeout: RefCell::new(None),
                checking_connection: Cell::new(false),
                reconnecting: Cell::new(false),
                layout_timeout: RefCell::new(None),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PlexWindow {
        const NAME: &'static str = "PlexWindow";
        type Type = super::PlexWindow;
        type ParentType = adw::ApplicationWindow;

        fn class_init(klass: &mut Self::Class) {
            views::ensure_types();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for PlexWindow {
        fn constructed(&self) {
            self.parent_constructed();
            let window = self.obj();

            if config::BUILD_TYPE == "debug" {
                window.add_css_class("devel");
            }
            window.load_css();
            window.setup_toasts();
            window.restore_size();
            window.setup_callbacks();
            window.setup_player();
            window.setup_actions();
            window.setup_layout();
            window.setup_navigation();
            window.setup_shortcuts();

            #[cfg(debug_assertions)]
            crate::debug::schedule_screenshot(window.upcast_ref());

            glib::spawn_future_local(glib::clone!(
                #[weak]
                window,
                async move { window.start().await }
            ));
        }
    }

    impl WidgetImpl for PlexWindow {}

    impl WindowImpl for PlexWindow {
        fn close_request(&self) -> glib::Propagation {
            let window = self.obj();
            window.save_size();
            let playing = self.player.get().filter(|player| player.is_playing());
            if !self.closing.get() && crate::background::stays() {
                // A server runs on this computer, or it helps one: Girens
                // stays, out of sight, and only what plays here ends.
                if let Some(player) = playing {
                    player.stop();
                }
                window.set_visible(false);
                if let Some(app) = window.application() {
                    crate::background::hidden(app.upcast_ref());
                }
                return glib::Propagation::Stop;
            }
            if let (Some(player), false) = (playing, self.closing.get()) {
                // Tell the server where playback stopped before going away.
                self.closing.set(true);
                window.set_visible(false);
                let player = player.clone();
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    window,
                    async move {
                        // Before the player forgets what it plays.
                        if let Some(link) = crate::remote::Link::current() {
                            link.farewell().await;
                        }
                        player.shutdown().await;
                        window.close();
                    }
                ));
                return glib::Propagation::Stop;
            }
            self.parent_close_request()
        }
    }

    impl ApplicationWindowImpl for PlexWindow {}
    impl AdwApplicationWindowImpl for PlexWindow {}
}

glib::wrapper! {
    pub struct PlexWindow(ObjectSubclass<imp::PlexWindow>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl PlexWindow {
    /// Has the server list the episodes of a podcast with the newest or
    /// the oldest first, and shows them so where its page is open.
    fn set_podcast_order(&self, key: ItemId, newest_first: bool) {
        let Some(server) = views::ister::server() else {
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                let done =
                    runtime::run(async move { server.set_podcast_order(key, newest_first).await })
                        .await;
                match done {
                    Ok(()) => {
                        for shown in window.all_pages() {
                            if let navigation::PageView::Album(view) = &shown.view {
                                if view.rating_key() == Some(key) {
                                    view.show(key);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        crate::notify::failure(&crate::messages::could_not_order(), &err)
                    }
                }
            }
        ));
    }

    pub fn new(application: &Application, options: &LaunchOptions) -> Self {
        let window: Self = glib::Object::builder()
            .property("application", application)
            .build();
        window.apply_launch_options(options);
        window
    }

    /// Merges options from a (possibly second) command-line invocation.
    pub fn apply_launch_options(&self, options: &LaunchOptions) {
        let mut current = self.imp().launch_options.borrow_mut();
        if options.show_id.is_some() {
            current.show_id.clone_from(&options.show_id);
        }
        if options.search.is_some() {
            current.search.clone_from(&options.search);
        }
        if options.video_output_driver.is_some() {
            current
                .video_output_driver
                .clone_from(&options.video_output_driver);
        }
        if options.deinterlace.is_some() {
            current.deinterlace.clone_from(&options.deinterlace);
        }
        if let (Some(mode), Some(player)) = (&options.deinterlace, self.imp().player.get()) {
            player.set_deinterlace(mode);
        }
        if options.video_output_driver.is_some() {
            // Video is drawn inside the window through libmpv's render API,
            // so there is no output driver to choose any more.
            eprintln!("--video-output-driver is ignored: Girens renders the video itself");
        }
        drop(current);
        // A running, connected instance opens the requested item right away.
        if self.imp().session.server().is_some() {
            self.open_requested_item();
        }
    }

    /// Opens the item given with `--show-id <server>;<rating key>`, as the
    /// search provider does for a search result, or the results for
    /// `--search <text>`.
    fn open_requested_item(&self) {
        let search = self.imp().launch_options.borrow_mut().search.take();
        if let Some(query) = search {
            self.search(&query);
        }
        let Some(request) = self.imp().launch_options.borrow_mut().show_id.take() else {
            return;
        };
        let (Some(key), Some(server)) = (
            request.get(1).map(|key| ItemId::new(key)),
            self.imp().session.server(),
        ) else {
            return;
        };
        // The item may be on another server than the one in use.
        let machine = request.first().filter(|machine| !machine.is_empty());
        if let Some(machine) = machine.filter(|machine| *machine != server.machine_identifier()) {
            let resource = self
                .imp()
                .servers
                .borrow()
                .iter()
                .find(|resource| resource.client_identifier == *machine)
                .cloned();
            if self.imp().session.account().is_some() && self.imp().servers.borrow().is_empty() {
                // plex.tv has not listed the servers yet; ask again then.
                self.imp().launch_options.borrow_mut().show_id = Some(request);
                return;
            }
            let Some(resource) = resource else {
                crate::notify::message(&gettext("This item is on a server that is not in use"));
                return;
            };
            self.imp().launch_options.borrow_mut().show_id = Some(request);
            glib::spawn_future_local(glib::clone!(
                #[weak(rename_to = window)]
                self,
                async move { window.use_server(&resource).await }
            ));
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                use girens_model::model::ItemKind;
                let action = match runtime::run(async move { server.item(key).await }).await {
                    Ok(item) => match item.kind {
                        ItemKind::Artist => "show-artist-by-id",
                        ItemKind::Album => "show-album-by-id",
                        ItemKind::Show => "show-show-by-id",
                        _ => return,
                    },
                    Err(err) => {
                        crate::notify::failure(&crate::messages::open_item(), &err);
                        return;
                    }
                };
                ActionGroupExt::activate_action(&window, action, Some(&key.as_str().to_variant()));
            }
        ));
    }

    fn load_css(&self) {
        let provider = gtk::CssProvider::new();
        provider.load_from_resource(&format!("{}/plex.css", config::RESOURCE_PREFIX));
        // The icons the app brings itself.
        gtk::IconTheme::for_display(&gdk::Display::default().expect("a display is required"))
            .add_resource_path(&format!("{}/icons", config::RESOURCE_PREFIX));
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("a display is required"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    fn restore_size(&self) {
        let settings = &self.imp().settings;
        self.set_default_size(
            settings.int("window-size-width"),
            settings.int("window-size-height"),
        );
        if settings.boolean("window-maximized") {
            self.maximize();
        }
    }

    fn save_size(&self) {
        let settings = &self.imp().settings;
        // Fullscreen is for a video, not how the window is to come back.
        if !self.is_fullscreen() {
            if let Err(err) = settings.set_boolean("window-maximized", self.is_maximized()) {
                log::warn!("Could not save window-maximized: {err}");
            }
        }
        // The size to return to from filling the screen is the one from
        // before.
        if self.is_fullscreen() || self.is_maximized() {
            return;
        }
        let (width, height) = self.default_size();
        for (key, value) in [("window-size-width", width), ("window-size-height", height)] {
            if let Err(err) = settings.set_int(key, value) {
                log::warn!("Could not save {key}: {err}");
            }
        }
    }

    fn setup_callbacks(&self) {
        let imp = self.imp();

        imp._login_view.connect_request(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |request| {
                glib::spawn_future_local(async move { window.login(request).await });
            }
        ));

        imp._login_view.connect_ister_address(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |address| {
                glib::spawn_future_local(async move {
                    let imp = window.imp();
                    let found = imp.session.find_ister(address.clone()).await;
                    // Unless the user typed on in the meantime.
                    if imp._login_view.ister_address() == address {
                        let found = found.as_deref().map_err(|_| ());
                        imp._login_view.set_ister_found(Some(found));
                    }
                });
            }
        ));
        imp._login_view.connect_jellyfin_address(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |address| {
                glib::spawn_future_local(async move {
                    let imp = window.imp();
                    let found = imp.session.find_jellyfin(address.clone()).await;
                    // Unless the user typed on in the meantime.
                    if imp._login_view.jellyfin_address() == address {
                        let found = found
                            .as_ref()
                            .map(|found| (found.name.as_str(), found.quick_connect))
                            .map_err(|_| ());
                        imp._login_view.set_jellyfin_found(Some(found));
                    }
                });
            }
        ));
        imp._login_view.connect_cancel(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                glib::spawn_future_local(async move { window.cancel_login().await });
            }
        ));
        // The one thing the loading page offers: signing in again where a
        // session ran out.
        imp._loading_view.connect_action(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                let server = window
                    .imp()
                    .session
                    .stored_account()
                    .and_then(|stored| stored.server);
                if let Some(server) = server {
                    let request = LoginRequest::Ister {
                        address: server.url,
                    };
                    glib::spawn_future_local(async move { window.login(request).await });
                }
            }
        ));
        // The sign-in that waits notices that its page was left.
        imp._loading_view.connect_cancel(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.show_login()
        ));
        imp._loading_view.connect_accounts(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.show_accounts()
        ));

        imp._loading_view.connect_logout(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                glib::spawn_future_local(async move { window.logout().await });
            }
        ));

        imp._sidebar_box.connect_destination(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |destination| {
                // In a narrow window the sidebar lies over the page.
                let split_view = &window.imp()._split_view;
                if split_view.is_collapsed() {
                    split_view.set_show_sidebar(false);
                }
                window.open_root(destination.into());
            }
        ));
        // The sidebar gets out of the way when the window becomes too narrow
        // to show it next to the page, and returns when there is room again.
        imp._split_view.connect_collapsed_notify(|split_view| {
            split_view.set_show_sidebar(!split_view.is_collapsed());
        });

        imp._sidebar_box.connect_server_selected(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |index| {
                let resource = window.imp().servers.borrow().get(index as usize).cloned();
                let Some(resource) = resource else { return };
                let current = window.imp().session.server();
                if current.is_some_and(|s| s.machine_identifier() == resource.client_identifier) {
                    return;
                }
                glib::spawn_future_local(async move { window.use_server(&resource).await });
            }
        ));

        imp._profile_button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.show_accounts()
        ));

        imp._sleep_button.connect_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                window.imp()._menu_popover.popdown();
                views::sleep::present(&window);
            }
        ));
        // The menu tells how the timer stands when it is opened.
        imp._menu_popover.connect_show(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.imp()._sleep_button.set_subtitle(&views::sleep::summary())
        ));
        imp._preferences_button.connect_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                window.imp()._menu_popover.popdown();
                views::preferences::present(&window);
            }
        ));
        imp._offline_banner.connect_button_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                glib::spawn_future_local(async move { window.reconnect_now().await });
            }
        ));
        imp._about_button.connect_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                window.imp()._menu_popover.popdown();
                window.show_about();
            }
        ));
        imp._shortcuts_button.connect_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                window.imp()._menu_popover.popdown();
                window.show_shortcuts();
            }
        ));

        // Offline sync: the button opens the list, the menu next to it shows
        // running downloads and appears with the first one.
        imp._download_button.set_visible(false);
        imp._download_button
            .set_popover(Some(&DownloadMenu::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.imp()._download_button.set_visible(true)
            ))));
        imp._sync_button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                if Sync::current().is_busy() {
                    Sync::current().cancel();
                    return;
                }
                window
                    .imp()
                    .sync_dialog
                    .get_or_init(SyncDialog::new)
                    .present(Some(&window));
            }
        ));
        // How many downloads the run that is going on finished.
        let fetched = std::rc::Rc::new(Cell::new(0u32));
        Sync::current().connect(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |event| {
                match event {
                    // Something was watched or played that another copy follows.
                    sync::Event::Wanted => Sync::current().run(),
                    sync::Event::Busy(true) => fetched.set(0),
                    sync::Event::Downloading(_, false) => fetched.set(fetched.get() + 1),
                    // Someone who went on with something else is told.
                    sync::Event::Busy(false) if fetched.get() > 0 && !window.is_active() => {
                        let notification = gio::Notification::new(&crate::messages::downloads_finished());
                        notification.set_body(Some(&crate::messages::downloaded_now(fetched.get())));
                        if let Some(app) = window.application() {
                            app.send_notification(Some("downloads"), &notification);
                        }
                    }
                    _ => {}
                }
                if let sync::Event::Busy(busy) = event {
                    let imp = window.imp();
                    // While a sync runs the button stops it.
                    imp._sync_image.set_icon_name(Some(if *busy {
                        "process-stop-symbolic"
                    } else {
                        "folder-download-symbolic"
                    }));
                    let tooltip = if *busy {
                        gettext("Stop")
                    } else {
                        gettext("Sync")
                    };
                    imp._sync_button.set_tooltip_text(Some(&tooltip));
                }
            }
        ));
    }

    /// `add-server <url> <token>`, `switch <n>` or `sign-out <n>`, where `n`
    /// counts the accounts as the dialog lists them.
    #[cfg(debug_assertions)]
    pub fn debug_account(&self, step: &str) {
        let mut words = step.split_whitespace().map(str::to_owned);
        let (action, first, second) = (words.next(), words.next(), words.next());
        let nth = |index: &Option<String>| {
            let accounts = self.imp().session.accounts();
            accounts
                .get(index.as_ref()?.parse::<usize>().ok()?)
                .map(|account| account.id.clone())
        };
        let window = self.clone();
        match (action.as_deref(), nth(&first)) {
            (Some("add-server"), _) => {
                let (Some(url), Some(token)) = (first, second) else {
                    return;
                };
                glib::spawn_future_local(async move {
                    window.login(LoginRequest::Server { url, token }).await;
                });
            }
            (Some("add-plex"), _) => {
                glib::spawn_future_local(async move {
                    window.login(LoginRequest::Browser).await;
                });
            }
            (Some("add-ister"), _) => {
                let Some(address) = first else {
                    return;
                };
                glib::spawn_future_local(async move {
                    window.login(LoginRequest::Ister { address }).await;
                });
            }
            // `add-jellyfin <address> <name>:<password>`, or without the
            // last for a sign-in with a code.
            (Some("add-jellyfin"), _) => {
                let Some(address) = first else {
                    return;
                };
                let request = match second.as_deref().and_then(|pair| pair.split_once(':')) {
                    Some((name, password)) => LoginRequest::Jellyfin {
                        address,
                        name: name.to_owned(),
                        password: password.to_owned(),
                    },
                    None => LoginRequest::JellyfinCode { address },
                };
                glib::spawn_future_local(async move {
                    window.login(request).await;
                });
            }
            (Some("switch"), Some(id)) => {
                glib::spawn_future_local(async move { window.switch_account(&id).await });
            }
            (Some("sign-out"), Some(id)) => {
                glib::spawn_future_local(async move { window.sign_out(&id).await });
            }
            _ => eprintln!("GIRENS_DEBUG_ACCOUNT: cannot do {step:?}"),
        }
    }

    #[cfg(debug_assertions)]
    pub fn debug_waiting(&self, button: &str) {
        let imp = self.imp();
        imp._loading_view.debug_press(button);
        let page = if imp.frame_stack.visible_child()
            == Some(imp._login_view.get().upcast::<gtk::Widget>())
        {
            "the sign-in page"
        } else {
            "another page"
        };
        eprintln!(
            "waiting: pressed {button}, now on {page}, in use: {:?}, clipboard: {:?}",
            imp.session.stored_account().map(|stored| stored.kind),
            self.clipboard().content().is_some()
        );
    }

    #[cfg(debug_assertions)]
    pub fn debug_player(&self, command: &str) {
        let Some(player) = self.imp().player.get() else {
            return;
        };
        let mut words = command.split_whitespace();
        let (command, argument) = (words.next(), words.next().and_then(|word| word.parse::<u64>().ok()));
        match (command, argument) {
            (Some("skip"), _) => player.skip_segment(),
            (Some("next"), _) => player.next(),
            (Some("stop"), _) => player.stop(),
            (Some("pause"), _) => player.pause(),
            (Some("mute"), _) => player.set_muted(!player.is_muted()),
            // In percent: `speed 150`.
            (Some("speed"), Some(percent)) => player.set_speed(percent as f64 / 100.0),
            (Some("resume"), _) => player.start_current(StartMode::Resume),
            (Some("queue"), _) => eprintln!(
                "queue: {:?}",
                player
                    .queue_items()
                    .iter()
                    .map(|item| item.title.as_str())
                    .collect::<Vec<_>>()
            ),
            (Some("previous"), _) => player.previous(),
            (Some("remove"), Some(index)) => player.remove_queued(index as usize),
            // What `remove` took out goes back where it was.
            (Some("restore"), _) => player.restore_queued(),
            // `tolast <n>`: the n-th of the queue goes to its end.
            (Some("tolast"), Some(index)) => {
                let last = player.queue_items().len().saturating_sub(1);
                player.move_queued(index as usize, last);
            }
            // `queuelist`, `queuelist 3`: the queue opened, its third row making room.
            (Some("queuelist"), room) => {
                crate::views::debug_queue(room.map(|room| room as usize))
            }
            (Some("fullscreen"), _) => self.imp()._player_view.debug_fullscreen(),
            (Some("controls"), _) => self.imp()._player_view.debug_controls(),
            (Some("sheet"), _) => self.imp()._sheet.set_open(true),
            (Some("paused"), _) => eprintln!("paused: {}", player.is_paused()),
            (Some("seek"), Some(seconds)) => player.seek_to(seconds * 1000),
            (Some("subtitle"), Some(nth)) => {
                let stream = player.loaded_item().and_then(|item| {
                    item.streams(girens_model::model::StreamKind::Subtitle)
                        .nth(nth as usize)
                        .map(|stream| stream.id)
                });
                player.set_subtitle_stream(stream);
            }
            (Some("version"), Some(nth)) => {
                let media = player
                    .loaded_item()
                    .and_then(|item| item.media.get(nth as usize).map(|media| media.id));
                if let Some(media) = media {
                    player.set_version(media);
                }
            }
            (Some("position"), _) => eprintln!(
                "player: {} ms into {:?}",
                player.position(),
                player
                    .loaded_item()
                    .map(|item| format!("{} ({})", item.title, item.rating_key))
            ),
            // The file that plays, and the sound and the subtitles chosen in it.
            (Some("streams"), _) => {
                use girens_model::model::StreamKind;
                let item = player.loaded_item();
                let chosen = |kind| {
                    item.as_ref()
                        .and_then(|item| item.media.first())
                        .into_iter()
                        .flat_map(|file| file.parts.iter())
                        .flat_map(|part| part.streams.iter())
                        .find(|stream| stream.kind() == kind && stream.selected)
                        .map(crate::player::stream_title)
                };
                eprintln!(
                    "player: file {:?}, sound {:?}, subtitles {:?}",
                    item.as_ref()
                        .and_then(|item| item.media.first())
                        .map(crate::player::file_title),
                    chosen(StreamKind::Audio),
                    chosen(StreamKind::Subtitle),
                );
            }
            _ => eprintln!("GIRENS_DEBUG_PLAYER: cannot do {command:?}"),
        }
    }

    #[cfg(debug_assertions)]
    pub fn debug_open(&self, dialog: &str) {
        match dialog {
            "preferences" => views::preferences::present(self),
            "sleep" => views::sleep::present(self),
            "playback" | "devices" | "sharing" | "languages" | "account" | "server" | "diagnostics" => views::preferences::present_page(self, Some(dialog)),
            page if page.starts_with("diagnose ") => {
                views::diagnostics::debug_present(self, page.trim_start_matches("diagnose "))
            }
            "shortcuts" => self.show_shortcuts(),
            "about" => self.show_about(),
            "accounts" => self.show_accounts(),
            "login" => {
                self.show_login();
                let address = std::env::var("GIRENS_DEBUG_LOGIN_ADDRESS")
                    .unwrap_or_else(|_| "media.example.org".into());
                self.imp()._login_view.offer_ister(&address);
            }
            "pin" | "wrong-pin" => {
                let (window, wrong) = (self.clone(), dialog == "wrong-pin");
                glib::spawn_future_local(async move {
                    let profile = crate::store::Profile {
                        title: "Kids".into(),
                        protected: true,
                        ..Default::default()
                    };
                    window.ask_pin(&profile, wrong).await;
                });
            }
            "sync" => self
                .imp()
                .sync_dialog
                .get_or_init(SyncDialog::new)
                .present(Some(self)),
            _ => {}
        }
    }

    fn show_about(&self) {
        let dialog = adw::AboutDialog::builder()
            .application_name("Girens")
            .application_icon(config::APP_ID)
            .version(config::VERSION)
            .developer_name("Gerben Droogers")
            .developers(["Gerben Droogers"])
            .artists(["Tobias Bernard"])
            .copyright("© 2018-2026 Gerben Droogers.")
            // The same words as in the launcher, and so in the same
            // translation.
            .comments(gettext(
                "Play the movies, shows and music of your Plex, Ister or Jellyfin server",
            ))
            .website("https://github.com/ister-app/girens")
            .license_type(gtk::License::Gpl30)
            // Translators put their names here.
            .translator_credits(gettext("translator-credits"))
            .build();
        dialog.add_link(
            &gettext("Help with translating"),
            "https://hosted.weblate.org/projects/girens/girens/",
        );
        dialog.present(Some(self));
    }

    fn show_shortcuts(&self) {
        let builder =
            gtk::Builder::from_resource(&format!("{}/shortcuts.ui", config::RESOURCE_PREFIX));
        let Some(shortcuts) = builder.object::<adw::Dialog>("shortcuts") else {
            log::warn!("The shortcuts dialog is missing from the resources");
            return;
        };
        shortcuts.present(Some(self));
    }

    // Views of the outer stack

    fn show_loading(&self, text: &str) {
        let imp = self.imp();
        imp._loading_view.set_text(text);
        imp._loading_view.set_waiting(None);
        imp._loading_view.set_action(None);
        imp._loading_view
            .set_accounts_visible(imp.session.accounts().len() > 1);
        imp.frame_stack.set_visible_child(&*imp._loading_view);
    }

    /// Shows that Girens waits for the user to sign in at `url` in the
    /// browser, with a way to get to that page again and to give up. With
    /// a `code`, that can be typed at plex.tv/link on another device
    /// instead.
    fn show_waiting_for_browser(&self, url: &str, code: Option<&str>) {
        self.show_loading(&gettext("Waiting for you to sign in in the browser…"));
        let view = &self.imp()._loading_view;
        view.set_waiting(Some(url));
        view.set_link_code(code.map(|code| ("plex.tv/link", code)));
        // Who is signed in already is not what this is about.
        view.set_accounts_visible(false);
    }

    fn show_login(&self) {
        let imp = self.imp();
        imp._login_view.set_busy(false);
        imp._login_view
            .set_cancellable(imp.session.account_id().is_some());
        imp.frame_stack.set_visible_child(&*imp._login_view);
        #[cfg(debug_assertions)]
        crate::debug::account_step(self);
    }

    fn show_main(&self) {
        let imp = self.imp();
        imp.frame_stack.set_visible_child(&*imp._sheet);
    }

    // Actions

    /// The `win.*` actions used by cover tiles, rows and menus. All take the
    /// id of an item as a string.
    fn setup_actions(&self) {
        let add = |name: &str, handler: fn(&Self, ItemId)| {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, parameter| {
                    if let Some(key) = parameter.and_then(|value| value.str()) {
                        handler(&window, ItemId::new(key));
                    }
                }
            ));
            self.add_action(&action);
        };

        add("show-show-by-id", |window, key| {
            window.open(Location::Show(key))
        });
        add("show-artist-by-id", |window, key| {
            window.open(Location::Artist(key))
        });
        add("show-album-by-id", |window, key| {
            window.open(Location::Album(key))
        });
        add("show-photo-album-by-id", |window, key| {
            window.open(Location::PhotoAlbum(key))
        });
        add("show-photo-by-id", |window, key| {
            window.open(Location::Photo(key))
        });
        // The library with this key, as the sidebar leads to it.
        add("show-section-by-id", |window, key| {
            if let Some(section) = window.imp()._sidebar_box.section(key) {
                window.open_root(Location::Section(section));
            }
        });
        // The heading of the playlists on the start page; its target is not used.
        add("show-playlists", |window, _| {
            window.open_root(Location::Playlists)
        });
        add("show-playlist-by-id", |window, key| {
            window.open(Location::Playlist(key))
        });
        add("mark-as-played-by-id", |window, key| {
            window.set_watched(key, true)
        });
        add("mark-as-unplayed-by-id", |window, key| {
            window.set_watched(key, false)
        });

        add("fetch-pending-by-id", |window, key| {
            let Some(server) = Session::current().server() else {
                return;
            };
            glib::spawn_future_local(glib::clone!(
                #[weak]
                window,
                async move {
                    match runtime::run(async move { server.fetch_pending(key).await }).await {
                        Ok(()) => crate::notify::message(&crate::messages::server_fetches()),
                        Err(err) => {
                            crate::notify::failure(&crate::messages::could_not_fetch(), &err);
                            return;
                        }
                    }
                    // The lists it is in tell so once the server has it,
                    // which takes a moment.
                    for wait in [6, 20] {
                        glib::timeout_future_seconds(wait).await;
                        for shown in window.all_pages() {
                            if let navigation::PageView::Album(view) = &shown.view {
                                let podcast = view
                                    .rating_key()
                                    .is_some_and(|key| key.as_str().starts_with("podcast-"));
                                if podcast {
                                    view.reload();
                                }
                            }
                        }
                    }
                }
            ));
        });
        add("queue-next-by-id", |window, key| {
            if let Some(player) = window.imp().player.get() {
                player.enqueue(key, true);
            }
        });
        add("queue-add-by-id", |window, key| {
            if let Some(player) = window.imp().player.get() {
                player.enqueue(key, false);
            }
        });
        add("add-to-playlist-by-id", |window, key| {
            views::playlist_dialog::present(window, key)
        });
        add("read-by-id", |window, key| window.open(Location::Read(key)));
        add("podcast-newest-first-by-id", |window, key| {
            window.set_podcast_order(key, true)
        });
        add("podcast-oldest-first-by-id", |window, key| {
            window.set_podcast_order(key, false)
        });
        add("filter-library-by-id", |window, key| {
            views::smart_playlist::present_filter(
                window,
                &window.imp()._sidebar_box.sections(),
                key,
            );
        });
        // The rules come as text, as a page is told what to show.
        for (name, save) in [("show-filtered", false), ("save-filtered", true)] {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, rules| {
                    let rules = rules
                        .and_then(|rules| rules.str())
                        .and_then(|rules| serde_json::from_str(rules).ok());
                    let Some(rules) = rules else {
                        return;
                    };
                    if save {
                        views::smart_playlist::present_saving(
                            &window,
                            &window.imp()._sidebar_box.sections(),
                            rules,
                        );
                    } else {
                        window.open(Location::Filtered(Box::new(rules)));
                    }
                }
            ));
            self.add_action(&action);
        }
        add("playlist-changed-by-id", |window, key| {
            for shown in window.all_pages() {
                if let navigation::PageView::Album(view) = &shown.view {
                    if view.rating_key() == Some(key) {
                        view.show_playlist(key);
                    }
                }
            }
        });
        add("new-view-by-id", |window, key| {
            let sections = window.imp()._sidebar_box.sections();
            if let Some(section) = sections.iter().find(|section| section.key == key) {
                views::smart_playlist::present_view(window, &sections, views::saved_views::new_of(section));
            }
        });
        // A view comes as its id and its name, as a page is told what to
        // show. One that was kept is shown anew instead of what was there.
        for (name, kept) in [("show-view", false), ("view-kept", true)] {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, told| {
                    let told: Option<(String, String)> = told
                        .and_then(|told| told.str())
                        .and_then(|told| serde_json::from_str(told).ok());
                    let Some((id, name)) = told else {
                        return;
                    };
                    let on_it = matches!(
                        window.visible().map(|shown| shown.location),
                        Some(Location::View(shown, _)) if shown == id
                    );
                    if kept && on_it {
                        window.go_back();
                    }
                    window.open(Location::View(id, name));
                }
            ));
            self.add_action(&action);
        }
        add("edit-dynamic-playlist-by-id", |window, key| {
            views::smart_playlist::present_existing(
                window,
                window.imp()._sidebar_box.sections(),
                key,
            );
        });
        add("unfollow-podcast-by-id", |window, key| {
            views::podcasts::ask_unfollow(window, key)
        });
        // The podcast is no more: its page goes, and the lists ask again.
        add("podcast-gone", |window, key| {
            let on_it = matches!(
                window.visible().map(|shown| shown.location),
                Some(Location::Album(shown) | Location::Artist(shown)) if shown == key
            );
            if on_it {
                window.go_back();
            }
            let _ = gtk::prelude::WidgetExt::activate_action(window, "win.library-changed", None);
        });
        add("history-by-id", |window, key| {
            views::ister::present_history(window, key)
        });
        add("artwork-by-id", |window, key| {
            views::ister::present_artwork(window, key)
        });
        add("fetch-details-by-id", |_, key| views::ister::fetch_details(key));
        add("diagnose-by-id", |window, key| {
            views::diagnostics::present_for_item(window, key)
        });
        // Something about the item changed: the pages that show it ask
        // what it is like now.
        add("refresh-item-by-id", |window, key| {
            let Some(server) = window.imp().session.server() else {
                return;
            };
            glib::spawn_future_local(glib::clone!(
                #[weak]
                window,
                async move {
                    if let Ok(item) = runtime::run(async move { server.item(key).await }).await {
                        window.item_changed(&item);
                    }
                }
            ));
        });
        add("play-on-by-id", |window, key| {
            views::remote::present_send_to(window, key)
        });

        add("sync-by-id", |window, key| window.sync_item(key));
        add("play-item", |window, key| {
            window.play(PlayTarget::Item(key), false, StartMode::Ask)
        });
        add("resume-item", |window, key| {
            window.play(PlayTarget::Item(key), false, StartMode::Resume)
        });
        add("play-item-from-beginning", |window, key| {
            window.play(PlayTarget::Item(key), false, StartMode::Beginning)
        });
        add("shuffle-by-id", |window, key| {
            window.play(PlayTarget::Item(key), true, StartMode::Ask)
        });

        // What the keyboard shortcuts and the menu reach.
        let plain = |name: &str, handler: fn(&Self)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| handler(&window)
            ));
            self.add_action(&action);
        };
        plain("search", |window| {
            let typed = window
                .imp()
                .search_entry
                .borrow()
                .as_ref()
                .map(|entry| entry.text().to_string())
                .unwrap_or_default();
            window.fill_search_places();
            window.open(Location::Search(typed));
        });
        plain("back", |window| window.go_back());
        plain("follow-podcast", views::podcasts::present_find);
        // A tile of the photos left word of what to open.
        plain("open-photos", |window| {
            if let Some(what) = views::photos::take_open() {
                window.open(Location::PhotoSet(Box::new(what)));
            }
        });
        // Asks the server again for what the pages show.
        plain("refresh", |window| {
            for shown in window.all_pages() {
                match &shown.view {
                    navigation::PageView::Grid(view) => view.reload(),
                    navigation::PageView::Home(view) => view.refresh(),
                    navigation::PageView::Show(view) => view.refresh(),
                    navigation::PageView::Downloads(view) => view.refresh(),
                    _ => {}
                }
            }
        });
        plain("go-home", |window| window.imp()._sidebar_box.select_home());
        plain("new-dynamic-playlist", |window| {
            views::smart_playlist::present(window, &window.imp()._sidebar_box.sections());
        });
        // The libraries by their place in the sidebar.
        let action = gio::SimpleAction::new("go-library", Some(glib::VariantTy::INT32));
        action.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, number| {
                if let Some(number) = number.and_then(|number| number.get::<i32>()) {
                    window.imp()._sidebar_box.select_library(number);
                }
            }
        ));
        self.add_action(&action);
        // Something was added to a library or taken from it: the pages
        // that list one ask again.
        plain("library-changed", |window| {
            for shown in window.all_pages() {
                match &shown.view {
                    navigation::PageView::Grid(view) => view.reload(),
                    navigation::PageView::Home(view) => view.refresh(),
                    _ => {}
                }
            }
        });
        // A playlist was renamed, deleted or changed: what lists them
        // shows it.
        plain("playlists-changed", |window| {
            for shown in window.all_pages() {
                match &shown.view {
                    navigation::PageView::Grid(view) if view.shows_playlists() => {
                        view.show_playlists()
                    }
                    navigation::PageView::Home(view) => view.refresh(),
                    _ => {}
                }
            }
        });
        plain("play-pause", |window| {
            if let Some(player) = window.imp().player.get() {
                player.play_pause();
            }
        });
        plain("preferences", views::preferences::present);
        plain("accounts", |window| window.show_accounts());
        plain("shortcuts", |window| window.show_shortcuts());
        plain("main-menu", |window| window.imp()._menu_button.popup());

        let action = gio::SimpleAction::new("show-series", Some(glib::VariantTy::STRING));
        action.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, parameter| {
                if let Some(id) = parameter.and_then(|value| value.get::<String>()) {
                    window.open(Location::Series(id));
                }
            }
        ));
        self.add_action(&action);

        // The id of an artist, which of the lists of tracks on the page
        // (`0` most played, `1` last played, `2` best rated, `3` newest)
        // and the id of the track in it to start at.
        let action = gio::SimpleAction::new("play-artist-list", glib::VariantTy::new("(sss)").ok());
        action.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, parameter| {
                let Some((artist, list, track)) = parameter.and_then(|value| value.get::<(String, String, String)>())
                else {
                    return;
                };
                let list = match list.as_str() {
                    "0" => girens_model::ArtistList::MostPlayed,
                    "1" => girens_model::ArtistList::RecentlyPlayed,
                    "2" => girens_model::ArtistList::HighestRated,
                    _ => girens_model::ArtistList::RecentlyAdded,
                };
                let target = PlayTarget::ArtistList {
                    artist: ItemId::new(&artist),
                    list,
                    track: ItemId::new(&track),
                };
                window.play(target, false, StartMode::Ask);
            }
        ));
        self.add_action(&action);

        // The ids of a playlist and of the item in it to start at.
        let action = gio::SimpleAction::new("play-playlist-item", glib::VariantTy::new("(ss)").ok());
        action.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, parameter| {
                let keys = parameter
                    .and_then(|value| value.get::<(String, String)>())
                    .map(|(playlist, item)| (ItemId::new(&playlist), ItemId::new(&item)));
                if let Some((playlist, item)) = keys {
                    let target = PlayTarget::PlaylistItem { playlist, item };
                    window.play(target, false, StartMode::Ask);
                }
            }
        ));
        self.add_action(&action);
    }

    /// Adds an item to the offline sync. A show first asks which episodes.
    fn sync_item(&self, rating_key: ItemId) {
        let Some(server) = self.imp().session.server() else {
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                match runtime::run(async move { server.item(rating_key).await }).await {
                    Ok(item) => {
                        use girens_model::model::ItemKind;
                        let episodes = matches!(item.kind, ItemKind::Show | ItemKind::Season);
                        let video = matches!(item.kind, ItemKind::Movie | ItemKind::Episode | ItemKind::Clip);
                        if episodes || video {
                            SyncSettings::new(rating_key, episodes).present(Some(&window));
                        } else {
                            Sync::current().add(SyncEntry {
                                rating_key,
                                converted: false,
                                only_unwatched: false,
                                max_items: None,
                                height: None,
                            });
                        }
                    }
                    Err(err) => crate::notify::failure(&crate::messages::load_item(), &err),
                }
            }
        ));
    }

    fn set_watched(&self, rating_key: ItemId, watched: bool) {
        let Some(server) = self.imp().session.server() else {
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                let result = runtime::run(async move {
                    if watched {
                        server.mark_watched(rating_key).await?;
                    } else {
                        server.mark_unwatched(rating_key).await?;
                    }
                    server.item(rating_key).await
                })
                .await;
                match result {
                    Ok(item) => window.item_changed(&item),
                    Err(err) => crate::notify::failure(&crate::messages::change_watched(), &err),
                }
            }
        ));
    }

    // Toasts, layout and shortcuts

    /// Puts the content of the window in a toast overlay for `report!`.
    fn setup_toasts(&self) {
        let overlay = adw::ToastOverlay::new();
        let content = self.content();
        self.set_content(gtk::Widget::NONE);
        overlay.set_child(content.as_ref());
        self.set_content(Some(&overlay));
        crate::notify::set_overlay(&overlay);

        // A failure may mean that the server is gone or the login expired.
        crate::notify::connect_failure(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                glib::spawn_future_local(async move { window.check_connection().await });
            }
        ));
    }

    /// Adapts the pages when the window gets narrower or wider.
    fn setup_layout(&self) {
        self.connect_default_width_notify(|window| {
            let imp = window.imp();
            if let Some(timeout) = imp.layout_timeout.take() {
                timeout.remove();
            }
            let timeout = glib::timeout_add_local_once(
                LAYOUT_DELAY,
                glib::clone!(
                    #[weak]
                    window,
                    move || {
                        window.imp().layout_timeout.take();
                        window.apply_width(window.default_width());
                    }
                ),
            );
            imp.layout_timeout.replace(Some(timeout));
        });
        self.apply_width(self.default_width());
    }

    /// Playback shortcuts work on every page, unless a text field or another
    /// widget uses the key.
    fn setup_shortcuts(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                let typing = gtk::prelude::RootExt::focus(&window)
                    .is_some_and(|widget| widget.is::<gtk::Text>());
                if typing {
                    return glib::Propagation::Proceed;
                }
                // While a photo is shown the arrows step through its album.
                if let Some(photo) = window.visible_photo() {
                    if photo.handle_key(key).is_stop() {
                        return glib::Propagation::Stop;
                    }
                }
                if window.imp()._player_view.handle_key(key, state).is_stop() {
                    return glib::Propagation::Stop;
                }
                // Typing anywhere starts a search.
                let plain = !state.intersects(
                    gdk::ModifierType::CONTROL_MASK
                        | gdk::ModifierType::ALT_MASK
                        | gdk::ModifierType::SUPER_MASK,
                );
                match key.to_unicode().filter(|letter| plain && letter.is_alphanumeric()) {
                    Some(letter) => {
                        window.open(Location::Search(letter.to_string()));
                        glib::Propagation::Stop
                    }
                    None => glib::Propagation::Proceed,
                }
            }
        ));
        self.add_controller(keys);
    }
}
