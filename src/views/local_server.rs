//! The server on this computer, for someone who has none: the questions of
//! its first start (who runs it, where the media is) and, later, the same
//! choices to change.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use girens_core::local_server::{Library, Settings};
use gtk::glib;

use crate::i18n::gettext;

/// The fewest characters the server takes as a password.
const SHORTEST_PASSWORD: usize = 8;

/// Who is to run a new server.
#[derive(Debug, Clone)]
pub struct Administrator {
    pub username: String,
    pub password: String,
}

/// What the user chose.
#[derive(Debug, Clone)]
pub struct Answer {
    /// Of a server that is set up now; none when only its settings change.
    pub administrator: Option<Administrator>,
    pub settings: Settings,
}

/// The kinds of library the dialog asks a folder for, with the name the
/// library gets.
fn kinds() -> [(&'static str, String); 6] {
    [
        ("MOVIE", gettext("Films")),
        ("SHOW", gettext("Series")),
        ("MUSIC", gettext("Music")),
        ("BOOK", gettext("Books")),
        ("COMIC", gettext("Comics")),
        ("PHOTO", gettext("Photos")),
    ]
}

/// The settings with the folders of the dialog put in: one library per kind
/// that has folders. Libraries of kinds the dialog does not ask for stay as
/// they were, and so does the name of a library that exists.
fn with_folders(mut settings: Settings, chosen: &[(&'static str, String, Vec<String>)]) -> Settings {
    for (kind, name, folders) in chosen {
        let existing = settings.libraries.iter().position(|library| library.kind == *kind);
        match (existing, folders.is_empty()) {
            (Some(index), true) => {
                settings.libraries.remove(index);
            }
            (Some(index), false) => settings.libraries[index].folders.clone_from(folders),
            (None, true) => {}
            (None, false) => settings.libraries.push(Library {
                name: name.clone(),
                kind: (*kind).to_owned(),
                folders: folders.clone(),
            }),
        }
    }
    settings
}

fn text_of(row: &impl IsA<gtk::Editable>) -> String {
    row.text().trim().to_owned()
}

/// A folder as people know it. Inside a sandbox a chosen folder has a path
/// that only means something there; the portal that handed it out tells
/// where it is on the computer.
fn shown_as(path: &str) -> String {
    const HOST_PATH: &str = "xattr::document-portal.host-path";
    gtk::gio::File::for_path(path)
        .query_info(HOST_PATH, gtk::gio::FileQueryInfoFlags::NONE, gtk::gio::Cancellable::NONE)
        .ok()
        .and_then(|info| info.attribute_string(HOST_PATH))
        .map_or_else(|| path.to_owned(), |host| host.to_string())
}

/// One kind of media: the folders chosen for it, and the rows that show them.
struct Folders {
    kind: &'static str,
    name: String,
    chosen: RefCell<Vec<String>>,
    row: adw::ExpanderRow,
    shown: RefCell<Vec<adw::ActionRow>>,
}

impl Folders {
    fn new(kind: &'static str, name: String, chosen: Vec<String>) -> Rc<Self> {
        let row = adw::ExpanderRow::builder().title(glib::markup_escape_text(&name)).build();
        let add = gtk::Button::builder()
            .icon_name("folder-new-symbolic")
            .tooltip_text(gettext("Add a Folder"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        row.add_suffix(&add);
        let folders = Rc::new(Self { kind, name, chosen: RefCell::new(chosen), row, shown: RefCell::default() });
        add.connect_clicked(glib::clone!(
            #[strong]
            folders,
            move |button| folders.choose(button)
        ));
        folders.show();
        folders
    }

    fn choose(self: &Rc<Self>, from: &gtk::Button) {
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Choose a Folder"))
            .modal(true)
            .build();
        let window = from.root().and_downcast::<gtk::Window>();
        let folders = self.clone();
        chooser.select_folder(window.as_ref(), gtk::gio::Cancellable::NONE, move |chosen| {
            let Some(path) = chosen.ok().and_then(|folder| folder.path()) else {
                return;
            };
            let path = path.display().to_string();
            let new = !folders.chosen.borrow().contains(&path);
            if new {
                folders.chosen.borrow_mut().push(path);
                folders.show();
                folders.row.set_expanded(true);
            }
        });
    }

    /// Shows the folders as they are chosen now.
    fn show(self: &Rc<Self>) {
        for row in self.shown.take() {
            self.row.remove(&row);
        }
        let chosen = self.chosen.borrow().clone();
        self.row.set_subtitle(&match chosen.len() {
            0 => gettext("No folder"),
            1 => glib::markup_escape_text(&shown_as(&chosen[0])).into(),
            count => girens_core::i18n::ngettext_f("{} folder", "{} folders", count as u32),
        });
        self.row.set_enable_expansion(!chosen.is_empty());
        for path in chosen {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&shown_as(&path)))
                .title_lines(1)
                .build();
            let remove = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .tooltip_text(gettext("Remove the Folder"))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            remove.connect_clicked(glib::clone!(
                #[strong(rename_to = folders)]
                self,
                move |_| {
                    folders.chosen.borrow_mut().retain(|kept| *kept != path);
                    folders.show();
                }
            ));
            row.add_suffix(&remove);
            self.row.add_row(&row);
            self.shown.borrow_mut().push(row);
        }
    }
}

/// Asks what a server on this computer needs to know. `existing` are the
/// settings of a server that runs already; without them the dialog also
/// asks who is to run the new one. Nothing when the user closes it.
pub async fn ask(parent: &impl IsA<gtk::Widget>, existing: Option<Settings>) -> Option<Answer> {
    let setting_up = existing.is_none();
    let settings = existing.unwrap_or_default();
    let page = adw::PreferencesPage::new();

    let username = adw::EntryRow::builder().title(gettext("User name")).build();
    let password = adw::PasswordEntryRow::builder().title(gettext("Password")).build();
    let repeated = adw::PasswordEntryRow::builder().title(gettext("Password, once more")).build();
    if setting_up {
        let account = adw::PreferencesGroup::builder()
            .title(gettext("Your Account"))
            .description(gettext(
                "You sign in with this on every device. The password has at least 8 characters.",
            ))
            .build();
        username.set_text(&glib::user_name().to_string_lossy());
        account.add(&username);
        account.add(&password);
        account.add(&repeated);
        page.add(&account);
    }

    let server = adw::PreferencesGroup::builder().title(gettext("The Server")).build();
    let name = adw::EntryRow::builder().title(gettext("Name")).build();
    name.set_text(settings.name.as_deref().unwrap_or(&glib::host_name()));
    let on_network = adw::SwitchRow::builder()
        .title(gettext("Let Other Devices Use It"))
        .subtitle(gettext(
            "Televisions, phones and other computers in your home can then sign in to this computer",
        ))
        .active(settings.on_network)
        .build();
    server.add(&name);
    server.add(&on_network);
    page.add(&server);

    let media = adw::PreferencesGroup::builder()
        .title(gettext("Your Media"))
        .description(gettext(
            "Choose the folders that hold what you want to watch, listen to and read. You can change this later.",
        ))
        .build();
    let folders: Vec<Rc<Folders>> = kinds()
        .into_iter()
        .map(|(kind, title)| {
            let chosen = settings
                .libraries
                .iter()
                .find(|library| library.kind == kind)
                .map(|library| library.folders.clone())
                .unwrap_or_default();
            let folders = Folders::new(kind, title, chosen);
            media.add(&folders.row);
            folders
        })
        .collect();
    page.add(&media);

    let artwork = adw::PreferencesGroup::builder()
        .title(gettext("Posters and Descriptions"))
        .description(gettext(
            "These come from themoviedb.org, with a key of your own: make a free account there and copy the “API Read Access Token” from its settings. Without it your films and series show without posters.",
        ))
        .build();
    let tmdb = adw::EntryRow::builder().title(gettext("API Read Access Token")).build();
    tmdb.set_text(settings.tmdb_api_key.as_deref().unwrap_or_default());
    let site = gtk::LinkButton::builder()
        .label("themoviedb.org")
        .uri("https://www.themoviedb.org/settings/api")
        .valign(gtk::Align::Center)
        .build();
    artwork.set_header_suffix(Some(&site));
    artwork.add(&tmdb);
    page.add(&artwork);

    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    let cancel = gtk::Button::with_label(&gettext("Cancel"));
    let done = gtk::Button::builder()
        .label(if setting_up { gettext("Set Up") } else { gettext("Save") })
        .css_classes(["suggested-action"])
        .build();
    header.pack_start(&cancel);
    header.pack_end(&done);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    let dialog = adw::Dialog::builder()
        .title(if setting_up { gettext("A Server on This Computer") } else { gettext("The Server on This Computer") })
        .content_width(560)
        .content_height(720)
        .child(&view)
        .build();

    // Only what can work can be sent: the server would refuse the rest.
    let check = {
        let (username, password, repeated, done) = (username.clone(), password.clone(), repeated.clone(), done.clone());
        move || {
            let fits = !setting_up
                || (!text_of(&username).is_empty()
                    && !text_of(&username).contains(char::is_whitespace)
                    && password.text().chars().count() >= SHORTEST_PASSWORD
                    && password.text() == repeated.text());
            done.set_sensitive(fits);
        }
    };
    check();
    username.connect_changed({
        let check = check.clone();
        move |_| check()
    });
    password.connect_changed({
        let check = check.clone();
        move |_| check()
    });
    repeated.connect_changed(move |_| check());

    let (answered, answer) = tokio::sync::oneshot::channel::<Answer>();
    let answered = Rc::new(RefCell::new(Some(answered)));
    cancel.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    done.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        #[strong]
        answered,
        move |_| {
            let chosen: Vec<_> = folders
                .iter()
                .map(|folders| (folders.kind, folders.name.clone(), folders.chosen.borrow().clone()))
                .collect();
            let mut settings = with_folders(settings.clone(), &chosen);
            settings.name = Some(text_of(&name)).filter(|name| !name.is_empty());
            settings.on_network = on_network.is_active();
            settings.address = if settings.on_network { girens_core::local_server::network_address() } else { None };
            settings.tmdb_api_key = Some(text_of(&tmdb)).filter(|key| !key.is_empty());
            let administrator = setting_up.then(|| Administrator {
                username: text_of(&username),
                password: password.text().to_string(),
            });
            if let Some(answered) = answered.take() {
                let _ = answered.send(Answer { administrator, settings });
            }
            dialog.close();
        }
    ));
    // Closed another way: nobody answers any more.
    dialog.connect_closed(move |_| drop(answered.take()));
    dialog.present(Some(parent));
    answer.await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str, kind: &str, folders: &[&str]) -> Library {
        Library { name: name.into(), kind: kind.into(), folders: folders.iter().map(|f| (*f).to_owned()).collect() }
    }

    #[test]
    fn folders_become_libraries_and_the_rest_stays() {
        let before = Settings {
            libraries: vec![
                library("My films", "MOVIE", &["/old"]),
                library("Series", "SHOW", &["/series"]),
                library("Podcasts", "PODCAST", &[]),
            ],
            ..Settings::default()
        };
        let chosen = [
            ("MOVIE", "Films".to_owned(), vec!["/films".to_owned(), "/more".to_owned()]),
            ("SHOW", "Series".to_owned(), Vec::new()),
            ("MUSIC", "Music".to_owned(), vec!["/music".to_owned()]),
            ("BOOK", "Books".to_owned(), Vec::new()),
        ];
        let after = with_folders(before, &chosen);
        assert_eq!(
            after.libraries,
            [
                library("My films", "MOVIE", &["/films", "/more"]),
                library("Podcasts", "PODCAST", &[]),
                library("Music", "MUSIC", &["/music"]),
            ]
        );
    }
}
