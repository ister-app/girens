//! Moving between pages. The pages lie on top of each other in a
//! navigation view, each with a header bar of its own; going back takes
//! the top one away and shows the one below as it was left.

use super::*;
use girens_model::model::LibrarySection;

/// A page of the main view and what it shows.
#[derive(Debug, Clone)]
pub enum Location {
    Home,
    Playlists,
    Downloads,
    Section(LibrarySection),
    Search(String),
    Show(ItemId),
    Artist(ItemId),
    Album(ItemId),
    Playlist(ItemId),
    /// What is in an album of photos.
    PhotoAlbum(ItemId),
    Photo(ItemId),
    /// What someone of a cast is in: what the server knows them by, and
    /// their name.
    Person(String, String),
    /// What in a library fits rules.
    Filtered(Box<girens_model::model::SmartPlaylist>),
    /// A view the user keeps on an Ister server, by its id and name.
    View(String, String),
    /// The series of a library of comics, by its id and name.
    Comics(String, String),
    /// A series of comics with its volumes.
    Series(String),
    /// The reader of a book or a comic.
    Read(ItemId),
    /// The photos of an Ister server.
    Photos,
    /// Some of those photos, or one of them.
    PhotoSet(Box<views::photos::Open>),
    Player,
}

impl Location {
    /// The sidebar row that leads here, for the pages that have one.
    fn destination(&self) -> Option<Destination> {
        Some(match self {
            Location::Home => Destination::Home,
            Location::Playlists => Destination::Playlists,
            Location::Downloads => Destination::Downloads,
            Location::Section(section) => Destination::Section(section.clone()),
            Location::Comics(id, title) => Destination::Comics(id.clone(), title.clone()),
            Location::Photos => Destination::Photos,
            Location::Player => Destination::Player,
            _ => return None,
        })
    }

    /// Whether this is the same page of the sidebar as `other`.
    fn same_root(&self, other: &Location) -> bool {
        match (self, other) {
            (Location::Home, Location::Home)
            | (Location::Playlists, Location::Playlists)
            | (Location::Photos, Location::Photos)
            | (Location::Downloads, Location::Downloads) => true,
            (Location::Section(one), Location::Section(other)) => one.uuid == other.uuid,
            (Location::Comics(one, _), Location::Comics(other, _)) => one == other,
            _ => false,
        }
    }
}

impl From<Destination> for Location {
    fn from(destination: Destination) -> Self {
        match destination {
            Destination::Home => Location::Home,
            Destination::Playlists => Location::Playlists,
            Destination::Downloads => Location::Downloads,
            Destination::Section(section) => Location::Section(section),
            Destination::Comics(id, title) => Location::Comics(id, title),
            Destination::Photos => Location::Photos,
            Destination::Player => Location::Player,
        }
    }
}

/// What a page shows, to tell it when something changed.
#[derive(Clone)]
pub enum PageView {
    Home(views::DiscoverView),
    /// A library, the playlists or an album of photos.
    Grid(views::SectionView),
    Search(views::SearchView),
    Show(views::ShowView),
    Album(views::AlbumView),
    Downloads(views::DownloadsView),
    Photo(views::PhotoView),
    /// Tiles and no more, as on the page of a person.
    Tiles(views::List),
    /// A page that looks after itself.
    Plain,
    Player,
}

impl PageView {
    /// Shows the new state of an item, e.g. after it was marked as played.
    fn update_item(&self, item: &girens_model::model::Item) {
        use girens_model::model::ItemKind;
        match self {
            // Their episodes changed too; those rows are loaded again.
            PageView::Home(view) if matches!(item.kind, ItemKind::Show | ItemKind::Season) => {
                view.refresh()
            }
            PageView::Home(view) => view.update_item(item),
            PageView::Grid(view) => view.update_item(item),
            PageView::Search(view) => view.update_item(item),
            PageView::Album(view) => view.update_item(item),
            PageView::Show(view) => view.refresh(),
            PageView::Tiles(view) => view.update_item(item),
            PageView::Downloads(_) | PageView::Photo(_) | PageView::Plain | PageView::Player => {}
        }
    }

    /// `width` gives the width of a tile for the margin a page has.
    fn set_cover_width(&self, width: &dyn Fn(i32) -> i32) {
        match self {
            PageView::Home(view) => view.set_cover_width(width(20)),
            PageView::Grid(view) => view.set_cover_width(width(30)),
            PageView::Search(view) => view.set_cover_width(width(30)),
            PageView::Downloads(view) => view.set_cover_width(width(30)),
            PageView::Tiles(view) => view.set_cover_width(width(30)),
            _ => {}
        }
    }
}

/// A page that was made, with where it leads and what it shows.
#[derive(Clone)]
pub struct Shown {
    pub page: adw::NavigationPage,
    pub location: Location,
    pub view: PageView,
}

/// The server in use.
fn imp_server(window: &PlexWindow) -> Option<crate::backend::Server> {
    window.imp().session.server()
}

impl PlexWindow {
    pub(super) fn setup_navigation(&self) {
        let imp = self.imp();
        imp._nav.connect_popped(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, page| {
                window.imp().pages.borrow_mut().retain(|shown| shown.page != *page);
            }
        ));
        imp._nav.connect_visible_page_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.page_shown()
        ));

        // The "back" button of a mouse.
        let back_click = gtk::GestureClick::builder().button(8).build();
        back_click.connect_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _, _, _| window.go_back()
        ));
        self.add_controller(back_click);
    }

    /// The page on screen, when it is one of these.
    pub(super) fn visible(&self) -> Option<Shown> {
        let page = self.imp()._nav.visible_page()?;
        let pages = self.imp().pages.borrow();
        pages.iter().find(|shown| shown.page == page).cloned()
    }

    /// What the page in view shows, under its header bar.
    pub fn page_content(&self) -> Option<gtk::Widget> {
        let page = self.imp()._nav.visible_page()?;
        page.child().and_downcast::<adw::ToolbarView>()?.content()
    }

    /// The page in view with its header bar.
    pub fn page_root(&self) -> Option<gtk::Widget> {
        self.imp()._nav.visible_page()?.child()
    }

    /// Every page there is: the ones on top of each other now and the
    /// ones of the sidebar that were opened before.
    pub(super) fn all_pages(&self) -> Vec<Shown> {
        let imp = self.imp();
        let mut all: Vec<Shown> = imp.pages.borrow().clone();
        for shown in imp.roots.borrow().iter().chain(imp.search_page.borrow().iter()) {
            if !all.iter().any(|known| known.page == shown.page) {
                all.push(shown.clone());
            }
        }
        all
    }

    /// Follows the page on screen in the sidebar.
    fn page_shown(&self) {
        let imp = self.imp();
        let Some(shown) = self.visible() else {
            return;
        };
        imp._sidebar_box.show_selected(shown.location.destination().as_ref());
        // A video that waits to be started is only in the sidebar while its
        // page is open: it does not play, so there is nothing to return to
        // but by going back.
        if imp.resume_pending.get() {
            imp._sidebar_box
                .set_player_visible(matches!(shown.location, Location::Player));
        }
    }

    /// Shows the results of a search for `query`.
    pub fn search(&self, query: &str) {
        self.open(Location::Search(query.to_owned()));
    }

    /// The width of a tile in a page with this much room around its tiles:
    /// at least two next to each other, also in a narrow window.
    pub(super) fn cover_width(&self, margin: i32) -> i32 {
        (self.default_width() / 2 - margin).min(views::COVER_WIDTH)
    }

    /// Goes to a page chosen in the sidebar: nothing lies under it. A page
    /// that was open before comes back as it was.
    pub(super) fn open_root(&self, location: Location) {
        let imp = self.imp();
        if matches!(location, Location::Player) {
            let shown = self.player_page();
            imp._nav.replace(std::slice::from_ref(&shown.page));
            imp.pages.replace(vec![shown]);
            self.page_shown();
            return;
        }
        let known = imp
            .roots
            .borrow()
            .iter()
            .find(|shown| shown.location.same_root(&location))
            .cloned();
        let shown = match known {
            Some(shown) => {
                match &shown.view {
                    PageView::Home(view) => view.refresh(),
                    PageView::Downloads(view) => view.refresh(),
                    _ => {}
                }
                shown
            }
            None => {
                let shown = self.build(&location);
                imp.roots.borrow_mut().push(shown.clone());
                shown
            }
        };
        imp._nav.replace(std::slice::from_ref(&shown.page));
        imp.pages.replace(vec![shown]);
        self.page_shown();
    }

    /// Goes to a page, on top of the one the user is on.
    pub(super) fn open(&self, location: Location) {
        let imp = self.imp();
        let shown = match &location {
            Location::Search(query) => {
                let shown = self.search_page();
                if let Some(entry) = imp.search_entry.borrow().as_ref() {
                    if entry.text() != *query {
                        entry.set_text(query);
                        entry.set_position(-1);
                    }
                }
                shown
            }
            Location::Player => self.player_page(),
            _ => self.build(&location),
        };
        let stacked = imp.pages.borrow().iter().any(|known| known.page == shown.page);
        if stacked {
            // The search and the player are there once: back to where they lie.
            imp._nav.pop_to_page(&shown.page);
        } else {
            imp.pages.borrow_mut().push(shown.clone());
            imp._nav.push(&shown.page);
        }
        if matches!(location, Location::Search(_)) {
            if let Some(entry) = imp.search_entry.borrow().as_ref() {
                entry.grab_focus();
                entry.set_position(-1);
            }
        }
    }

    /// Returns to the page before the current one.
    pub(super) fn go_back(&self) {
        self.imp()._nav.pop();
    }

    /// Leaves the player page when playback ended.
    pub(super) fn leave_player(&self) {
        let imp = self.imp();
        let on_player = matches!(
            self.visible().map(|shown| shown.location),
            Some(Location::Player)
        );
        if !on_player {
            return;
        }
        if imp.pages.borrow().len() > 1 {
            self.go_back();
        } else {
            self.open_root(Location::Home);
        }
    }

    /// Forgets every page, as when another server or user takes over.
    pub(super) fn forget_pages(&self) {
        let imp = self.imp();
        imp._nav.replace(&[]);
        imp.pages.borrow_mut().clear();
        imp.roots.borrow_mut().clear();
        imp.search_page.replace(None);
        imp.search_entry.replace(None);
    }

    /// A page around `child` with a header bar that names it. `title` is
    /// a fixed name, or the label that gets the title of the item the page
    /// shows once that is loaded. `tools` go at the end of the header bar.
    fn wrap(
        &self,
        child: &impl IsA<gtk::Widget>,
        title: Result<String, gtk::Label>,
        tools: Vec<gtk::Widget>,
        search: bool,
    ) -> (adw::NavigationPage, adw::ToolbarView, adw::HeaderBar) {
        let split_view = self.imp()._split_view.get();
        let header = adw::HeaderBar::new();
        // In a narrow window the sidebar lies over the page, on request.
        let sidebar = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(gettext("Toggle Sidebar"))
            .build();
        split_view
            .bind_property("collapsed", &sidebar, "visible")
            .sync_create()
            .build();
        split_view
            .bind_property("show-sidebar", &sidebar, "active")
            .bidirectional()
            .sync_create()
            .build();
        header.pack_start(&sidebar);
        if search {
            // Next to the sidebar it is in that one's header bar.
            let button = gtk::Button::builder()
                .icon_name("edit-find-symbolic")
                .tooltip_text(gettext("Search"))
                .action_name("win.search")
                .build();
            split_view
                .bind_property("collapsed", &button, "visible")
                .sync_create()
                .build();
            header.pack_end(&button);
        }
        for tool in tools {
            header.pack_end(&tool);
        }
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(child));
        let page = adw::NavigationPage::new(&toolbar, "Girens");
        match title {
            Ok(text) => page.set_title(&text),
            Err(label) => {
                // An empty title is not allowed, and the item is not there yet.
                label
                    .bind_property("label", &page, "title")
                    .transform_to(|_, text: String| {
                        Some(if text.is_empty() { "Girens".to_owned() } else { text })
                    })
                    .sync_create()
                    .build();
            }
        }
        (page, toolbar, header)
    }

    /// Lets the views of `stack` be chosen in the header bar of a page,
    /// and in a bar at its bottom when the window is narrow. The header
    /// then names the page, if `named`.
    fn switch_views(
        &self,
        stack: &adw::ViewStack,
        toolbar: &adw::ToolbarView,
        header: &adw::HeaderBar,
        named: bool,
    ) {
        let switcher = adw::ViewSwitcher::builder()
            .stack(stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        let bar = adw::ViewSwitcherBar::builder().stack(stack).build();
        toolbar.add_bottom_bar(&bar);
        let split_view = self.imp()._split_view.get();
        split_view
            .bind_property("collapsed", &bar, "reveal")
            .sync_create()
            .build();
        let title = glib::clone!(
            #[weak]
            header,
            move |split_view: &adw::OverlaySplitView| {
                let wide = !split_view.is_collapsed();
                header.set_title_widget(wide.then_some(&switcher));
                header.set_show_title(wide || named);
            }
        );
        title(&split_view);
        split_view.connect_collapsed_notify(title);
    }

    /// Makes the page for `location`.
    fn build(&self, location: &Location) -> Shown {
        let (page, view) = match location {
            Location::Home => {
                let view = views::DiscoverView::default();
                view.set_cover_width(self.cover_width(20));
                view.refresh();
                let (page, ..) = self.wrap(&view, Ok(gettext("Home")), Vec::new(), true);
                (page, PageView::Home(view))
            }
            Location::Playlists => {
                let view = self.grid();
                view.show_playlists();
                // A server that keeps playlists made by rules gets a
                // button to make one.
                let mut tools = Vec::new();
                if views::smart_playlist::offered() {
                    let dynamic = gtk::Button::builder()
                        .icon_name("list-add-symbolic")
                        .tooltip_text(gettext("New Dynamic Playlist"))
                        .action_name("win.new-dynamic-playlist")
                        .build();
                    tools.push(dynamic.upcast());
                }
                let (page, ..) = self.wrap(&view, Ok(gettext("Playlists")), tools, true);
                (page, PageView::Grid(view))
            }
            Location::Downloads => {
                let view = views::DownloadsView::default();
                view.set_cover_width(self.cover_width(30));
                view.refresh();
                let clear = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(gettext("Remove All Downloads"))
                    .build();
                clear.connect_clicked(glib::clone!(
                    #[weak]
                    view,
                    move |_| view.ask_remove_all()
                ));
                let (page, ..) =
                    self.wrap(&view, Ok(gettext("Downloads")), vec![clear.upcast()], true);
                (page, PageView::Downloads(view))
            }
            Location::Section(section) => {
                let view = self.grid();
                view.connect_play(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    move |section, of, sort, shuffle| {
                        window.play(
                            PlayTarget::Section { section, of, sort },
                            shuffle,
                            StartMode::Ask,
                        )
                    }
                ));
                let mut tools = vec![view.take_controls()];
                // Podcasts of an Ister server are followed from here.
                if section.key.as_str().starts_with("podcast-") && views::ister::server().is_some()
                {
                    let follow = gtk::Button::builder()
                        .icon_name("list-add-symbolic")
                        .tooltip_text(gettext("Follow a Podcast"))
                        .action_name("win.follow-podcast")
                        .build();
                    tools.push(follow.upcast());
                }
                // What is in a library of an Ister server can be shown by
                // rules.
                if views::smart_playlist::offered()
                    && ["movie-", "show-", "artist-"]
                        .iter()
                        .any(|prefix| section.key.as_str().starts_with(prefix))
                {
                    let filter = gtk::Button::builder()
                        .icon_name("girens-filter-symbolic")
                        .tooltip_text(gettext("Filter"))
                        .action_name("win.filter-library-by-id")
                        .action_target(&section.key.as_str().to_variant())
                        .build();
                    tools.push(filter.upcast());
                }
                // And what fits rules can be kept as a view.
                if views::saved_views::offered(section) {
                    tools.push(views::saved_views::menu_button(section).upcast());
                }
                // What there is to discover in the library comes first, with
                // all of it next to that; a library that has nothing to
                // discover yet opens on all of it. One row of buttons above
                // both chooses between them and what to browse it by.
                let stack = adw::ViewStack::new();
                stack.set_vexpand(true);
                view.connect_view(glib::clone!(
                    #[weak]
                    stack,
                    move |discover| {
                        stack.set_visible_child_name(if discover { "discover" } else { "browse" })
                    }
                ));
                view.show_section(section);
                let discover = views::section_discover::page(
                    section,
                    self.cover_width(20),
                    glib::clone!(
                        #[weak]
                        view,
                        move || view.show_browse()
                    ),
                );
                stack.add_named(&discover, Some("discover"));
                stack.add_named(&view, Some("browse"));
                let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
                content.append(&view.take_kind_bar());
                content.append(&stack);
                let (page, ..) = self.wrap(&content, Err(view.title_label()), tools, true);
                (page, PageView::Grid(view))
            }
            // A grid like that of a library.
            Location::PhotoAlbum(key) => {
                let view = self.grid();
                view.show_folder(*key);
                let (page, ..) = self.wrap(&view, Err(view.title_label()), Vec::new(), true);
                (page, PageView::Grid(view))
            }
            Location::Show(key) => {
                let view = views::ShowView::default();
                view.set_narrow(self.default_width() < 820);
                view.show(*key);
                let (page, ..) = self.wrap(&view, Err(view.title_label()), Vec::new(), true);
                (page, PageView::Show(view))
            }
            Location::Artist(key) => {
                let view = views::ShowView::default();
                view.set_narrow(self.default_width() < 820);
                view.show(*key);
                let (page, ..) = self.wrap(&view, Err(view.title_label()), Vec::new(), true);
                (page, PageView::Show(view))
            }
            Location::Album(key) | Location::Playlist(key) => {
                let view = views::AlbumView::default();
                // The page of an album also shows a playlist.
                if matches!(location, Location::Playlist(_)) {
                    view.show_playlist(*key);
                } else {
                    view.show(*key);
                }
                let (page, ..) = self.wrap(&view, Err(view.title_label()), Vec::new(), true);
                (page, PageView::Album(view))
            }
            Location::Photo(key) => {
                let view = views::PhotoView::default();
                view.show(*key);
                let (page, ..) = self.wrap(&view, Ok(gettext("Photo")), Vec::new(), false);
                (page, PageView::Photo(view))
            }
            Location::Photos => {
                let (view, tools) = views::photos::overview();
                let (page, toolbar, header) =
                    self.wrap(&view, Ok(gettext("Photos")), tools, false);
                self.switch_views(&view, &toolbar, &header, true);
                (page, PageView::Plain)
            }
            Location::PhotoSet(what) => match what.as_ref() {
                views::photos::Open::Set {
                    title,
                    filter,
                    album,
                } => {
                    let (view, tools) = views::photos::set_page(filter, album.as_ref());
                    let (page, ..) = self.wrap(&view, Ok(title.clone()), tools, false);
                    (page, PageView::Plain)
                }
                views::photos::Open::One {
                    photos,
                    index,
                    context,
                } => {
                    let title = gtk::Label::new(None);
                    let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    let view = views::photos::viewer(
                        photos.clone(),
                        *index,
                        context.clone(),
                        &title,
                        &tools,
                    );
                    let (page, ..) = self.wrap(&view, Err(title), vec![tools.upcast()], false);
                    (page, PageView::Plain)
                }
            },
            Location::Comics(id, title) => {
                let view = views::reading::comics_page(id);
                let (page, ..) = self.wrap(&view, Ok(title.clone()), Vec::new(), true);
                (page, PageView::Plain)
            }
            Location::Series(id) => {
                let title = gtk::Label::new(None);
                let view = views::reading::series_page(id, &title);
                let (page, ..) = self.wrap(&view, Err(title), Vec::new(), true);
                (page, PageView::Plain)
            }
            Location::Read(book) => {
                let title = gtk::Label::new(None);
                let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let view = views::reading::reader_page(*book, &title, &tools);
                let (page, ..) = self.wrap(&view, Err(title), vec![tools.upcast()], false);
                (page, PageView::Plain)
            }
            Location::Person(id, name) => {
                let view = views::List::default();
                view.set_grid_mode();
                view.set_cover_width(self.cover_width(30));
                view.set_placeholders(12, views::Shape::Poster);
                if let Some(server) = imp_server(self) {
                    let id = id.clone();
                    glib::spawn_future_local(glib::clone!(
                        #[weak]
                        view,
                        async move {
                            match runtime::run(async move { server.person_credits(&id).await }).await {
                                Ok(items) => view.set_items(items),
                                Err(err) => {
                                    view.clear();
                                    crate::notify::failure(&crate::messages::load_item(), &err);
                                }
                            }
                        }
                    ));
                }
                let (page, ..) = self.wrap(&view, Ok(name.clone()), Vec::new(), true);
                (page, PageView::Tiles(view))
            }
            Location::View(id, name) => {
                let view = views::List::default();
                view.set_grid_mode();
                view.set_cover_width(self.cover_width(30));
                view.set_placeholders(12, views::Shape::Poster);
                let edit = gtk::Button::builder()
                    .icon_name("document-edit-symbolic")
                    .tooltip_text(gettext("Change the View"))
                    .sensitive(false)
                    .build();
                let delete = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(gettext("Delete the View"))
                    .build();
                if let Some(server) = views::ister::server() {
                    let (id, kept) = (id.clone(), std::rc::Rc::new(RefCell::new(None)));
                    edit.connect_clicked(glib::clone!(
                        #[weak(rename_to = window)]
                        self,
                        #[strong]
                        kept,
                        move |_| {
                            let known: Option<girens_ister::views::View> = kept.borrow().clone();
                            if let Some(known) = known {
                                views::smart_playlist::present_view(
                                    &window,
                                    &window.imp()._sidebar_box.sections(),
                                    known,
                                );
                            }
                        }
                    ));
                    glib::spawn_future_local(glib::clone!(
                        #[weak]
                        view,
                        #[weak]
                        edit,
                        async move {
                            let asked = runtime::run(async move {
                                let known = server.views(None).await?.into_iter().find(|view| view.id == id);
                                Ok::<_, girens_model::Error>((server.view_items(&id).await?, known))
                            });
                            match asked.await {
                                Ok((items, known)) => {
                                    if items.is_empty() {
                                        crate::notify::message(&crate::messages::nothing_fits());
                                    }
                                    view.set_stills(
                                        known.as_ref().is_some_and(|known| {
                                            known.holds == girens_model::model::ItemKind::Episode
                                        }),
                                    );
                                    view.set_items(items);
                                    edit.set_sensitive(known.as_ref().is_some_and(views::saved_views::changeable));
                                    kept.replace(known);
                                }
                                Err(err) => {
                                    view.clear();
                                    crate::notify::failure(&crate::messages::load_item(), &err);
                                }
                            }
                        }
                    ));
                }
                delete.connect_clicked(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    #[strong]
                    id,
                    #[strong]
                    name,
                    move |button| {
                        views::saved_views::ask_delete(
                            button,
                            id.clone(),
                            &name,
                            glib::clone!(
                                #[weak]
                                window,
                                move || window.go_back()
                            ),
                        )
                    }
                ));
                let (page, ..) = self.wrap(&view, Ok(name.clone()), vec![edit.upcast(), delete.upcast()], true);
                (page, PageView::Tiles(view))
            }
            Location::Filtered(rules) => {
                let view = views::List::default();
                view.set_grid_mode();
                view.set_cover_width(self.cover_width(30));
                view.set_placeholders(12, views::Shape::Poster);
                if let Some(server) = imp_server(self) {
                    let rules = (**rules).clone();
                    glib::spawn_future_local(glib::clone!(
                        #[weak]
                        view,
                        async move {
                            let found =
                                runtime::run(async move { server.filtered_items(&rules).await });
                            match found.await {
                                Ok(items) => {
                                    if items.is_empty() {
                                        crate::notify::message(&crate::messages::nothing_fits());
                                    }
                                    view.set_items(items)
                                }
                                Err(err) => {
                                    view.clear();
                                    crate::notify::failure(&crate::messages::load_item(), &err);
                                }
                            }
                        }
                    ));
                }
                // What was found can be kept as a playlist.
                let save = gtk::Button::builder()
                    .icon_name("list-add-symbolic")
                    .tooltip_text(gettext("Save as Dynamic Playlist"))
                    .action_name("win.save-filtered")
                    .build();
                if let Ok(text) = serde_json::to_string(&**rules) {
                    save.set_action_target_value(Some(&text.to_variant()));
                }
                let library = self
                    .imp()
                    ._sidebar_box
                    .sections()
                    .into_iter()
                    .find(|section| section.key == rules.section)
                    .map(|section| section.title)
                    .unwrap_or_default();
                let title = crate::messages::filtered(&library);
                let (page, ..) = self.wrap(&view, Ok(title), vec![save.upcast()], true);
                (page, PageView::Tiles(view))
            }
            Location::Search(_) => return self.search_page(),
            Location::Player => return self.player_page(),
        };
        Shown {
            page,
            location: location.clone(),
            view,
        }
    }

    /// A grid of tiles as wide as the window has room for.
    fn grid(&self) -> views::SectionView {
        let view = views::SectionView::default();
        view.set_cover_width(self.cover_width(30));
        view
    }

    /// Lists the libraries a search can be kept to, as they are now.
    pub(super) fn fill_search_places(&self) {
        let imp = self.imp();
        let Some(places) = imp.search_places.borrow().clone() else {
            return;
        };
        let mut names = vec![gettext("Everywhere")];
        names.extend(imp._sidebar_box.sections().into_iter().map(|section| section.title));
        let shown: Vec<String> = places
            .model()
            .and_downcast::<gtk::StringList>()
            .map(|list| (0..list.n_items()).filter_map(|at| list.string(at)).map(Into::into).collect())
            .unwrap_or_default();
        if shown != names {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            places.set_model(Some(&gtk::StringList::new(&names)));
            places.set_selected(0);
        }
        places.set_visible(names.len() > 2);
    }

    /// The page to search on: there is one, with what was typed last.
    fn search_page(&self) -> Shown {
        let imp = self.imp();
        if let Some(shown) = imp.search_page.borrow().as_ref() {
            return shown.clone();
        }
        let view = views::SearchView::default();
        view.set_cover_width(self.cover_width(30));
        let entry = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search"))
            .search_delay(SEARCH_DELAY.as_millis() as u32)
            .hexpand(true)
            .build();
        entry.connect_search_changed(glib::clone!(
            #[weak]
            view,
            move |entry| {
                let query = entry.text();
                // A single letter finds half the library.
                if query.chars().count() >= 2 && view.query() != query {
                    view.search(&query);
                }
            }
        ));
        entry.connect_stop_search(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.go_back()
        ));
        let (page, _, header) = self.wrap(&view, Ok(gettext("Search")), Vec::new(), false);
        let clamp = adw::Clamp::builder()
            .maximum_size(480)
            .tightening_threshold(320)
            .hexpand(true)
            .child(&entry)
            .build();
        header.set_title_widget(Some(&clamp));
        // Where to search: everywhere, or in one library.
        let places = gtk::DropDown::builder()
            .tooltip_text(gettext("Where to search"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        places.connect_selected_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            view,
            move |places| {
                // The first one is everywhere.
                let sections = window.imp()._sidebar_box.sections();
                let section = (places.selected() as usize)
                    .checked_sub(1)
                    .and_then(|index| sections.get(index))
                    .map(|section| section.key);
                view.set_section(section);
            }
        ));
        header.pack_end(&places);
        imp.search_places.replace(Some(places));
        self.fill_search_places();
        let shown = Shown {
            page,
            location: Location::Search(String::new()),
            view: PageView::Search(view),
        };
        imp.search_entry.replace(Some(entry));
        imp.search_page.replace(Some(shown.clone()));
        shown
    }

    /// The page of the video: there is one, for as long as the window is.
    pub(super) fn player_page(&self) -> Shown {
        let imp = self.imp();
        if let Some(shown) = imp.player_page.get() {
            return shown.clone();
        }
        let view = &imp._player_view;
        let (page, toolbar, _) = self.wrap(view, Err(view.title_label()), Vec::new(), false);
        let _ = imp.player_toolbar.set(toolbar);
        // In the window from the start, also while it does not show: the
        // video is drawn on a surface that has to be there before it plays.
        imp._nav.add(&page);
        let shown = Shown {
            page,
            location: Location::Player,
            view: PageView::Player,
        };
        let _ = imp.player_page.set(shown.clone());
        shown
    }

    /// Shows the new state of an item wherever it is on screen.
    pub(super) fn item_changed(&self, item: &girens_model::model::Item) {
        self.imp()._player_view.update_item(item);
        for shown in self.all_pages() {
            shown.view.update_item(item);
        }
    }

    /// Adapts the pages when the window gets narrower or wider.
    pub(super) fn apply_width(&self, width: i32) {
        let imp = self.imp();
        let cover_width = |margin: i32| (width / 2 - margin).min(views::COVER_WIDTH);
        views::list::set_narrow(width < 700);
        for shown in self.all_pages() {
            shown.view.set_cover_width(&cover_width);
        }
        views::list::set_compact(width < 820);
        for shown in self.all_pages() {
            match &shown.view {
                PageView::Show(view) => view.set_narrow(width < 820),
                PageView::Album(view) => view.set_narrow(width < 820),
                _ => {}
            }
        }
        imp._player_view.set_window_width(width);
        imp._media_box_music.set_narrow(width < 700);
    }

    /// The photo on screen, when the page on top shows one.
    pub(super) fn visible_photo(&self) -> Option<views::PhotoView> {
        match self.visible()?.view {
            PageView::Photo(view) => Some(view),
            _ => None,
        }
    }
}
