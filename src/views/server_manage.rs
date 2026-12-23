//! What who runs an Ister server does with its files from the
//! preferences: sending a folder into a library, saying who the folders
//! of the photos belong to, and having a directory checked.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use adw::prelude::*;
use girens_core::diagnostics::Tone;
use girens_core::upload as words;
use girens_ister::admin::{PhotoRoot, RootOwner, User};
use girens_ister::library_upload::{Directory, Entry, Plan, Preview};
use girens_ister::IsterServer;
use gtk::glib;

use super::diagnostics::{confirm, line_row, Sheet};
use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::runtime;

// ---- Who the folders of the photos belong to ----

fn user_name(user: &User) -> String {
    user.name
        .clone()
        .or_else(|| user.email.clone())
        .unwrap_or_else(|| user.id.clone())
}

fn photo_folder_row(sheet: &Sheet, server: &IsterServer, root: &PhotoRoot, users: &Rc<Vec<User>>) -> gtk::Widget {
    let title = if root.name.is_empty() {
        gettext("Photos in No Folder")
    } else {
        root.name.clone()
    };
    let about = girens_core::util::detail_line([
        Some(root.directory.library.name.clone()),
        Some(root.directory.name.clone()),
        Some(ngettext_f("{} photo", "{} photos", root.photo_count)),
    ]);
    // The folder of an album goes with the album.
    if let Some(album) = &root.album_name {
        return adw::ActionRow::builder()
            .title(glib::markup_escape_text(&title))
            .subtitle(glib::markup_escape_text(&girens_core::util::detail_line([
                Some(gettext_f("The folder of the album {}", &[album])),
                Some(about),
            ])))
            .build()
            .upcast();
    }
    let mut names = vec![gettext("Nobody"), gettext("Everybody")];
    names.extend(users.iter().map(user_name));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let chosen = match (&root.owner, root.visible_to_all) {
        (_, true) => 1,
        (Some(owner), _) => users
            .iter()
            .position(|user| user.id == owner.id)
            .map_or(0, |index| index + 2),
        (None, false) => 0,
    };
    let row = adw::ComboRow::builder()
        .title(glib::markup_escape_text(&title))
        .subtitle(glib::markup_escape_text(&about))
        .model(&gtk::StringList::new(&names))
        .selected(chosen as u32)
        .build();
    let (sheet, server, users, id) = (sheet.clone(), server.clone(), users.clone(), root.id.clone());
    let failed = gettext("Could not save that");
    row.connect_selected_notify(move |row| {
        let owner = match row.selected() {
            0 => RootOwner::Nobody,
            1 => RootOwner::Everybody,
            index => match users.get(index as usize - 2) {
                Some(user) => RootOwner::User(user.id.clone()),
                None => return,
            },
        };
        let (sheet, server, id, failed) = (sheet.clone(), server.clone(), id.clone(), failed.clone());
        glib::spawn_future_local(async move {
            let saved = {
                let server = server.clone();
                runtime::run(async move { server.set_photo_root_owner(&id, &owner).await }).await
            };
            if let Err(err) = saved {
                crate::notify::failure(&failed, &err);
                // The rows say again what the server has.
                list_photo_folders(&sheet, &server);
            }
        });
    });
    row.upcast()
}

fn list_photo_folders(sheet: &Sheet, server: &IsterServer) {
    let again = server.clone();
    sheet.load(
        |server| async move { tokio::try_join!(server.photo_roots(), server.users()) },
        server,
        move |sheet, (roots, users)| {
            let server = again;
            let users = Rc::new(users);
            let group = adw::PreferencesGroup::builder()
                .description(gettext(
                    "A folder belongs to one person, who then sees its photos as their own, to everybody, or to nobody: then only who runs the server sees it.",
                ))
                .build();
            if roots.is_empty() {
                group.set_title(&gettext("The Server Has No Photo Folders"));
            }
            for root in &roots {
                group.add(&photo_folder_row(sheet, &server, root, &users));
            }
            sheet.fill(vec![group]);
        },
    );
}

/// Who each folder at the top of a library of photos is for.
pub fn photo_folders_page(server: &IsterServer) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("Photo Folders"));
    list_photo_folders(&sheet, server);
    sheet.page
}

// ---- Checking a directory ----

/// The directories of the libraries, each to have checked for files that
/// are on record but no longer there.
pub fn check_page(server: &IsterServer) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("Check a Directory"));
    let again = server.clone();
    sheet.load(
        |server| async move { server.upload_directories(None).await },
        server,
        move |sheet, directories| {
            let server = again;
            let group = adw::PreferencesGroup::builder()
                .description(gettext(
                    "The server looks in the directory for files it has on record that are gone. What it finds comes under what the upkeep found.",
                ))
                .build();
            let started = gettext("Checking; what is found comes under what the upkeep found");
            let running = gettext("The directory is being checked already");
            let failed = gettext("The server could not start that");
            for directory in directories {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&directory.name))
                    .subtitle(glib::markup_escape_text(&girens_core::util::detail_line([
                        Some(directory.library_name.clone()),
                        directory.path.clone(),
                        directory.node_name.clone(),
                    ])))
                    .activatable(true)
                    .build();
                row.add_suffix(&gtk::Image::from_icon_name("system-search-symbolic"));
                let server = server.clone();
                let (started, running, failed) = (started.clone(), running.clone(), failed.clone());
                row.connect_activated(move |_| {
                    let (server, node, id) = (server.clone(), directory.node_url.clone(), directory.id.clone());
                    let (started, running, failed) = (started.clone(), running.clone(), failed.clone());
                    glib::spawn_future_local(async move {
                        let asked =
                            runtime::run(async move { server.check_missing_files(node.as_deref(), &id).await }).await;
                        match asked {
                            Ok(true) => crate::notify::message(&started),
                            Ok(false) => crate::notify::message(&running),
                            Err(err) => crate::notify::failure(&failed, &err),
                        }
                    });
                });
                group.add(&row);
                // `GIRENS_DEBUG_CHECK=<directory>` has that one checked.
                #[cfg(debug_assertions)]
                if std::env::var("GIRENS_DEBUG_CHECK").is_ok_and(|name| name == row.title()) {
                    glib::timeout_add_seconds_local_once(1, move || {
                        adw::prelude::ActionRowExt::activate(&row);
                    });
                }
            }
            sheet.fill(vec![group]);
        },
    );
    sheet.page
}

// ---- Sending files into a library ----

/// How an upload ended, or that it has not.
#[derive(Clone)]
enum Ended {
    No,
    Done,
    Stopped,
    Failed(String),
}

/// An upload that runs, or the last one that ran. It goes on when the
/// preferences are closed: the page finds it here again.
struct Running {
    /// What is sent, as the user named it.
    name: String,
    files: u32,
    bytes: u64,
    files_done: AtomicU32,
    bytes_done: AtomicU64,
    stop: AtomicBool,
    ended: std::sync::Mutex<Ended>,
}

impl Running {
    fn ended(&self) -> Ended {
        self.ended.lock().map(|ended| ended.clone()).unwrap_or(Ended::No)
    }
}

thread_local! {
    static UPLOAD: RefCell<Option<Arc<Running>>> = const { RefCell::new(None) };
}

fn running() -> Option<Arc<Running>> {
    UPLOAD.with_borrow(Clone::clone)
}

/// Sends the files of `plan` and says how it ended.
fn start_upload(
    server: &IsterServer,
    node: Option<String>,
    plan: Plan,
    paths: HashMap<String, PathBuf>,
    name: String,
    preview: &Preview,
) {
    let state = Arc::new(Running {
        name,
        files: preview.upload_files,
        bytes: preview.upload_bytes,
        files_done: AtomicU32::new(0),
        bytes_done: AtomicU64::new(0),
        stop: AtomicBool::new(false),
        ended: std::sync::Mutex::new(Ended::No),
    });
    UPLOAD.set(Some(state.clone()));
    let server = server.clone();
    let done_text = gettext("The upload is done; the server looks at the files now");
    let stopped_text = gettext("The upload was stopped");
    let failed_text = gettext("The upload failed");
    glib::spawn_future_local(async move {
        let sending = state.clone();
        let outcome: girens_model::Result<bool> = runtime::run(async move {
            let node = node.as_deref();
            let session = server.start_upload(node, &plan).await?;
            // What is there of earlier pieces counts as sent.
            let mut before = 0;
            for file in session.files.iter().filter(|file| file.open()) {
                let Some(path) = paths.get(&file.relative_path) else {
                    continue;
                };
                let state = sending.clone();
                let sent = server
                    .upload_file(node, &session.session_id, file, path, |sent| {
                        state.bytes_done.store(before + sent, Ordering::Relaxed);
                        !state.stop.load(Ordering::Relaxed)
                    })
                    .await;
                if let Err(err) = sent {
                    // Nothing goes on with it: the server may forget it.
                    let _ = server.abort_upload(node, &session.session_id).await;
                    return Err(err);
                }
                if sending.stop.load(Ordering::Relaxed) {
                    server.abort_upload(node, &session.session_id).await?;
                    return Ok(false);
                }
                before += file.size;
                sending.bytes_done.store(before, Ordering::Relaxed);
                sending.files_done.fetch_add(1, Ordering::Relaxed);
            }
            Ok(true)
        })
        .await;
        let ended = match outcome {
            Ok(true) => {
                crate::notify::message(&done_text);
                Ended::Done
            }
            Ok(false) => {
                crate::notify::message(&stopped_text);
                Ended::Stopped
            }
            Err(err) => {
                crate::notify::failure(&failed_text, &err);
                Ended::Failed(err.to_string())
            }
        };
        if let Ok(mut kept) = state.ended.lock() {
            *kept = ended;
        }
    });
}

/// What the page of the upload is made of and works with.
struct Upload {
    server: IsterServer,
    sheet: Sheet,
    directories: RefCell<Vec<Directory>>,
    /// The directory that is chosen, by its place in the list.
    chosen: RefCell<Option<usize>>,
    /// What was picked on this device, with where each file is.
    picked: RefCell<Vec<(Entry, PathBuf)>>,
    progress: adw::PreferencesGroup,
    progress_row: adw::ActionRow,
    bar: gtk::ProgressBar,
    stop: gtk::Button,
    place: adw::PreferencesGroup,
    what: adw::PreferencesGroup,
    picked_row: adw::ActionRow,
    name: adw::EntryRow,
    under: adw::EntryRow,
    without: adw::SwitchRow,
    overwrite: adw::SwitchRow,
    actions: adw::PreferencesGroup,
    preview_button: adw::ButtonRow,
    upload_button: adw::ButtonRow,
    /// The groups of the last preview.
    previewed: RefCell<Vec<adw::PreferencesGroup>>,
    /// The preview the upload button goes with.
    preview: RefCell<Option<(Plan, Preview)>>,
}

impl Upload {
    fn plan(&self) -> Option<(Option<String>, Plan)> {
        let directories = self.directories.borrow();
        let directory = directories.get((*self.chosen.borrow())?)?;
        let picked = self.picked.borrow();
        if picked.is_empty() {
            return None;
        }
        let filled = |text: glib::GString| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        Some((
            directory.node_url.clone(),
            Plan {
                directory_id: directory.id.clone(),
                target_parent: filled(self.under.text()),
                root_name: filled(self.name.text()).filter(|_| !self.without.is_active()),
                overwrite: self.overwrite.is_active(),
                entries: picked.iter().map(|(entry, _)| entry.clone()).collect(),
            },
        ))
    }

    /// What was shown of a preview no longer goes with what is asked.
    fn forget_preview(&self) {
        for group in self.previewed.take() {
            self.sheet.body.remove(&group);
        }
        self.preview.replace(None);
        self.upload_button.set_sensitive(false);
        self.preview_button.set_sensitive(self.plan().is_some() && !self.busy());
    }

    fn busy(&self) -> bool {
        running().is_some_and(|upload| matches!(upload.ended(), Ended::No))
    }

    /// Takes what the user picked on this device.
    fn pick(self: &Rc<Self>, paths: Vec<PathBuf>, folder: bool) {
        let Some(first) = paths.first().cloned() else {
            return;
        };
        let state = self.clone();
        let failed = gettext("Could not read what was chosen");
        glib::spawn_future_local(async move {
            let listing = paths.clone();
            let found = runtime::run(async move {
                tokio::task::spawn_blocking(move || {
                    let mut all = Vec::new();
                    for path in &listing {
                        all.extend(girens_ister::library_upload::entries_of(path)?);
                    }
                    Ok::<_, girens_model::Error>(all)
                })
                .await
                .map_err(|err| girens_model::Error::Server(err.to_string()))?
            })
            .await;
            let found = match found {
                Ok(found) => found,
                Err(err) => {
                    crate::notify::failure(&failed, &err);
                    return;
                }
            };
            let size: u64 = found.iter().map(|(entry, _)| entry.size).sum();
            let shown = if folder || paths.len() == 1 {
                first.display().to_string()
            } else {
                first.parent().map(|parent| parent.display().to_string()).unwrap_or_default()
            };
            state.picked_row.set_title(&glib::markup_escape_text(&shown));
            state.picked_row.set_subtitle(&glib::markup_escape_text(&format!(
                "{}, {}",
                ngettext_f("{} file", "{} files", found.len() as u32),
                girens_core::diagnostics::format_bytes(size as f64)
            )));
            // A folder keeps its name; one film is in a folder of its own.
            let name = match (folder, paths.len()) {
                (true, _) => first.file_name().map(|name| name.to_string_lossy().into_owned()),
                (false, 1) => first.file_stem().map(|name| name.to_string_lossy().into_owned()),
                _ => None,
            };
            state.name.set_text(&name.unwrap_or_default());
            state.picked.replace(found);
            state.forget_preview();
        });
    }

    fn ask_preview(self: &Rc<Self>) {
        let Some((node, plan)) = self.plan() else {
            return;
        };
        self.forget_preview();
        self.preview_button.set_sensitive(false);
        let state = self.clone();
        let failed = gettext("The server could not tell what it would do");
        glib::spawn_future_local(async move {
            let asked = {
                let (server, plan) = (state.server.clone(), plan.clone());
                runtime::run(async move { server.upload_preview(node.as_deref(), &plan).await }).await
            };
            state.preview_button.set_sensitive(true);
            let preview = match asked {
                Ok(preview) => preview,
                Err(err) => {
                    crate::notify::failure(&failed, &err);
                    return;
                }
            };
            state.show_preview(&preview);
            state.upload_button.set_sensitive(preview.upload_files > 0 && !state.busy());
            state.preview.replace(Some((plan, preview)));
        });
    }

    fn show_preview(&self, preview: &Preview) {
        /// As many files as are listed; the ones with a problem first.
        const MOST: usize = 200;
        let mut groups = Vec::new();
        let folders = adw::PreferencesGroup::builder()
            .title(gettext("What the Server Would Do"))
            .description(glib::markup_escape_text(&words::summary(preview)))
            .build();
        for root in &preview.roots {
            folders.add(&line_row(&words::root_line(root), false));
        }
        groups.push(folders);
        let mut lines: Vec<_> = preview.entries.iter().map(words::file_line).collect();
        let rank = |tone: Tone| match tone {
            Tone::Bad => 0,
            Tone::Warning => 1,
            _ => 2,
        };
        lines.sort_by_key(|line| rank(line.tone));
        let files = adw::PreferencesGroup::builder().title(gettext("Files")).build();
        if lines.len() > MOST {
            files.set_description(Some(&gettext_f(
                "The first {0} of {1}; what is left out comes first.",
                &[&MOST.to_string(), &lines.len().to_string()],
            )));
        }
        for line in lines.iter().take(MOST) {
            files.add(&line_row(line, false));
        }
        groups.push(files);
        for group in &groups {
            self.sheet.body.add(group);
        }
        self.previewed.replace(groups);
    }

    fn start(self: &Rc<Self>) {
        let Some((plan, preview)) = self.preview.take() else {
            return;
        };
        let directories = self.directories.borrow();
        let Some(directory) = directories.iter().find(|directory| directory.id == plan.directory_id) else {
            return;
        };
        let paths = self
            .picked
            .borrow()
            .iter()
            .map(|(entry, path)| (entry.relative_path.clone(), path.clone()))
            .collect();
        let name = plan
            .root_name
            .clone()
            .unwrap_or_else(|| self.picked_row.title().to_string());
        start_upload(&self.server, directory.node_url.clone(), plan, paths, name, &preview);
        self.forget_preview();
        self.refresh();
    }

    /// Shows how far the upload is, when there is one.
    fn refresh(&self) {
        let upload = running();
        self.progress.set_visible(upload.is_some());
        let busy = self.busy();
        for group in [&self.place, &self.what, &self.actions] {
            group.set_sensitive(!busy);
        }
        self.preview_button.set_sensitive(self.plan().is_some());
        let Some(upload) = upload else {
            return;
        };
        let (files, bytes) = (
            upload.files_done.load(Ordering::Relaxed),
            upload.bytes_done.load(Ordering::Relaxed),
        );
        self.progress_row.set_title(&glib::markup_escape_text(&upload.name));
        let progress = words::progress(files, upload.files, bytes.min(upload.bytes), upload.bytes);
        let ended = upload.ended();
        self.progress_row.set_subtitle(&glib::markup_escape_text(&match &ended {
            Ended::No => progress,
            Ended::Done => gettext("Done; the server looks at the files now"),
            Ended::Stopped => gettext("Stopped"),
            Ended::Failed(why) => gettext_f("Failed: {}", &[why]),
        }));
        self.bar.set_fraction(match ended {
            Ended::Done => 1.0,
            _ if upload.bytes == 0 => 0.0,
            _ => (bytes as f64 / upload.bytes as f64).min(1.0),
        });
        self.stop.set_visible(matches!(ended, Ended::No));
        self.stop.set_sensitive(!upload.stop.load(Ordering::Relaxed));
    }
}

/// The page that sends a folder or files into a library.
pub fn upload_page(server: &IsterServer) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("Upload Into a Library"));

    let progress = adw::PreferencesGroup::builder().title(gettext("Upload")).build();
    let progress_row = adw::ActionRow::builder().subtitle_lines(3).build();
    let bar = gtk::ProgressBar::builder()
        .valign(gtk::Align::Center)
        .width_request(120)
        .build();
    let stop = gtk::Button::builder()
        .label(gettext("Stop"))
        .valign(gtk::Align::Center)
        .css_classes(["destructive-action"])
        .build();
    progress_row.add_suffix(&bar);
    progress_row.add_suffix(&stop);
    progress.add(&progress_row);

    let place = adw::PreferencesGroup::builder()
        .title(gettext("Where It Goes"))
        .build();
    let what = adw::PreferencesGroup::builder()
        .title(gettext("What to Send"))
        .build();
    let picked_row = adw::ActionRow::builder()
        .title(gettext("Nothing chosen yet"))
        .subtitle_lines(2)
        .build();
    let choose_folder = gtk::Button::builder()
        .label(gettext("Folder…"))
        .valign(gtk::Align::Center)
        .build();
    let choose_files = gtk::Button::builder()
        .label(gettext("Files…"))
        .valign(gtk::Align::Center)
        .build();
    picked_row.add_suffix(&choose_folder);
    picked_row.add_suffix(&choose_files);
    let name = adw::EntryRow::builder().title(gettext("Name of the folder on the server")).build();
    let under = adw::EntryRow::builder()
        .title(gettext("Under this folder of the directory (optional)"))
        .build();
    let without = adw::SwitchRow::builder()
        .title(gettext("Without the folder itself"))
        .subtitle(gettext("What is in it lands right under the folder above: for a folder full of artists or shows."))
        .build();
    let overwrite = adw::SwitchRow::builder()
        .title(gettext("Replace files that are there"))
        .subtitle(gettext("Who is playing such a file at that moment sees it stop."))
        .build();
    what.add(&picked_row);
    for row in [&name, &under] {
        what.add(row);
    }
    what.add(&without);
    what.add(&overwrite);

    let actions = adw::PreferencesGroup::new();
    let preview_button = adw::ButtonRow::builder().title(gettext("Show What the Server Would Do")).build();
    let upload_button = adw::ButtonRow::builder()
        .title(gettext("Upload"))
        .sensitive(false)
        .build();
    upload_button.add_css_class("suggested-action");
    preview_button.set_sensitive(false);
    actions.add(&preview_button);
    actions.add(&upload_button);

    let state = Rc::new(Upload {
        server: server.clone(),
        sheet: sheet.clone(),
        directories: RefCell::default(),
        chosen: RefCell::new(None),
        picked: RefCell::default(),
        progress,
        progress_row,
        bar,
        stop,
        place,
        what,
        picked_row,
        name,
        under,
        without,
        overwrite,
        actions,
        preview_button,
        upload_button,
        previewed: RefCell::default(),
        preview: RefCell::new(None),
    });
    // Anything that changes what is asked makes the preview stale. What
    // the page is made of only knows the state for as long as it lives.
    for row in [&state.name, &state.under] {
        let weak = Rc::downgrade(&state);
        row.connect_changed(move |_| {
            if let Some(state) = weak.upgrade() {
                state.forget_preview();
            }
        });
    }
    for row in [&state.without, &state.overwrite] {
        let weak = Rc::downgrade(&state);
        row.connect_active_notify(move |row| {
            let Some(state) = weak.upgrade() else {
                return;
            };
            if row == &state.without {
                state.name.set_sensitive(!row.is_active());
            }
            state.forget_preview();
        });
    }
    {
        let weak = Rc::downgrade(&state);
        choose_folder.connect_clicked(move |button| {
            let window = button.root().and_downcast::<gtk::Window>();
            let chooser = gtk::FileDialog::builder().title(gettext("Folder to Send")).modal(true).build();
            let weak = weak.clone();
            chooser.select_folder(window.as_ref(), gtk::gio::Cancellable::NONE, move |chosen| {
                if let (Some(state), Some(path)) = (weak.upgrade(), chosen.ok().and_then(|folder| folder.path())) {
                    state.pick(vec![path], true);
                }
            });
        });
    }
    {
        let weak = Rc::downgrade(&state);
        choose_files.connect_clicked(move |button| {
            let window = button.root().and_downcast::<gtk::Window>();
            let chooser = gtk::FileDialog::builder().title(gettext("Files to Send")).modal(true).build();
            let weak = weak.clone();
            chooser.open_multiple(window.as_ref(), gtk::gio::Cancellable::NONE, move |chosen| {
                let (Some(state), Ok(files)) = (weak.upgrade(), chosen) else {
                    return;
                };
                let paths: Vec<PathBuf> = files
                    .iter::<gtk::gio::File>()
                    .filter_map(|file| file.ok()?.path())
                    .collect();
                state.pick(paths, false);
            });
        });
    }
    {
        let weak = Rc::downgrade(&state);
        state.preview_button.connect_activated(move |_| {
            if let Some(state) = weak.upgrade() {
                state.ask_preview();
            }
        });
    }
    {
        let weak = Rc::downgrade(&state);
        state.upload_button.connect_activated(move |_| {
            if let Some(state) = weak.upgrade() {
                state.start();
            }
        });
    }
    {
        let weak = Rc::downgrade(&state);
        state.stop.connect_clicked(move |button| {
            let weak = weak.clone();
            confirm(
                button,
                &gettext("Stop the Upload?"),
                &gettext("The files that are complete stay. What was sent of the others is thrown away."),
                &gettext("_Stop"),
                move || {
                    if let Some(upload) = running() {
                        upload.stop.store(true, Ordering::Relaxed);
                    }
                    if let Some(state) = weak.upgrade() {
                        state.refresh();
                    }
                },
            );
        });
    }
    // How far the upload is, for as long as the page is there: what
    // follows it keeps the state, and lets go once the page left the
    // window it was in.
    {
        let state = state.clone();
        let mut shown = false;
        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            if state.sheet.page.root().is_some() {
                shown = true;
            } else if shown {
                return glib::ControlFlow::Break;
            }
            state.refresh();
            glib::ControlFlow::Continue
        });
    }

    let filling = state.clone();
    sheet.load(
        |server| async move { server.upload_directories(None).await },
        server,
        move |sheet, directories| {
            let state = filling;
            // Photos come in through the applications of their owners.
            let directories: Vec<Directory> = directories
                .into_iter()
                .filter(|directory| directory.library_type != "PHOTO")
                .collect();
            let mut group: Option<gtk::CheckButton> = None;
            for (index, directory) in directories.iter().enumerate() {
                let check = gtk::CheckButton::builder().valign(gtk::Align::Center).build();
                match &group {
                    Some(first) => check.set_group(Some(first)),
                    None => group = Some(check.clone()),
                }
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&directory.name))
                    .subtitle(glib::markup_escape_text(&words::directory_about(directory)))
                    .activatable_widget(&check)
                    // The server cannot write everywhere.
                    .sensitive(directory.writable)
                    .build();
                row.add_prefix(&check);
                check.connect_toggled({
                    let weak = Rc::downgrade(&state);
                    move |check| {
                        let Some(state) = weak.upgrade() else {
                            return;
                        };
                        if check.is_active() {
                            state.chosen.replace(Some(index));
                            state.forget_preview();
                        }
                    }
                });
                state.place.add(&row);
                #[cfg(debug_assertions)]
                if debug_wanted().is_some_and(|(name, ..)| name == directory.name) {
                    check.set_active(true);
                }
            }
            #[cfg(debug_assertions)]
            debug_drive(&state);
            if directories.is_empty() {
                state.place.set_description(Some(&gettext("The server has no directory to send files to.")));
            }
            state.directories.replace(directories);
            sheet.fill(vec![
                state.progress.clone(),
                state.place.clone(),
                state.what.clone(),
                state.actions.clone(),
            ]);
            state.refresh();
        },
    );
    sheet.page
}

/// `GIRENS_DEBUG_UPLOAD="<directory>|<path>|preview"` or `…|upload`:
/// what the page of the upload is to do by itself, to look at it.
#[cfg(debug_assertions)]
fn debug_wanted() -> Option<(String, PathBuf, bool)> {
    let wanted = std::env::var("GIRENS_DEBUG_UPLOAD").ok()?;
    let mut parts = wanted.split('|');
    Some((
        parts.next()?.to_owned(),
        PathBuf::from(parts.next()?),
        parts.next() == Some("upload"),
    ))
}

#[cfg(debug_assertions)]
fn debug_drive(state: &Rc<Upload>) {
    let Some((_, path, upload)) = debug_wanted() else {
        return;
    };
    let folder = path.is_dir();
    state.pick(vec![path], folder);
    let state = state.clone();
    glib::spawn_future_local(async move {
        glib::timeout_future_seconds(2).await;
        state.ask_preview();
        // What follows is under the fold of a picture otherwise.
        state.place.set_visible(false);
        if upload {
            glib::timeout_future_seconds(2).await;
            state.start();
        }
    });
}
