//! The pages of the preferences that an Ister server fills: the languages
//! of the account, and the server itself with, for who runs it, its
//! libraries, its people and its work.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use girens_core::helper::Standing;
use girens_ister::IsterServer;
use gtk::glib;

use crate::i18n::gettext;
use crate::runtime;

/// The pages there are for the connected server.
pub fn pages() -> Vec<adw::PreferencesPage> {
    match super::ister::server() {
        Some(server) => {
            let mut pages = vec![languages_page(server.clone()), server_page(server.clone())];
            if super::ister::has_diagnostics() {
                pages.push(super::diagnostics::page(server));
            }
            pages
        }
        None => Vec::new(),
    }
}

/// `en, nl` as the list it stands for.
fn codes(text: &str) -> Vec<String> {
    text.split([',', ' ', ';'])
        .map(|code| code.trim().to_lowercase())
        .filter(|code| !code.is_empty())
        .collect()
}

fn languages_page(server: IsterServer) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("languages")
        .title(gettext("Languages"))
        .icon_name("preferences-desktop-locale-symbolic")
        .build();
    let sound = adw::PreferencesGroup::builder()
        .title(gettext("Sound"))
        .description(gettext(
            "The languages to hear, the most wanted first, as codes: “en, nl”.",
        ))
        .build();
    let hear = adw::EntryRow::builder()
        .title(gettext("Languages"))
        .show_apply_button(true)
        .build();
    sound.add(&hear);
    let subtitles = adw::PreferencesGroup::builder()
        .title(gettext("Subtitles"))
        .description(gettext(
            "The languages to read, the most wanted first. Without any, subtitles do not come up by themselves.",
        ))
        .build();
    let read = adw::EntryRow::builder()
        .title(gettext("Languages"))
        .show_apply_button(true)
        .build();
    let not_spoken = adw::SwitchRow::builder()
        .title(gettext("Not in the language that is spoken"))
        .subtitle(gettext("No subtitles when the sound is in a language you read."))
        .build();
    subtitles.add(&read);
    subtitles.add(&not_spoken);
    page.add(&sound);
    page.add(&subtitles);
    for group in [&sound, &subtitles] {
        group.set_sensitive(false);
    }

    // Saves what the rows say; what is not shown here stays as it is.
    let save = std::rc::Rc::new(glib::clone!(
        #[weak]
        hear,
        #[weak]
        read,
        #[weak]
        not_spoken,
        #[strong]
        server,
        move || {
            let server = server.clone();
            let (audio, text) = (codes(&hear.text()), codes(&read.text()));
            let hide = not_spoken.is_active();
            glib::spawn_future_local(async move {
                let saved = runtime::run(async move {
                    let mut kept = server.account_settings().await?;
                    kept.preferred_audio_languages = audio;
                    kept.preferred_subtitle_languages = text;
                    kept.hide_subtitles_matching_audio = hide;
                    server.set_account_settings(&kept).await
                })
                .await;
                if let Err(err) = saved {
                    crate::notify::failure(&crate::messages::could_not_save_settings(), &err);
                }
            });
        }
    ));

    glib::spawn_future_local(glib::clone!(
        #[weak]
        hear,
        #[weak]
        read,
        #[weak]
        not_spoken,
        #[weak]
        sound,
        #[weak]
        subtitles,
        async move {
            let settings = runtime::run(async move { server.account_settings().await }).await;
            let settings = match settings {
                Ok(settings) => settings,
                Err(err) => {
                    crate::notify::failure(&crate::messages::could_not_load_settings(), &err);
                    return;
                }
            };
            hear.set_text(&settings.preferred_audio_languages.join(", "));
            read.set_text(&settings.preferred_subtitle_languages.join(", "));
            not_spoken.set_active(settings.hide_subtitles_matching_audio);
            for group in [&sound, &subtitles] {
                group.set_sensitive(true);
            }
            // From here on a change is the user's.
            for row in [&hear, &read] {
                row.connect_apply(glib::clone!(
                    #[strong]
                    save,
                    move |_| save()
                ));
            }
            not_spoken.connect_active_notify(glib::clone!(
                #[strong]
                save,
                move |_| save()
            ));
        }
    ));
    page
}

/// The switch to go past intros without asking, which the server keeps
/// with the account; none for a server that keeps no settings there.
pub fn skip_intros_row() -> Option<adw::SwitchRow> {
    let server = super::ister::server()?;
    let skip = adw::SwitchRow::builder()
        .title(gettext("Skip intros"))
        .subtitle(gettext("Go past the intro of an episode without asking."))
        .sensitive(false)
        .build();
    let weak = skip.downgrade();
    glib::spawn_future_local(async move {
        let asked = {
            let server = server.clone();
            runtime::run(async move { server.account_settings().await }).await
        };
        let Some(skip) = weak.upgrade() else {
            return;
        };
        match asked {
            Ok(settings) => skip.set_active(settings.auto_skip_intro),
            Err(err) => {
                crate::notify::failure(&crate::messages::could_not_load_settings(), &err);
                return;
            }
        }
        skip.set_sensitive(true);
        // From here on a change is the user's; what is not shown here
        // stays as it is.
        skip.connect_active_notify(move |row| {
            let (server, on) = (server.clone(), row.is_active());
            glib::spawn_future_local(async move {
                let saved = runtime::run(async move {
                    let mut kept = server.account_settings().await?;
                    kept.auto_skip_intro = on;
                    server.set_account_settings(&kept).await
                })
                .await;
                if let Err(err) = saved {
                    crate::notify::failure(&crate::messages::could_not_save_settings(), &err);
                }
            });
        });
    });
    Some(skip)
}

/// A row that does something when it is clicked.
fn button_row(title: String, subtitle: String, run: impl Fn() + 'static) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .activatable(true)
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    row.connect_activated(move |_| run());
    row
}

/// Has the server do a piece of work, and says that it started.
fn start<F, Fut>(server: &IsterServer, told: String, work: F)
where
    F: FnOnce(IsterServer) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = girens_model::Result<()>> + Send + 'static,
{
    let server = server.clone();
    glib::spawn_future_local(async move {
        match runtime::run(work(server)).await {
            Ok(()) => crate::notify::message(&told),
            Err(err) => crate::notify::failure(&gettext("The server could not start that"), &err),
        }
    });
}

/// What a library holds, in words.
fn kind_name(kind: &str) -> String {
    match kind {
        "MOVIE" => gettext("Movies"),
        "SHOW" => gettext("Shows"),
        "MUSIC" => gettext("Music"),
        "BOOK" => gettext("Books"),
        "PODCAST" => gettext("Podcasts"),
        "COMIC" => gettext("Comics"),
        "PHOTO" => gettext("Photos"),
        other => other.to_lowercase(),
    }
}

fn server_page(server: IsterServer) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("server")
        .title(gettext("Server"))
        .icon_name("network-server-symbolic")
        .build();
    if girens_core::session::Session::current().can_help_transcode() {
        page.add(&helper_group());
    }
    if super::ister::is_admin() {
        if girens_core::local_server::is_address(server.api_url()) {
            page.add(&local_group());
        }
        add_admin(&page, &server);
        let computers = adw::PreferencesGroup::builder()
            .title(gettext("Computers That Help"))
            .description(gettext(
                "Computers that were added to transcode for this server. One that somebody else added waits here until you let it in.",
            ))
            .visible(false)
            .build();
        page.add(&computers);
        show_computers(&computers, &server, Rc::default());
    }

    // What the server is built on and gets its data from.
    let credits = adw::PreferencesGroup::builder()
        .title(gettext("Attributions"))
        .description(gettext("Where the server gets what it knows from."))
        .build();
    page.add(&credits);
    glib::spawn_future_local(glib::clone!(
        #[weak]
        credits,
        async move {
            let found = runtime::run(async move { server.attributions().await }).await;
            for one in found.unwrap_or_default() {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&one.name))
                    .subtitle(glib::markup_escape_text(&girens_core::util::detail_line([
                        one.notice.clone(),
                        one.license.clone(),
                    ])))
                    .subtitle_lines(3)
                    .build();
                if let Some(url) = one.url.clone() {
                    row.set_activatable(true);
                    row.add_suffix(&gtk::Image::from_icon_name("adw-external-link-symbolic"));
                    row.connect_activated(move |row| {
                        let window = row.root().and_downcast::<gtk::Window>();
                        gtk::UriLauncher::new(&url).launch(
                            window.as_ref(),
                            gtk::gio::Cancellable::NONE,
                            |_| {},
                        );
                    });
                }
                credits.add(&row);
            }
        }
    ));
    page
}

/// What to tell about where this computer stands with the server.
fn standing_text(standing: Standing) -> String {
    match standing {
        Standing::NotAdded => gettext("This computer converts video for the server while Girens is open"),
        Standing::Starting => gettext("Connecting to the server…"),
        Standing::Waiting => gettext("Waiting for an administrator of the server to let this computer in"),
        Standing::Ready => gettext("Ready: the server has nothing to convert right now"),
        Standing::Working => gettext("Converting video for the server"),
        Standing::Unreachable => gettext("The server does not answer; trying again"),
        Standing::Removed => gettext("This computer was removed from the server"),
    }
}

/// For a server that is not on this computer: lending it this computer's
/// processor to transcode with.
fn helper_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(gettext("This Computer")).build();
    let session = girens_core::session::Session::current();
    let standing = session.helper_standing();
    let help = adw::SwitchRow::builder()
        .title(gettext("Help the Server Transcode"))
        .subtitle(standing_text(standing))
        .subtitle_lines(2)
        .active(!matches!(standing, Standing::NotAdded | Standing::Removed))
        .build();
    group.add(&help);
    group.add(&background_row());

    // Set by the code below when it puts the switch back, so that doing so
    // is not taken for the user's wish.
    let ours = Rc::new(Cell::new(false));
    help.connect_active_notify(glib::clone!(
        #[strong]
        ours,
        move |help| {
            if ours.get() {
                return;
            }
            let wanted = help.is_active();
            let help = help.clone();
            let ours = ours.clone();
            help.set_sensitive(false);
            glib::spawn_future_local(async move {
                let session = girens_core::session::Session::current();
                let done = if wanted {
                    session.help_transcode().await
                } else {
                    session.stop_helping_transcode().await
                };
                if let Err(err) = done {
                    let text = if wanted {
                        gettext("This computer could not be added to the server")
                    } else {
                        gettext("This computer could not be removed from the server")
                    };
                    crate::notify::failure(&text, &err);
                    ours.set(true);
                    help.set_active(!wanted);
                    ours.set(false);
                }
                help.set_subtitle(&standing_text(session.helper_standing()));
                help.set_sensitive(true);
            });
        }
    ));
    // The standing changes by what happens at the server; it is looked at
    // for as long as the row is there.
    glib::timeout_add_seconds_local(
        2,
        glib::clone!(
            #[weak]
            help,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if help.is_mapped() && help.is_sensitive() {
                    let standing = girens_core::session::Session::current().helper_standing();
                    help.set_subtitle(&standing_text(standing));
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    group
}

/// Fills the group with the computers of the cluster, each with what the
/// administrator can do with it, and again after every change.
fn show_computers(group: &adw::PreferencesGroup, server: &IsterServer, shown: Rc<RefCell<Vec<adw::ActionRow>>>) {
    let (group, server) = (group.clone(), server.clone());
    glib::spawn_future_local(async move {
        let asked = server.clone();
        let computers = match runtime::run(async move { asked.computers().await }).await {
            Ok(computers) => computers,
            Err(err) => {
                log::warn!("Could not list the computers of the server: {err}");
                return;
            }
        };
        for row in shown.take() {
            group.remove(&row);
        }
        group.set_visible(!computers.is_empty());
        for computer in computers {
            let state = if !computer.approved {
                gettext("Waiting to be let in")
            } else if computer.connected {
                gettext("Connected")
            } else {
                gettext("Not connected")
            };
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&computer.name))
                .subtitle(glib::markup_escape_text(&girens_core::util::detail_line([
                    Some(state),
                    computer.added_by_name.clone(),
                    computer.platform.clone(),
                ])))
                .build();
            let again = {
                let (group, server, shown) = (group.clone(), server.clone(), shown.clone());
                move || show_computers(&group, &server, shown.clone())
            };
            if !computer.approved {
                let approve = gtk::Button::builder()
                    .label(gettext("Let In"))
                    .valign(gtk::Align::Center)
                    .css_classes(["suggested-action"])
                    .build();
                let (server, id, again) = (server.clone(), computer.id.clone(), again.clone());
                approve.connect_clicked(move |_| {
                    let (server, id, again) = (server.clone(), id.clone(), again.clone());
                    glib::spawn_future_local(async move {
                        match runtime::run(async move { server.approve_computer(&id).await }).await {
                            Ok(()) => again(),
                            Err(err) => crate::notify::failure(&gettext("The computer could not be let in"), &err),
                        }
                    });
                });
                row.add_suffix(&approve);
            }
            let remove = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .tooltip_text(gettext("Remove the Computer"))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let (server, id) = (server.clone(), computer.id.clone());
            remove.connect_clicked(move |_| {
                let (server, id, again) = (server.clone(), id.clone(), again.clone());
                glib::spawn_future_local(async move {
                    match runtime::run(async move { server.remove_computer(&id).await }).await {
                        Ok(()) => again(),
                        Err(err) => crate::notify::failure(&gettext("The computer could not be removed"), &err),
                    }
                });
            });
            row.add_suffix(&remove);
            group.add(&row);
            shown.borrow_mut().push(row);
        }
    });
}

/// For the server the app runs on this computer: what its administrator
/// chose when it was set up, to change.
fn local_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(gettext("This Computer"))
        .description(gettext("The server runs on this computer, for as long as Girens runs."))
        .build();
    let row = adw::ActionRow::builder()
        .title(gettext("Folders and Settings"))
        .subtitle(gettext("Where your media is, the name of the server and who can reach it"))
        .activatable(true)
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    row.connect_activated(|row| {
        let row = row.clone();
        glib::spawn_future_local(async move {
            let session = girens_core::session::Session::current();
            let settings = match session.local_server_settings().await {
                Ok(settings) => settings,
                Err(err) => {
                    crate::notify::failure(&gettext("The settings of the server could not be read"), &err);
                    return;
                }
            };
            let Some(answer) = super::local_server::ask(&row, Some(settings)).await else {
                return;
            };
            row.set_sensitive(false);
            match session.save_local_server_settings(answer.settings).await {
                Ok(()) => crate::notify::message(&gettext("The server runs with the new settings")),
                Err(err) => crate::notify::failure(&gettext("The server could not use those settings"), &err),
            }
            row.set_sensitive(true);
        });
    });
    group.add(&row);

    // Where the other devices of the house sign in, when they may.
    let address = adw::ActionRow::builder()
        .title(gettext("Address for Other Devices"))
        .subtitle_selectable(true)
        .css_classes(["property"])
        .visible(false)
        .build();
    group.add(&address);
    glib::spawn_future_local(glib::clone!(
        #[weak]
        address,
        async move {
            let session = girens_core::session::Session::current();
            let open = session
                .local_server_settings()
                .await
                .is_ok_and(|settings| settings.on_network);
            if let Some(url) = girens_core::local_server::network_address().filter(|_| open) {
                address.set_subtitle(&glib::markup_escape_text(&url));
                address.set_visible(true);
            }
        }
    ));
    group.add(&background_row());
    group
}

/// Whether closing the window leaves Girens, and what this computer does
/// for others, running.
fn background_row() -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(gettext("Keep Running in the Background"))
        .subtitle(gettext("Closing the window leaves this running; an icon in the system tray brings Girens back"))
        .build();
    gtk::gio::Settings::new(crate::config::APP_ID)
        .bind(crate::background::SETTING, &row, "active")
        .build();
    row
}

/// The groups for who runs the server.
fn add_admin(page: &adw::PreferencesPage, server: &IsterServer) {
    let libraries = adw::PreferencesGroup::builder()
        .title(gettext("Libraries"))
        .description(gettext(
            "A library everyone sees, or only the people it is opened to below.",
        ))
        .build();
    let people = adw::PreferencesGroup::builder()
        .title(gettext("People"))
        .build();
    let upkeep = adw::PreferencesGroup::builder()
        .title(gettext("Upkeep"))
        .build();
    let activity = adw::PreferencesGroup::builder()
        .title(gettext("Activity"))
        .build();
    let about = adw::PreferencesGroup::builder()
        .title(gettext("About This Server"))
        .build();
    let files = adw::PreferencesGroup::builder()
        .title(gettext("Files"))
        .build();
    for group in [&libraries, &people, &files, &upkeep, &activity, &about] {
        page.add(group);
    }

    let upload = adw::ActionRow::builder()
        .title(gettext("Upload Into a Library"))
        .subtitle(gettext("Send a show, an album or a folder full of them to the server."))
        .activatable(true)
        .build();
    upload.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    upload.connect_activated({
        let server = server.clone();
        move |row| super::diagnostics::push(row, &super::server_manage::upload_page(&server))
    });
    files.add(&upload);
    let folders = adw::ActionRow::builder()
        .title(gettext("Photo Folders"))
        .subtitle(gettext("Who the folders of the photo libraries belong to."))
        .activatable(true)
        .build();
    folders.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    folders.connect_activated({
        let server = server.clone();
        move |row| super::diagnostics::push(row, &super::server_manage::photo_folders_page(&server))
    });
    files.add(&folders);

    upkeep.add(&button_row(
        gettext("Scan All Libraries"),
        gettext("Look for files that were added, changed or removed."),
        glib::clone!(
            #[strong]
            server,
            move || start(&server, crate::messages::scan_was_started(), |server| async move {
                server.scan_libraries(None).await
            })
        ),
    ));
    upkeep.add(&button_row(
        gettext("Fetch Missing Details"),
        gettext("Ask again for descriptions and pictures that are not there."),
        glib::clone!(
            #[strong]
            server,
            move || start(&server, crate::messages::fetching_was_started(), |server| async move {
                server.fetch_missing_metadata(None).await
            })
        ),
    ));
    upkeep.add(&button_row(
        gettext("Rebuild the Search Index"),
        gettext("For when searching does not find what is there."),
        glib::clone!(
            #[strong]
            server,
            move || start(&server, crate::messages::rebuilding_was_started(), |server| async move {
                server.rebuild_search_index().await
            })
        ),
    ));

    upkeep.add(&button_row(
        gettext("Look for New Podcast Episodes"),
        gettext("Ask the feed of every podcast what is new, without waiting for the next round."),
        glib::clone!(
            #[strong]
            server,
            move || start(&server, crate::messages::looking_for_episodes(), |server| async move {
                server.refresh_podcasts().await
            })
        ),
    ));

    // Libraries and people: who sees what.
    glib::spawn_future_local(glib::clone!(
        #[weak]
        libraries,
        #[weak]
        people,
        #[strong]
        server,
        async move {
            let asked = {
                let server = server.clone();
                runtime::run(async move {
                    tokio::try_join!(server.admin_libraries(), server.users())
                })
                .await
            };
            let (all, users) = match asked {
                Ok(answer) => answer,
                Err(err) => {
                    crate::notify::failure(&gettext("Could not load the libraries"), &err);
                    return;
                }
            };
            for library in &all {
                let row = adw::SwitchRow::builder()
                    .title(glib::markup_escape_text(&library.name))
                    .subtitle(crate::messages::visible_everyone(
                        &[&kind_name(&library.kind)],
                    ))
                    .active(library.visible_to_all)
                    .build();
                let scan = gtk::Button::builder()
                    .icon_name("view-refresh-symbolic")
                    .tooltip_text(crate::messages::scan_library())
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                let id = library.id.clone();
                scan.connect_clicked(glib::clone!(
                    #[strong]
                    server,
                    move |_| {
                        let id = id.clone();
                        start(&server, crate::messages::scan_was_started(), move |server| async move {
                            server.scan_libraries(Some(&id)).await
                        })
                    }
                ));
                row.add_prefix(&scan);
                let id = library.id.clone();
                row.connect_active_notify(glib::clone!(
                    #[strong]
                    server,
                    move |row| {
                        let (server, id, visible) = (server.clone(), id.clone(), row.is_active());
                        glib::spawn_future_local(async move {
                            let saved = runtime::run(async move {
                                server.set_library_visible_to_all(&id, visible).await
                            })
                            .await;
                            if let Err(err) = saved {
                                crate::notify::failure(&crate::messages::could_not_save(), &err);
                            }
                        });
                    }
                ));
                libraries.add(&row);
            }
            for user in &users {
                let name = user
                    .name
                    .clone()
                    .or_else(|| user.email.clone())
                    .unwrap_or_else(|| user.id.clone());
                let row = adw::ExpanderRow::builder()
                    .title(glib::markup_escape_text(&name))
                    .subtitle(glib::markup_escape_text(&if user.is_admin {
                        crate::messages::runs_server_and_sees_everything()
                    } else {
                        user.email.clone().unwrap_or_default()
                    }))
                    .enable_expansion(!user.is_admin)
                    .build();
                row.add_prefix(&adw::Avatar::new(32, Some(&name), true));
                for library in &all {
                    let granted = user
                        .granted_libraries
                        .iter()
                        .any(|granted| granted.id == library.id);
                    let access = adw::SwitchRow::builder()
                        .title(glib::markup_escape_text(&library.name))
                        .active(granted || library.visible_to_all)
                        // What everyone sees is not opened one by one.
                        .sensitive(!library.visible_to_all)
                        .build();
                    let (who, id) = (user.id.clone(), library.id.clone());
                    access.connect_active_notify(glib::clone!(
                        #[strong]
                        server,
                        move |row| {
                            let (server, who, id, granted) =
                                (server.clone(), who.clone(), id.clone(), row.is_active());
                            glib::spawn_future_local(async move {
                                let saved = runtime::run(async move {
                                    server.set_user_library_access(&who, &id, granted).await
                                })
                                .await;
                                if let Err(err) = saved {
                                    crate::notify::failure(&crate::messages::could_not_save(), &err);
                                }
                            });
                        }
                    ));
                    row.add_row(&access);
                }
                people.add(&row);
            }
        }
    ));

    // What the server is doing, for as long as the page is there.
    let watching = glib::spawn_future_local(glib::clone!(
        #[weak]
        activity,
        #[strong]
        server,
        async move {
            let mut watch = runtime::run(async move { server.watch_activity().await }).await;
            let mut rows: Vec<adw::ActionRow> = Vec::new();
            loop {
                let (back, told) = runtime::run(async move {
                    let told = watch.next().await;
                    (watch, told)
                })
                .await;
                watch = back;
                let Some(told) = told else {
                    break;
                };
                for row in rows.drain(..) {
                    activity.remove(&row);
                }
                rows = match told {
                    Ok(found) => activity_rows(&found),
                    Err(err) => vec![property_row(crate::messages::not_known(), err.to_string())],
                };
                for row in &rows {
                    activity.add(row);
                }
            }
        }
    ));
    activity.connect_destroy(move |_| watching.abort());

    glib::spawn_future_local(glib::clone!(
        #[weak]
        about,
        #[strong]
        server,
        async move {
            let Ok(info) = runtime::run(async move { server.server_info().await }).await else {
                return;
            };
            let line = |title: String, subtitle: String| {
                adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&title))
                    .subtitle(glib::markup_escape_text(&subtitle))
                    .subtitle_selectable(true)
                    .css_classes(["property"])
                    .build()
            };
            about.add(&line(gettext("Name"), info.name.clone()));
            about.add(&line(crate::messages::address(), info.url.clone()));
            for node in &info.nodes {
                about.add(&line(
                    node.name.clone(),
                    girens_core::util::detail_line([
                        Some(node.url.clone()),
                        Some(node.version.clone()),
                    ]),
                ));
            }
        }
    ));
}

/// A line of something that is known, under what it is called.
fn property_row(title: String, subtitle: String) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(glib::markup_escape_text(&title))
        .subtitle(glib::markup_escape_text(&subtitle))
        .subtitle_lines(3)
        .css_classes(["property"])
        .build()
}

/// What the server is busy with, a line for each thing.
fn activity_rows(found: &girens_ister::admin::Activity) -> Vec<adw::ActionRow> {
    use girens_core::diagnostics as words;
    use girens_core::util::detail_line;

    let mut made = Vec::new();
    for node in &found.nodes {
        let busy = node.processing.as_ref().map_or(0, Vec::len);
        let about = node.node_info.as_ref().and_then(words::node_about);
        let row = property_row(
            node.node_name.clone(),
            detail_line([
                Some(crate::messages::in_hand_done_failed(&[
                    &busy.to_string(),
                    &node.processed_count.unwrap_or(0).to_string(),
                    &node.failed_count.unwrap_or(0).to_string(),
                ])),
                about.as_ref().map(|about| about.text.clone()),
            ]),
        );
        if let Some(about) = &about {
            super::diagnostics::mark(&row, about.tone);
        }
        made.push(row);
    }
    // The queues something waits in, each by its name.
    let waiting: Vec<_> = found.queue_stats.iter().filter(|queue| queue.depth > 0).collect();
    if waiting.is_empty() {
        made.push(property_row(crate::messages::waiting(), "0".to_owned()));
    }
    for queue in waiting {
        made.push(property_row(
            crate::messages::waiting(),
            detail_line([Some(queue.queue.clone()), Some(queue.depth.to_string())]),
        ));
    }
    for transcode in &found.transcodes {
        made.push(property_row(
            crate::messages::converting(),
            detail_line([
                transcode.title.clone(),
                Some(transcode.quality.clone()),
                words::transcode_progress(transcode),
                Some(transcode.node_name.clone()),
            ]),
        ));
    }
    for failure in found.recent_failures.iter().take(10) {
        made.push(property_row(
            crate::messages::failed(),
            detail_line([
                Some(failure.node_name.clone()),
                failure.event_type.clone(),
                failure.error_message.clone(),
            ]),
        ));
    }
    // How full the converters are and how the last conversions ended.
    for section in words::activity_report(found) {
        for line in section.lines.iter().take(5) {
            let row = property_row(
                section.title.clone(),
                detail_line([Some(line.title.clone()), Some(line.text.clone())]),
            );
            super::diagnostics::mark(&row, line.tone);
            made.push(row);
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_are_read_from_what_was_typed() {
        assert_eq!(codes("en, NL;de  fr"), ["en", "nl", "de", "fr"]);
        assert!(codes("  ").is_empty());
    }
}
