//! The items that have an offline copy. They can be shown and played without
//! a connection to the server.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use super::List;
use crate::i18n::gettext;
use crate::session::Session;
use crate::sync;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct DownloadsView {
        pub list: List,
        /// The books and comics that are kept to read, above the rest.
        pub books: adw::PreferencesGroup,
        pub book_rows: std::cell::RefCell<Vec<adw::ActionRow>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DownloadsView {
        const NAME: &'static str = "GirensDownloadsView";
        type Type = super::DownloadsView;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for DownloadsView {
        fn constructed(&self) {
            self.parent_constructed();
            // The header bar names the page.
            self.list.set_grid_mode();
            self.list.set_margin_top(8);

            self.books.set_title(&gettext("Books and Comics"));
            self.books.set_visible(false);
            let books = adw::Clamp::builder()
                .maximum_size(700)
                .margin_top(12)
                .margin_start(12)
                .margin_end(12)
                .child(&self.books)
                .build();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            content.set_vexpand(true);
            content.append(&books);
            content.append(&self.list);
            // Keeping a book happens on its own page: look again on return.
            self.obj().connect_map(|view| view.refresh_books());
            self.obj().set_child(Some(&content));

            // A copy that arrives or goes while the page is open shows at
            // once.
            let view = self.obj().downgrade();
            sync::Sync::current().connect(move |event| {
                let changed = matches!(
                    event,
                    sync::Event::Downloading(_, false)
                        | sync::Event::Busy(false)
                        | sync::Event::EntriesChanged
                );
                if let Some(view) = view.upgrade().filter(|view| changed && view.is_mapped()) {
                    view.refresh();
                }
            });
        }
    }

    impl WidgetImpl for DownloadsView {}
    impl BinImpl for DownloadsView {}
}

glib::wrapper! {
    pub struct DownloadsView(ObjectSubclass<imp::DownloadsView>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for DownloadsView {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl DownloadsView {
    /// Reads the offline copies from the disk again.
    pub fn refresh(&self) {
        let list = &self.imp().list;
        let session = Session::current();
        let items = match (session.machine_identifier(), session.user_key()) {
            (Some(machine), Some(user)) => sync::offline_items(&machine, &user),
            _ => Vec::new(),
        };
        self.refresh_books();
        let empty = items.is_empty() && self.imp().book_rows.borrow().is_empty();
        list.set_items(items);
        list.set_empty_message(empty.then(|| gettext("Nothing downloaded yet")).as_deref());
    }

    /// Lists the books and comics that are kept on this device.
    fn refresh_books(&self) {
        let imp = self.imp();
        for row in imp.book_rows.take() {
            imp.books.remove(&row);
        }
        let kept = girens_core::shelf::all();
        imp.books.set_visible(!kept.is_empty());
        for (file, note) in kept {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&note.title))
                .subtitle(glib::markup_escape_text(note.author.as_deref().unwrap_or_default()))
                .activatable(true)
                .action_name("win.read-by-id")
                .action_target(&note.book.to_variant())
                .build();
            row.add_prefix(&gtk::Image::from_icon_name(if note.pages.is_some() {
                "girens-comic-symbolic"
            } else {
                "girens-book-symbolic"
            }));
            let remove = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .tooltip_text(gettext("Remove from this device"))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let view = self.downgrade();
            remove.connect_clicked(move |_| {
                girens_core::shelf::forget(&file);
                if let Some(view) = view.upgrade() {
                    view.refresh();
                }
            });
            row.add_suffix(&remove);
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            imp.books.add(&row);
            imp.book_rows.borrow_mut().push(row);
        }
    }

    /// Asks whether everything kept on this device may go, and takes it
    /// away: what was asked to be kept is no longer, and the copies go with
    /// the next sync, which starts at once.
    pub fn ask_remove_all(&self) {
        let dialog = adw::AlertDialog::builder()
            .heading(gettext("Remove All Downloads?"))
            .body(gettext(
                "Films, music, books and comics kept on this device are removed from it. They stay on the server.",
            ))
            .build();
        dialog.add_responses(&[
            ("cancel", &gettext("Cancel")),
            ("remove", &gettext("Remove All")),
        ]);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        dialog.connect_response(
            Some("remove"),
            glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| {
                    let manager = sync::Sync::current();
                    for entry in manager.entries() {
                        manager.remove(entry.rating_key);
                    }
                    manager.run();
                    for (file, _) in girens_core::shelf::all() {
                        girens_core::shelf::forget(&file);
                    }
                    view.refresh();
                }
            ),
        );
        dialog.present(Some(self));
    }

    pub fn set_cover_width(&self, width: i32) {
        self.imp().list.set_cover_width(width);
    }
}
