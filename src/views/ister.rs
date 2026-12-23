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

/// Whether the user may have the server fetch this item anew.
pub fn has_refresh(item: ItemId) -> bool {
    is_admin() && IsterServer::has_refresh(item)
}

/// Has the server throw away and fetch anew what it tells of an item.
pub fn fetch_details(item: ItemId) {
    let Some(server) = server() else {
        return;
    };
    glib::spawn_future_local(async move {
        match runtime::run(async move { server.refresh_item(item).await }).await {
            Ok(()) => crate::notify::message(&gettext("The server fetches the details again")),
            Err(err) => crate::notify::failure(&gettext("The server could not start that"), &err),
        }
    });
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

    /// Does something to the pictures of the item, and shows what there
    /// is after it.
    fn change<Fut>(self: &Rc<Self>, failed: String, work: impl FnOnce(IsterServer, ItemId, bool) -> Fut)
    where
        Fut: std::future::Future<Output = girens_model::Result<()>> + Send + 'static,
    {
        self.stack.set_visible_child(&self.waiting);
        let doing = work(self.server.clone(), self.item, self.background.get());
        let state = self.clone();
        glib::spawn_future_local(async move {
            match runtime::run(doing).await {
                Ok(()) => state.changed(),
                Err(err) => crate::notify::failure(&failed, &err),
            }
            state.load();
        });
    }

    /// Asks whether a picture that was added may go, and removes it.
    fn ask_remove(self: &Rc<Self>, from: &impl IsA<gtk::Widget>, key: String) {
        let dialog = adw::AlertDialog::builder()
            .heading(gettext("Remove This Picture?"))
            .body(gettext("The server throws it away. When it was the one that shows, the server chooses another."))
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("remove", &gettext("_Remove"))]);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        let state = self.clone();
        dialog.connect_response(Some("remove"), move |_, _| {
            let key = key.clone();
            state.change(crate::messages::could_not_remove_picture(), move |server, _, _| async move {
                server.delete_artwork(&key).await
            });
        });
        dialog.present(Some(from));
    }

    /// Lets the user pick a picture of this device and sends it.
    fn ask_upload(self: &Rc<Self>, from: &impl IsA<gtk::Widget>) {
        let pictures = gtk::FileFilter::new();
        pictures.set_name(Some(&gettext("Pictures")));
        for mime in ["image/jpeg", "image/png", "image/webp"] {
            pictures.add_mime_type(mime);
        }
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&pictures);
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Upload a Picture"))
            .filters(&filters)
            .modal(true)
            .build();
        let window = from.root().and_downcast::<gtk::Window>();
        let state = self.clone();
        chooser.open(window.as_ref(), gtk::gio::Cancellable::NONE, move |chosen| {
            let Some(path) = chosen.ok().and_then(|file| file.path()) else {
                return;
            };
            /// The most the server takes.
            const MOST: u64 = 20 * 1024 * 1024;
            let mime = match path
                .extension()
                .map(|extension| extension.to_string_lossy().to_lowercase())
                .as_deref()
            {
                Some("png") => "image/png",
                Some("webp") => "image/webp",
                _ => "image/jpeg",
            };
            if std::fs::metadata(&path).is_ok_and(|about| about.len() > MOST) {
                crate::notify::message(&gettext("The picture is larger than 20 MB, which is the most the server takes"));
                return;
            }
            state.change(crate::messages::could_not_add_picture(), move |server, item, background| async move {
                let bytes = tokio::fs::read(&path).await.map_err(|source| girens_model::Error::Io {
                    path: path.display().to_string(),
                    source,
                })?;
                server.upload_artwork(item, background, mime, bytes).await
            });
        });
    }

    /// Asks where in the video the picture is, and has the server take it.
    fn ask_frame(self: &Rc<Self>, from: &impl IsA<gtk::Widget>) {
        let position = adw::EntryRow::builder()
            .title(gettext("Position, as 1:23:45"))
            .activates_default(true)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        list.append(&position);
        let dialog = adw::AlertDialog::builder()
            .heading(gettext("Take From the Video"))
            .body(gettext("What the video shows at this moment becomes the picture."))
            .extra_child(&list)
            .close_response("cancel")
            .default_response("take")
            .build();
        dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("take", &gettext("_Take"))]);
        dialog.set_response_appearance("take", adw::ResponseAppearance::Suggested);
        let state = self.clone();
        dialog.connect_response(Some("take"), move |_, _| {
            let Some(at) = position_ms(&position.text()) else {
                crate::notify::message(&gettext("That is not a position in the video"));
                return;
            };
            state.change(crate::messages::could_not_add_picture(), move |server, item, background| async move {
                server.frame_artwork(item, background, None, at).await
            });
        });
        dialog.present(Some(from));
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
                        (candidate.added && !candidate.selected).then(|| gettext("Added")),
                        (candidate.stored && !candidate.added && !candidate.selected)
                            .then(|| gettext("On the server")),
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
                // What who runs the server added can be taken away again.
                let tile = gtk::Overlay::builder().child(&button).build();
                if candidate.added {
                    let remove = gtk::Button::builder()
                        .icon_name("user-trash-symbolic")
                        .tooltip_text(crate::messages::remove_this_picture())
                        .halign(gtk::Align::Start)
                        .valign(gtk::Align::Start)
                        .margin_top(10)
                        .margin_start(10)
                        .css_classes(["osd", "circular"])
                        .build();
                    let key = candidate.key.clone();
                    remove.connect_clicked(glib::clone!(
                        #[strong]
                        state,
                        move |button| state.ask_remove(button, key.clone())
                    ));
                    tile.add_overlay(&remove);
                }
                state.pictures.insert(&tile, -1);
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

/// `1:23:45`, `23:45` or `45` in milliseconds.
fn position_ms(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut seconds = 0.0;
    for (index, part) in parts.iter().enumerate() {
        // Only the seconds may have a part after the point.
        let value: f64 = if index + 1 == parts.len() {
            part.trim().replace(',', ".").parse().ok()?
        } else {
            part.trim().parse::<u32>().ok()?.into()
        };
        if value < 0.0 || (index > 0 && value >= 60.0) {
            return None;
        }
        seconds = seconds * 60.0 + value;
    }
    Some((seconds * 1000.0).round() as u64)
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
    // Pictures the server does not have and is not offered.
    let add = gtk::MenuButton::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text(gettext("Add a Picture"))
        .build();
    let choices = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::builder().child(&choices).css_classes(["menu"]).build();
    let choice = |label: String| {
        let button = gtk::Button::builder().css_classes(["flat"]).build();
        button.set_child(Some(&gtk::Label::builder().label(label).xalign(0.0).build()));
        choices.append(&button);
        button
    };
    choice(gettext("Upload a Picture…")).connect_clicked(glib::clone!(
        #[strong]
        state,
        #[weak]
        popover,
        #[weak]
        add,
        move |_| {
            popover.popdown();
            state.ask_upload(&add);
        }
    ));
    if IsterServer::has_frame_artwork(item) {
        choice(gettext("Take From the Video…")).connect_clicked(glib::clone!(
            #[strong]
            state,
            #[weak]
            popover,
            #[weak]
            add,
            move |_| {
                popover.popdown();
                state.ask_frame(&add);
            }
        ));
    }
    add.set_popover(Some(&popover));
    header.pack_end(&add);

    let dialog = dialog(&gettext("Artwork"), &stack, &header);
    dialog.set_content_width(760);
    dialog.set_content_height(620);
    state.load();
    dialog.present(Some(parent));
    // `GIRENS_DEBUG_ARTWORK="frame <ms>"` takes a picture from the video,
    // `ask-frame` asks where from, `remove` asks about the first one
    // that was added.
    #[cfg(debug_assertions)]
    if let Ok(wanted) = std::env::var("GIRENS_DEBUG_ARTWORK") {
        glib::spawn_future_local(async move {
            glib::timeout_future_seconds(2).await;
            match wanted.split_once(' ').unwrap_or((&wanted, "")) {
                ("frame", at) => {
                    let at = at.parse().unwrap_or(1000);
                    state.change(crate::messages::could_not_add_picture(), move |server, item, background| async move {
                        server.frame_artwork(item, background, None, at).await
                    });
                }
                ("ask-frame", _) => state.ask_frame(&add),
                ("remove", _) => {
                    let asked = {
                        let (server, item) = (state.server.clone(), state.item);
                        runtime::run(async move { server.artwork(item, false).await }).await
                    };
                    let added = asked.ok().and_then(|all| all.into_iter().find(|one| one.added));
                    if let Some(candidate) = added {
                        state.ask_remove(&add, candidate.key);
                    }
                }
                _ => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_is_read_as_it_is_written() {
        assert_eq!(position_ms("1:23:45"), Some(5_025_000));
        assert_eq!(position_ms("2:05"), Some(125_000));
        assert_eq!(position_ms(" 7,5 "), Some(7_500));
        assert_eq!(position_ms("1:75"), None);
        assert_eq!(position_ms("soon"), None);
        assert_eq!(position_ms(""), None);
    }
}
