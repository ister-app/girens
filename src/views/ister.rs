//! What only an Ister server offers about an item: when it was played,
//! and which picture stands for it.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use girens_ister::IsterServer;
use girens_model::ItemId;
use gtk::glib;

use crate::i18n::{gettext, gettext_f};
use crate::session::Session;
use crate::{images, runtime};

thread_local! {
    /// Whether the user runs the server that is connected.
    static ADMIN: Cell<bool> = const { Cell::new(false) };
    /// Whether that server can be asked what went wrong on it.
    static DIAGNOSTICS: Cell<bool> = const { Cell::new(false) };
}

/// The Ister server that is connected, when it is one.
pub fn server() -> Option<IsterServer> {
    Session::current().server()?.as_ister().cloned()
}

/// Whether the user runs the connected server, as far as is known.
pub fn is_admin() -> bool {
    ADMIN.get()
}

/// Asks the server whether the user runs it; until it answered, and on
/// another kind of server, they do not.
pub fn learn_admin() {
    ADMIN.set(false);
    DIAGNOSTICS.set(false);
    let Some(server) = server() else {
        return;
    };
    glib::spawn_future_local(async move {
        let (admin, diagnostics) = runtime::run(async move {
            let admin = server.is_admin().await.unwrap_or(false);
            (admin, admin && server.knows_diagnostics().await)
        })
        .await;
        ADMIN.set(admin);
        DIAGNOSTICS.set(diagnostics);
    });
}

/// Whether the user runs a server that tells what went wrong on it.
pub fn has_diagnostics() -> bool {
    DIAGNOSTICS.get()
}

/// Whether the server can be asked about the files of this item.
pub fn has_file_diagnostics(item: ItemId) -> bool {
    has_diagnostics() && IsterServer::has_media_files(item)
}

/// Whether the times this item was played can be shown.
pub fn has_history(item: ItemId) -> bool {
    server().is_some() && IsterServer::has_playback_history(item)
}

/// Whether the user may choose the picture of this item.
pub fn has_artwork(item: ItemId) -> bool {
    is_admin() && IsterServer::has_artwork(item)
}

/// A dialog with a header bar over `content`.
fn dialog(title: &str, content: &impl IsA<gtk::Widget>, header: &adw::HeaderBar) -> adw::Dialog {
    let page = adw::ToolbarView::new();
    page.add_top_bar(header);
    page.set_content(Some(content));
    adw::Dialog::builder()
        .title(title)
        .content_width(460)
        .content_height(520)
        .child(&page)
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

/// A moment the server wrote, as the user's place writes dates.
fn moment(at: &str) -> String {
    girens_core::util::unix_seconds(at)
        .and_then(|seconds| glib::DateTime::from_unix_local(seconds).ok())
        .and_then(|time| time.format("%e %B %Y, %H:%M").ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_else(|| at.to_owned())
}

/// Shows the times the item was played; each can be taken back.
pub fn present_history(parent: &impl IsA<gtk::Widget>, item: ItemId) {
    let Some(server) = server() else {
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
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&adw::Clamp::builder().child(&list).build())
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("document-open-recent-symbolic")
        .title(gettext("Not Played Yet"))
        .description(gettext("Every time this is played is listed here."))
        .css_classes(["compact"])
        .build();
    let stack = gtk::Stack::new();
    let waiting = spinner();
    stack.add_child(&waiting);
    stack.add_child(&scrolled);
    stack.add_child(&empty);
    let dialog = dialog(&gettext("Play History"), &stack, &adw::HeaderBar::new());

    glib::spawn_future_local(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        stack,
        #[weak]
        list,
        #[weak]
        scrolled,
        #[weak]
        empty,
        async move {
            let plays = {
                let server = server.clone();
                runtime::run(async move { server.playback_history(item).await }).await
            };
            let plays = match plays {
                Ok(plays) => plays,
                Err(err) => {
                    dialog.close();
                    crate::notify::failure(&crate::messages::could_not_load_play_history(), &err);
                    return;
                }
            };
            if plays.is_empty() {
                stack.set_visible_child(&empty);
                return;
            }
            for play in plays {
                let what = girens_core::util::detail_line([
                    play.track.clone(),
                    play.album.clone(),
                    play.chapter
                        .map(|chapter| gettext_f("Chapter {}", &[&chapter.to_string()])),
                    (!play.finished).then(crate::messages::not_end),
                ]);
                let row = adw::ActionRow::builder()
                    .title(moment(&play.at))
                    .subtitle(what)
                    .build();
                let remove = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(crate::messages::remove_from_history())
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                row.add_suffix(&remove);
                let server = server.clone();
                remove.connect_clicked(glib::clone!(
                    #[weak]
                    row,
                    #[weak]
                    list,
                    #[weak]
                    stack,
                    #[weak]
                    empty,
                    move |button| {
                        button.set_sensitive(false);
                        let (server, id) = (server.clone(), play.id.clone());
                        glib::spawn_future_local(glib::clone!(
                            #[weak]
                            button,
                            async move {
                                let done =
                                    runtime::run(async move { server.delete_play(&id).await })
                                        .await;
                                match done {
                                    Ok(()) => {
                                        list.remove(&row);
                                        if list.first_child().is_none() {
                                            stack.set_visible_child(&empty);
                                        }
                                        // What shows whether it was played
                                        // asks again.
                                        let _ = stack.activate_action(
                                            "win.refresh-item-by-id",
                                            Some(&item.as_str().to_variant()),
                                        );
                                    }
                                    Err(err) => {
                                        button.set_sensitive(true);
                                        crate::notify::failure(
                                            &crate::messages::could_not_remove_from_history(),
                                            &err,
                                        );
                                    }
                                }
                            }
                        ));
                    }
                ));
                list.append(&row);
            }
            stack.set_visible_child(&scrolled);
        }
    ));
    dialog.present(Some(parent));
}

/// What the artwork dialog shows and works with.
struct Artwork {
    server: IsterServer,
    item: ItemId,
    background: Cell<bool>,
    stack: gtk::Stack,
    waiting: adw::Spinner,
    scrolled: gtk::ScrolledWindow,
    empty: adw::StatusPage,
    pictures: gtk::FlowBox,
    /// Counts the times the pictures were asked for: an answer to an
    /// earlier question is dropped.
    asked: Cell<u32>,
}

impl Artwork {
    /// Tells the window that the item looks different now.
    fn changed(&self) {
        let _ = self.stack.activate_action(
            "win.refresh-item-by-id",
            Some(&self.item.as_str().to_variant()),
        );
    }

    /// Asks for the pictures there are and shows them.
    fn load(self: &Rc<Self>) {
        let asked = self.asked.get() + 1;
        self.asked.set(asked);
        self.stack.set_visible_child(&self.waiting);
        let state = self.clone();
        glib::spawn_future_local(async move {
            let (server, item, background) =
                (state.server.clone(), state.item, state.background.get());
            let found = runtime::run(async move { server.artwork(item, background).await }).await;
            if state.asked.get() != asked {
                return;
            }
            let found = match found {
                Ok(found) => found,
                Err(err) => {
                    crate::notify::failure(&gettext("Could not load the pictures"), &err);
                    Vec::new()
                }
            };
            state.pictures.remove_all();
            if found.is_empty() {
                state.stack.set_visible_child(&state.empty);
                return;
            }
            // Music and podcasts have a square cover.
            let id = state.item.as_str();
            let square = ["album-", "artist-", "track-", "podcast-"]
                .iter()
                .any(|kind| id.starts_with(kind));
            let (width, height) = match (background, square) {
                (true, _) => (224, 126),
                (false, true) => (150, 150),
                (false, false) => (132, 198),
            };
            for candidate in found {
                let picture = gtk::Picture::builder()
                    .content_fit(gtk::ContentFit::Cover)
                    .can_shrink(true)
                    .build();
                // A box gives the size: the picture lies over it, so that
                // a large one does not stretch the tile.
                let frame = gtk::Box::builder()
                    .width_request(width)
                    .height_request(height)
                    .build();
                let framed = gtk::Overlay::builder()
                    .child(&frame)
                    .overflow(gtk::Overflow::Hidden)
                    .css_classes(["cover-picture", "artwork-choice"])
                    .halign(gtk::Align::Center)
                    .build();
                framed.add_overlay(&picture);
                if candidate.selected {
                    let mark = gtk::Image::builder()
                        .icon_name("object-select-symbolic")
                        .halign(gtk::Align::End)
                        .valign(gtk::Align::Start)
                        .margin_top(6)
                        .margin_end(6)
                        .css_classes(["osd", "downloaded-badge"])
                        .build();
                    framed.add_overlay(&mark);
                }
                let size = candidate
                    .width
                    .zip(candidate.height)
                    .map(|(width, height)| format!("{width} × {height}"));
                let caption = gtk::Label::builder()
                    .label(girens_core::util::detail_line([
                        candidate.selected.then(|| gettext("Chosen")),
                        (candidate.stored && !candidate.selected).then(|| gettext("On the server")),
                        size,
                        candidate.language.clone(),
                    ]))
                    .css_classes(["caption", "dim-label"])
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .max_width_chars(1)
                    .xalign(0.0)
                    .build();
                let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
                content.append(&framed);
                content.append(&caption);
                let button = gtk::Button::builder()
                    .child(&content)
                    .css_classes(["flat", "cover-tile"])
                    .halign(gtk::Align::Center)
                    .valign(gtk::Align::Start)
                    .build();
                let key = candidate.key.clone();
                button.connect_clicked(glib::clone!(
                    #[strong]
                    state,
                    move |_| {
                        let (server, item, background, key) = (
                            state.server.clone(),
                            state.item,
                            state.background.get(),
                            key.clone(),
                        );
                        state.stack.set_visible_child(&state.waiting);
                        let state = state.clone();
                        glib::spawn_future_local(async move {
                            let done = runtime::run(async move {
                                server.choose_artwork(item, background, &key).await
                            })
                            .await;
                            if let Err(err) = done {
                                crate::notify::failure(
                                    &crate::messages::could_not_choose_picture(),
                                    &err,
                                );
                            } else {
                                state.changed();
                            }
                            state.load();
                        });
                    }
                ));
                state.pictures.insert(&button, -1);
                // The picture comes when it is there; the tile stands already.
                let general = Session::current().server();
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    picture,
                    async move {
                        let texture = match (candidate.stored, general) {
                            (true, Some(server)) => {
                                images::cover(&server, ItemId::new(&candidate.key), &candidate.url, (width, height))
                                    .await
                            }
                            _ => images::web(&candidate.url).await,
                        };
                        if let Some(texture) = texture {
                            picture.set_paintable(Some(&texture));
                        }
                    }
                ));
            }
            state.stack.set_visible_child(&state.scrolled);
        });
    }
}

/// Lets who runs the server choose the cover or the background of an item.
pub fn present_artwork(parent: &impl IsA<gtk::Widget>, item: ItemId) {
    let Some(server) = server() else {
        return;
    };
    let pictures = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .valign(gtk::Align::Start)
        .max_children_per_line(8)
        .margin_top(6)
        .margin_bottom(12)
        .margin_start(6)
        .margin_end(6)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&pictures)
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("image-x-generic-symbolic")
        .title(gettext("No Pictures"))
        .description(gettext("Nothing was found to choose from."))
        .css_classes(["compact"])
        .build();
    let stack = gtk::Stack::new();
    let waiting = spinner();
    stack.add_child(&waiting);
    stack.add_child(&scrolled);
    stack.add_child(&empty);

    let state = Rc::new(Artwork {
        server,
        item,
        background: Cell::new(false),
        stack: stack.clone(),
        waiting,
        scrolled,
        empty,
        pictures,
        asked: Cell::new(0),
    });

    // Which of the two pictures of an item is chosen.
    let cover = gtk::ToggleButton::builder()
        .label(gettext("Cover"))
        .active(true)
        .build();
    let background = gtk::ToggleButton::builder()
        .label(gettext("Background"))
        .group(&cover)
        .build();
    let which = gtk::Box::builder().css_classes(["linked"]).build();
    which.append(&cover);
    which.append(&background);
    background.connect_toggled(glib::clone!(
        #[strong]
        state,
        move |button| {
            state.background.set(button.is_active());
            state.load();
        }
    ));
    let reset = gtk::Button::builder()
        .label(gettext("Reset"))
        .tooltip_text(gettext("Leave the choice to the server again"))
        .build();
    reset.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |_| {
            let (server, item, background) =
                (state.server.clone(), state.item, state.background.get());
            let state = state.clone();
            glib::spawn_future_local(async move {
                let done =
                    runtime::run(async move { server.reset_artwork(item, background).await }).await;
                if let Err(err) = done {
                    crate::notify::failure(&crate::messages::could_not_reset_picture(), &err);
                } else {
                    state.changed();
                }
                state.load();
            });
        }
    ));
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&which));
    header.pack_start(&reset);

    let dialog = dialog(&gettext("Artwork"), &stack, &header);
    dialog.set_content_width(760);
    dialog.set_content_height(620);
    state.load();
    dialog.present(Some(parent));
}
