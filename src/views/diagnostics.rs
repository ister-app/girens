//! Finding out what went wrong on an Ister server, for who runs it: a
//! page of the preferences with, behind each of its rows, what the
//! server tells about one thing.

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use adw::prelude::*;
use girens_core::diagnostics::{self as words, Line, Section, Tone};
use girens_ister::diagnostics::{ConsistencyCheck, DeadLetter, DeadLetterFilter, Diagnose};
use girens_ister::IsterServer;
use girens_model::ItemId;
use gtk::glib;

use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::runtime;

/// Shows on a row how its line is meant.
pub fn mark(row: &adw::ActionRow, tone: Tone) {
    let (icon, class) = match tone {
        Tone::Plain => return,
        Tone::Good => ("object-select-symbolic", "success"),
        Tone::Warning => ("dialog-warning-symbolic", "warning"),
        Tone::Bad => ("dialog-error-symbolic", "error"),
    };
    let image = gtk::Image::from_icon_name(icon);
    image.add_css_class(class);
    row.add_suffix(&image);
}

pub(super) fn line_row(line: &Line, opening: bool) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(glib::markup_escape_text(&line.title))
        .subtitle(glib::markup_escape_text(&line.text))
        .subtitle_selectable(true)
        .build();
    // What a report opens with is a sentence; the rest is a name with
    // what is known under it.
    if !opening {
        row.add_css_class("property");
    }
    mark(&row, line.tone);
    row
}

fn groups(sections: &[Section]) -> Vec<adw::PreferencesGroup> {
    sections
        .iter()
        .map(|section| {
            let group = adw::PreferencesGroup::builder()
                .title(glib::markup_escape_text(&section.title))
                .build();
            for line in &section.lines {
                group.add(&line_row(line, section.title.is_empty()));
            }
            group
        })
        .collect()
}

/// A page behind a row: a header bar over groups that are filled once
/// the server answered.
#[derive(Clone)]
pub(super) struct Sheet {
    pub(super) page: adw::NavigationPage,
    stack: gtk::Stack,
    pub(super) body: adw::PreferencesPage,
    failed: adw::StatusPage,
    shown: Rc<RefCell<Vec<adw::PreferencesGroup>>>,
}

impl Sheet {
    pub(super) fn new(title: &str) -> Self {
        let body = adw::PreferencesPage::new();
        let failed = adw::StatusPage::builder()
            .icon_name("dialog-error-symbolic")
            .title(gettext("The Server Did Not Answer That"))
            .css_classes(["compact"])
            .build();
        let stack = gtk::Stack::new();
        let waiting = adw::Spinner::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .width_request(32)
            .height_request(32)
            .build();
        stack.add_named(&waiting, Some("waiting"));
        stack.add_named(&body, Some("body"));
        stack.add_named(&failed, Some("failed"));
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&stack));
        let page = adw::NavigationPage::builder().title(title).child(&view).build();
        Self {
            page,
            stack,
            body,
            failed,
            shown: Rc::default(),
        }
    }

    /// Shows these groups instead of what was there.
    pub(super) fn fill(&self, groups: Vec<adw::PreferencesGroup>) {
        for group in self.shown.take() {
            self.body.remove(&group);
        }
        for group in &groups {
            self.body.add(group);
        }
        self.shown.replace(groups);
        self.stack.set_visible_child_name("body");
    }

    pub(super) fn wait(&self) {
        self.stack.set_visible_child_name("waiting");
    }

    pub(super) fn fail(&self, err: &girens_model::Error) {
        self.failed.set_description(Some(&glib::markup_escape_text(&err.to_string())));
        self.stack.set_visible_child_name("failed");
    }

    /// Asks the server and shows what `show` makes of the answer.
    pub(super) fn load<T, Fut>(&self, ask: impl FnOnce(IsterServer) -> Fut, server: &IsterServer, show: impl FnOnce(&Sheet, T) + 'static)
    where
        T: Send + 'static,
        Fut: Future<Output = girens_model::Result<T>> + Send + 'static,
    {
        self.wait();
        let asking = ask(server.clone());
        let sheet = self.clone();
        glib::spawn_future_local(async move {
            match runtime::run(asking).await {
                Ok(answer) => show(&sheet, answer),
                Err(err) => sheet.fail(&err),
            }
        });
    }
}

/// Goes on to `page`, in the preferences or in a dialog of its own.
pub(super) fn push(from: &impl IsA<gtk::Widget>, page: &adw::NavigationPage) {
    let view = from
        .ancestor(adw::NavigationView::static_type())
        .and_downcast::<adw::NavigationView>();
    if let Some(view) = view {
        view.push(page);
    }
}

/// A row that goes on to another page.
pub(super) fn onward_row(title: &str, subtitle: &str, go: impl Fn(&adw::ActionRow) + 'static) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(glib::markup_escape_text(title))
        .subtitle(glib::markup_escape_text(subtitle))
        .activatable(true)
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    row.connect_activated(go);
    row
}

pub(super) fn button_row(title: &str, run: impl Fn(&adw::ButtonRow) + 'static) -> adw::ButtonRow {
    let row = adw::ButtonRow::builder().title(title).build();
    row.connect_activated(run);
    row
}

/// Asks whether to go on with something that cannot be taken back.
pub(super) fn confirm(from: &impl IsA<gtk::Widget>, heading: &str, body: &str, go_on: &str, run: impl Fn() + 'static) {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_responses(&[("cancel", &gettext("_Cancel")), ("go", go_on)]);
    dialog.set_response_appearance("go", adw::ResponseAppearance::Destructive);
    dialog.connect_response(Some("go"), move |_, _| run());
    dialog.present(Some(from));
}

// ---- Work that kept failing ----

#[derive(Clone, Copy, PartialEq)]
enum With {
    Retry,
    Discard,
}

/// Has the server try the selected work again or throw it away, and
/// lists what is left.
fn settle(sheet: &Sheet, server: &IsterServer, with: With, filter: DeadLetterFilter) {
    let (sheet, server) = (sheet.clone(), server.clone());
    let failed = gettext("The server could not do that");
    glib::spawn_future_local(async move {
        let done = {
            let server = server.clone();
            runtime::run(async move {
                match with {
                    With::Retry => server.replay_dead_letters(&filter).await,
                    With::Discard => server.discard_dead_letters(&filter).await,
                }
            })
            .await
        };
        match done {
            Ok(count) => crate::notify::message(&match with {
                With::Retry => ngettext_f("{} is tried again", "{} are tried again", count),
                With::Discard => ngettext_f("{} was thrown away", "{} were thrown away", count),
            }),
            Err(err) => crate::notify::failure(&failed, &err),
        }
        list_failed_work(&sheet, &server);
    });
}

/// A long text of the server, to read and to copy.
fn long_text_row(title: &str, text: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(glib::markup_escape_text(text))
        .subtitle_lines(6)
        .css_classes(["property", "monospace"])
        .build();
    let copy = gtk::Button::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text(gettext("Copy"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let text = text.to_owned();
    copy.connect_clicked(move |button| button.clipboard().set_text(&text));
    row.add_suffix(&copy);
    row
}

fn failed_work_row(sheet: &Sheet, server: &IsterServer, letter: &DeadLetter) -> adw::ExpanderRow {
    let kind = letter.event_type.clone().unwrap_or_else(|| gettext("Unknown work"));
    let row = adw::ExpanderRow::builder()
        .title(glib::markup_escape_text(&kind))
        .subtitle(glib::markup_escape_text(&girens_core::util::detail_line([
            letter.error_message.clone(),
            letter.occurred_at.as_deref().map(words::ago),
        ])))
        .subtitle_lines(3)
        .build();
    if let Some(queue) = &letter.queue {
        row.add_row(&line_row(&Line::new(gettext("Failed in"), queue.clone()), false));
    }
    if let Some(payload) = &letter.payload {
        row.add_row(&long_text_row(&gettext("What it was about"), payload));
    }
    if let Some(trace) = &letter.stack_trace {
        row.add_row(&long_text_row(&gettext("Where it failed"), trace));
    }
    let one = DeadLetterFilter {
        ids: Some(vec![letter.id.clone()]),
        ..Default::default()
    };
    row.add_row(&button_row(&gettext("Try Again"), {
        let (sheet, server, one) = (sheet.clone(), server.clone(), one.clone());
        move |_| settle(&sheet, &server, With::Retry, one.clone())
    }));
    if let Some(kind) = letter.event_type.clone() {
        let all = DeadLetterFilter {
            event_type: Some(kind.clone()),
            ..Default::default()
        };
        row.add_row(&button_row(&gettext_f("Try All of {} Again", &[&kind]), {
            let (sheet, server) = (sheet.clone(), server.clone());
            move |_| settle(&sheet, &server, With::Retry, all.clone())
        }));
    }
    let discard = button_row(&gettext("Throw Away…"), {
        let (sheet, server) = (sheet.clone(), server.clone());
        move |row| {
            let (sheet, server, one) = (sheet.clone(), server.clone(), one.clone());
            confirm(
                row,
                &gettext("Throw This Work Away?"),
                &gettext("The server will not try it again. This cannot be undone."),
                &gettext("_Throw Away"),
                move || settle(&sheet, &server, With::Discard, one.clone()),
            );
        }
    });
    discard.add_css_class("destructive-action");
    row.add_row(&discard);
    row
}

fn list_failed_work(sheet: &Sheet, server: &IsterServer) {
    let again = server.clone();
    sheet.load(
        |server| async move { server.dead_letters(500).await },
        server,
        move |sheet, letters: Vec<DeadLetter>| {
            let server = again;
            let group = adw::PreferencesGroup::builder()
                .title(ngettext_f(
                    "{} Piece of Work Failed",
                    "{} Pieces of Work Failed",
                    letters.len() as u32,
                ))
                .description(gettext(
                    "Work the server gave up on after trying a few times, the oldest first. Try it again when what made it fail is solved.",
                ))
                .build();
            if letters.is_empty() {
                group.set_title(&gettext("Nothing Failed"));
                sheet.fill(vec![group]);
                return;
            }
            for letter in &letters {
                group.add(&failed_work_row(sheet, &server, letter));
            }
            let all = adw::PreferencesGroup::new();
            all.add(&button_row(&gettext("Try Everything Again"), {
                let (sheet, server) = (sheet.clone(), server.clone());
                move |row| {
                    let (sheet, server) = (sheet.clone(), server.clone());
                    confirm(
                        row,
                        &gettext("Try Everything Again?"),
                        &gettext("All the work that failed goes back to where it failed. What fails again comes back here."),
                        &gettext("_Try Again"),
                        move || settle(&sheet, &server, With::Retry, DeadLetterFilter::default()),
                    );
                }
            }));
            let discard = button_row(&gettext("Throw Everything Away…"), {
                let (sheet, server) = (sheet.clone(), server.clone());
                move |row| {
                    let (sheet, server) = (sheet.clone(), server.clone());
                    confirm(
                        row,
                        &gettext("Throw Everything Away?"),
                        &gettext("The server will not try any of this work again. This cannot be undone."),
                        &gettext("_Throw Away"),
                        move || settle(&sheet, &server, With::Discard, DeadLetterFilter::default()),
                    );
                }
            });
            discard.add_css_class("destructive-action");
            all.add(&discard);
            sheet.fill(vec![group, all]);
        },
    );
}

fn failed_work_page(server: &IsterServer) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("Failed Work"));
    list_failed_work(&sheet, server);
    sheet.page
}

// ---- What is incomplete in the libraries ----

/// Has the server do again what it does for something new, for these
/// findings of one kind.
fn redo(server: &IsterServer, event: &'static str, ids: Vec<String>) {
    let server = server.clone();
    let failed = gettext("The server could not start that");
    glib::spawn_future_local(async move {
        match runtime::run(async move { server.republish(event, &ids).await }).await {
            Ok(done) => crate::notify::message(&ngettext_f(
                "Started again for {} item",
                "Started again for {} items",
                done.published,
            )),
            Err(err) => crate::notify::failure(&failed, &err),
        }
    });
}

fn list_findings(sheet: &Sheet, server: &IsterServer, check: ConsistencyCheck, library: Option<String>, chooser: &adw::PreferencesGroup) {
    let again = server.clone();
    let chooser = chooser.clone();
    sheet.load(
        move |server| async move { server.consistency_report(check, library.as_deref(), 200).await },
        server,
        move |sheet, report| {
            let server = again;
            let (_, description) = words::check_texts(check);
            let group = adw::PreferencesGroup::builder()
                .title(if report.total as usize > report.items.len() {
                    gettext_f(
                        "{0} Found, the First {1} Shown",
                        &[&report.total.to_string(), &report.items.len().to_string()],
                    )
                } else {
                    ngettext_f("{} Found", "{} Found", report.total)
                })
                .description(description)
                .build();
            for item in &report.items {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(
                        item.title.as_deref().unwrap_or(item.id.as_str()),
                    ))
                    .subtitle(glib::markup_escape_text(&girens_core::util::detail_line([
                        Some(words::kind_name(&item.kind)),
                        item.detail.clone(),
                    ])))
                    .subtitle_lines(3)
                    .subtitle_selectable(true)
                    .build();
                if let Some(event) = item.event() {
                    let again = gtk::Button::builder()
                        .icon_name("view-refresh-symbolic")
                        .tooltip_text(gettext("Have the server try this one again"))
                        .valign(gtk::Align::Center)
                        .css_classes(["flat"])
                        .build();
                    let (server, id) = (server.clone(), item.id.clone());
                    again.connect_clicked(move |_| redo(&server, event, vec![id.clone()]));
                    row.add_suffix(&again);
                }
                group.add(&row);
            }
            let mut groups = vec![chooser.clone(), group];
            // Everything shown at once, each kind with what is done for it.
            let mut by_event: Vec<(&'static str, Vec<String>)> = Vec::new();
            for item in &report.items {
                let Some(event) = item.event() else {
                    continue;
                };
                match by_event.iter_mut().find(|(of, _)| *of == event) {
                    Some((_, ids)) => ids.push(item.id.clone()),
                    None => by_event.push((event, vec![item.id.clone()])),
                }
            }
            if !by_event.is_empty() && check != ConsistencyCheck::DuplicateTmdbIds {
                let all = adw::PreferencesGroup::new();
                all.add(&button_row(&gettext("Have the Server Try All of These Again"), move |_| {
                    for (event, ids) in &by_event {
                        redo(&server, event, ids.clone());
                    }
                }));
                groups.push(all);
            }
            sheet.fill(groups);
        },
    );
}

fn findings_page(server: &IsterServer, check: ConsistencyCheck) -> adw::NavigationPage {
    let (title, _) = words::check_texts(check);
    let sheet = Sheet::new(&title);
    // In which library to look; filled once the libraries are known.
    let chooser = adw::PreferencesGroup::new();
    let libraries = adw::ComboRow::builder().title(gettext("Library")).build();
    chooser.add(&libraries);
    list_findings(&sheet, server, check, None, &chooser);
    let (sheet, server) = (sheet.clone(), server.clone());
    let all = gettext("All Libraries");
    let page = sheet.page.clone();
    glib::spawn_future_local(async move {
        let found = {
            let server = server.clone();
            runtime::run(async move { server.admin_libraries().await }).await
        };
        // Photos belong to who made them: the server does not look there.
        let found: Vec<_> = found
            .unwrap_or_default()
            .into_iter()
            .filter(|library| library.kind != "PHOTO")
            .collect();
        let mut names = vec![all];
        names.extend(found.iter().map(|library| library.name.clone()));
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        libraries.set_model(Some(&gtk::StringList::new(&names)));
        let chooser = chooser.clone();
        libraries.connect_selected_notify(move |row| {
            let library = (row.selected() as usize)
                .checked_sub(1)
                .and_then(|index| found.get(index))
                .map(|library| library.id.clone());
            list_findings(&sheet, &server, check, library, &chooser);
        });
    });
    page
}

// ---- Reports: upkeep, settings, the conversion of a file, a path ----

fn maintenance_page(server: &IsterServer) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("What the Upkeep Found"));
    let nothing = gettext("No Upkeep Job Ran Yet");
    sheet.load(
        |server| async move { server.maintenance().await },
        server,
        move |sheet, maintenance| {
            let mut made = groups(&words::maintenance_report(&maintenance));
            if made.is_empty() {
                made.push(adw::PreferencesGroup::builder().title(nothing).build());
            }
            sheet.fill(made);
        },
    );
    sheet.page
}

fn config_page(server: &IsterServer, node: Option<String>, name: &str) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext_f("Settings of {}", &[name]));
    let search_hint = gettext("Search settings");
    let description = gettext("What the node really runs with, and where each value comes from. Secrets are hidden.");
    sheet.load(
        move |server| async move { server.node_config(node.as_deref()).await },
        server,
        move |sheet, config| {
            let search = gtk::SearchEntry::builder().placeholder_text(search_hint).build();
            let finder = adw::PreferencesGroup::builder().description(description).build();
            finder.add(&search);
            let mut made = vec![finder];
            let mut rows: Vec<(String, adw::ActionRow)> = Vec::new();
            for section in words::config_report(&config) {
                let group = adw::PreferencesGroup::builder()
                    .title(glib::markup_escape_text(&section.title))
                    .build();
                for line in &section.lines {
                    let row = line_row(line, false);
                    group.add(&row);
                    rows.push((format!("{} {}", line.title, line.text).to_lowercase(), row));
                }
                made.push(group);
            }
            search.connect_search_changed(move |search| {
                let wanted = search.text().to_lowercase();
                for (text, row) in &rows {
                    row.set_visible(text.contains(wanted.as_str()));
                }
            });
            sheet.fill(made);
        },
    );
    sheet.page
}

fn transcode_page(server: &IsterServer, file: String) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("Conversion of the File"));
    sheet.load(
        move |server| async move { server.transcode_state(&file).await },
        server,
        |sheet, state| sheet.fill(groups(&words::transcode_report(&state))),
    );
    sheet.page
}

fn path_page(server: &IsterServer, about: Diagnose) -> adw::NavigationPage {
    let sheet = Sheet::new(&gettext("File on the Server"));
    let again = server.clone();
    sheet.load(
        move |server| async move { server.diagnose_path(&about).await },
        server,
        move |sheet, diagnosis| {
            let server = again;
            let mut made = groups(&words::path_report(&diagnosis));
            let file = diagnosis
                .rows
                .as_ref()
                .and_then(|rows| rows.media_file.as_ref())
                .map(|file| file.id.clone());
            let more = adw::PreferencesGroup::new();
            if let Some(file) = file {
                more.add(&onward_row(
                    &gettext("How Its Conversion Stands"),
                    &gettext("For when the file does not play, or plays slowly."),
                    {
                        let (server, file) = (server.clone(), file.clone());
                        move |row| push(row, &transcode_page(&server, file.clone()))
                    },
                ));
                more.add(&button_row(&gettext("Have the Server Look Into the File Again"), {
                    let server = server.clone();
                    move |_| redo(&server, "MEDIA_FILE_FOUND", vec![file.clone()])
                }));
            }
            if let Some(directory) = diagnosis.directory_id.clone() {
                let node = diagnosis.serving_node_url.clone();
                let started = gettext("Checking; what is found comes under what the upkeep found");
                let running = gettext("The directory is being checked already");
                let failed = gettext("The server could not start that");
                more.add(&button_row(&gettext("Check Its Directory for Files That Are Gone"), move |_| {
                    let (server, node, directory) = (server.clone(), node.clone(), directory.clone());
                    let (started, running, failed) = (started.clone(), running.clone(), failed.clone());
                    glib::spawn_future_local(async move {
                        let asked =
                            runtime::run(async move { server.check_missing_files(node.as_deref(), &directory).await })
                                .await;
                        match asked {
                            Ok(true) => crate::notify::message(&started),
                            Ok(false) => crate::notify::message(&running),
                            Err(err) => crate::notify::failure(&failed, &err),
                        }
                    });
                }));
            }
            made.push(more);
            sheet.fill(made);
        },
    );
    sheet.page
}

/// The page of the preferences all of this is reached from.
pub fn page(server: IsterServer) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("diagnostics")
        .title(gettext("Diagnostics"))
        .icon_name("dialog-question-symbolic")
        .build();

    let work = adw::PreferencesGroup::builder()
        .title(gettext("Work"))
        .build();
    let failed = onward_row(
        &gettext("Failed Work"),
        &gettext("What the server gave up on, to try again or throw away."),
        {
            let server = server.clone();
            move |row| push(row, &failed_work_page(&server))
        },
    );
    work.add(&failed);
    // How much waits there, as soon as the server told.
    {
        let (server, failed) = (server.clone(), failed.clone());
        glib::spawn_future_local(async move {
            let Ok(count) = runtime::run(async move { server.dead_letter_count().await }).await else {
                return;
            };
            if count > 0 {
                let badge = gtk::Label::builder()
                    .label(count.to_string())
                    .valign(gtk::Align::Center)
                    .css_classes(["numeric", "error", "heading"])
                    .build();
                failed.add_suffix(&badge);
            }
        });
    }
    work.add(&onward_row(
        &gettext("What the Upkeep Found"),
        &gettext("Files nothing refers to, files that are gone, and when the nightly jobs ran."),
        {
            let server = server.clone();
            move |row| push(row, &maintenance_page(&server))
        },
    ));
    work.add(&onward_row(
        &gettext("Check a Directory for Files That Are Gone"),
        &gettext("Without waiting for the nightly job; what is found comes under what the upkeep found."),
        {
            let server = server.clone();
            move |row| push(row, &super::server_manage::check_page(&server))
        },
    ));
    page.add(&work);

    let incomplete = adw::PreferencesGroup::builder()
        .title(gettext("Incomplete in the Libraries"))
        .build();
    for check in ConsistencyCheck::ALL {
        let (title, description) = words::check_texts(check);
        incomplete.add(&onward_row(&title, &description, {
            let server = server.clone();
            move |row| push(row, &findings_page(&server, check))
        }));
    }
    page.add(&incomplete);

    let file = adw::PreferencesGroup::builder()
        .title(gettext("A File"))
        .description(gettext(
            "Why a file is or is not in a library: type its path as the server sees it. For a file that is in a library, the menu of its film or episode has the same.",
        ))
        .build();
    let path = adw::EntryRow::builder()
        .title(gettext("Path on the server"))
        .show_apply_button(true)
        .build();
    path.connect_apply({
        let server = server.clone();
        move |row| {
            let typed = row.text().trim().to_owned();
            if !typed.is_empty() {
                push(row, &path_page(&server, Diagnose::Path(typed)));
            }
        }
    });
    file.add(&path);
    page.add(&file);

    let nodes = adw::PreferencesGroup::builder()
        .title(gettext("Settings of the Nodes"))
        .build();
    page.add(&nodes);
    let settings_of = gettext("The settings it runs with, and where they come from.");
    glib::spawn_future_local(async move {
        let info = {
            let server = server.clone();
            runtime::run(async move { server.server_info().await }).await
        };
        let Ok(info) = info else {
            return;
        };
        for node in info.nodes {
            let (server, name, url) = (server.clone(), node.name.clone(), node.url.clone());
            nodes.add(&onward_row(&node.name, &settings_of, move |row| {
                push(row, &config_page(&server, Some(url.clone()), &name))
            }));
        }
    });
    page
}

/// Shows what the server knows about the file of a film or an episode.
pub fn present_for_item(parent: &impl IsA<gtk::Widget>, item: ItemId) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let view = adw::NavigationView::new();
    let dialog = adw::Dialog::builder()
        .title(gettext("File on the Server"))
        .content_width(560)
        .content_height(640)
        .child(&view)
        .build();
    let sheet = Sheet::new(&gettext("File on the Server"));
    view.add(&sheet.page);
    let again = server.clone();
    sheet.load(
        move |server| async move { server.media_files(item).await },
        &server,
        move |sheet, files| {
            let server = again;
            match files.as_slice() {
                [] => sheet.fill(vec![adw::PreferencesGroup::builder()
                    .title(gettext("The Server Has No File for This"))
                    .build()]),
                // The one file there is: straight on to it.
                [only] => {
                    let page = path_page(&server, Diagnose::MediaFile(only.id.clone()));
                    if let Some(view) = sheet.page.parent().and_downcast::<adw::NavigationView>() {
                        view.replace(&[page]);
                    }
                }
                several => {
                    let group = adw::PreferencesGroup::builder()
                        .title(gettext("Files"))
                        .build();
                    for file in several {
                        let (server, id) = (server.clone(), file.id.clone());
                        group.add(&onward_row(&file.path, "", move |row| {
                            push(row, &path_page(&server, Diagnose::MediaFile(id.clone())))
                        }));
                    }
                    sheet.fill(vec![group]);
                }
            }
        },
    );
    dialog.present(Some(parent));
}

/// Shows one of the pages on its own, to look at it: `failed`, `upkeep`,
/// `check <n>`, `config`, `path <path>`, `file <id of a media file>`,
/// `upload`, `folders` or `directories`.
#[cfg(debug_assertions)]
pub fn debug_present(parent: &impl IsA<gtk::Widget>, what: &str) {
    let Some(server) = super::ister::server() else {
        return;
    };
    let (what, about) = what.split_once(' ').unwrap_or((what, ""));
    let page = match what {
        "failed" => failed_work_page(&server),
        "upkeep" => maintenance_page(&server),
        "check" => findings_page(&server, ConsistencyCheck::ALL[about.parse::<usize>().unwrap_or(0) % 4]),
        "config" => config_page(&server, None, "this node"),
        "path" => path_page(&server, Diagnose::Path(about.to_owned())),
        "file" => path_page(&server, Diagnose::MediaFile(about.to_owned())),
        "transcode" => transcode_page(&server, about.to_owned()),
        "upload" => super::server_manage::upload_page(&server),
        "folders" => super::server_manage::photo_folders_page(&server),
        "directories" => super::server_manage::check_page(&server),
        _ => return,
    };
    let view = adw::NavigationView::new();
    view.add(&page);
    adw::Dialog::builder()
        .content_width(640)
        .content_height(720)
        .child(&view)
        .build()
        .present(Some(parent));
}
