//! The pages of the preferences that an Ister server fills: the languages
//! of the account, and the server itself with, for who runs it, its
//! libraries, its people and its work.

use adw::prelude::*;
use girens_ister::IsterServer;
use gtk::glib;

use crate::i18n::{gettext, gettext_f};
use crate::runtime;

/// The pages there are for the connected server.
pub fn pages() -> Vec<adw::PreferencesPage> {
    match super::ister::server() {
        Some(server) => vec![languages_page(server.clone()), server_page(server)],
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
    let playing = adw::PreferencesGroup::builder()
        .title(gettext("Playback"))
        .build();
    let skip = adw::SwitchRow::builder()
        .title(gettext("Skip intros"))
        .subtitle(gettext("Go past the intro of an episode without asking."))
        .build();
    playing.add(&skip);
    page.add(&sound);
    page.add(&subtitles);
    page.add(&playing);
    for group in [&sound, &subtitles, &playing] {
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
        #[weak]
        skip,
        #[strong]
        server,
        move || {
            let server = server.clone();
            let (audio, text) = (codes(&hear.text()), codes(&read.text()));
            let (hide, skip) = (not_spoken.is_active(), skip.is_active());
            glib::spawn_future_local(async move {
                let saved = runtime::run(async move {
                    let mut kept = server.account_settings().await?;
                    kept.preferred_audio_languages = audio;
                    kept.preferred_subtitle_languages = text;
                    kept.hide_subtitles_matching_audio = hide;
                    kept.auto_skip_intro = skip;
                    server.set_account_settings(&kept).await
                })
                .await;
                if let Err(err) = saved {
                    crate::notify::failure(&gettext("Could not save the settings"), &err);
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
        skip,
        #[weak]
        sound,
        #[weak]
        subtitles,
        #[weak]
        playing,
        async move {
            let settings = runtime::run(async move { server.account_settings().await }).await;
            let settings = match settings {
                Ok(settings) => settings,
                Err(err) => {
                    crate::notify::failure(&gettext("Could not load the settings"), &err);
                    return;
                }
            };
            hear.set_text(&settings.preferred_audio_languages.join(", "));
            read.set_text(&settings.preferred_subtitle_languages.join(", "));
            not_spoken.set_active(settings.hide_subtitles_matching_audio);
            skip.set_active(settings.auto_skip_intro);
            for group in [&sound, &subtitles, &playing] {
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
            for row in [&not_spoken, &skip] {
                row.connect_active_notify(glib::clone!(
                    #[strong]
                    save,
                    move |_| save()
                ));
            }
        }
    ));
    page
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
    if super::ister::is_admin() {
        add_admin(&page, &server);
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
    for group in [&libraries, &people, &upkeep, &activity, &about] {
        page.add(group);
    }

    upkeep.add(&button_row(
        gettext("Scan All Libraries"),
        gettext("Look for files that were added, changed or removed."),
        glib::clone!(
            #[strong]
            server,
            move || start(&server, gettext("The scan was started"), |server| async move {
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
            move || start(&server, gettext("Fetching was started"), |server| async move {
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
            move || start(&server, gettext("Rebuilding was started"), |server| async move {
                server.rebuild_search_index().await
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
                    .subtitle(gettext_f(
                        "{} · visible to everyone",
                        &[&kind_name(&library.kind)],
                    ))
                    .active(library.visible_to_all)
                    .build();
                let scan = gtk::Button::builder()
                    .icon_name("view-refresh-symbolic")
                    .tooltip_text(gettext("Scan this library"))
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                let id = library.id.clone();
                scan.connect_clicked(glib::clone!(
                    #[strong]
                    server,
                    move |_| {
                        let id = id.clone();
                        start(&server, gettext("The scan was started"), move |server| async move {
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
                                crate::notify::failure(&gettext("Could not save that"), &err);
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
                        gettext("Runs the server and sees everything")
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
                                    crate::notify::failure(&gettext("Could not save that"), &err);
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

    // What the server is and what it is doing.
    let rows: std::rc::Rc<std::cell::RefCell<Vec<gtk::Widget>>> = Default::default();
    let look = std::rc::Rc::new(glib::clone!(
        #[weak]
        activity,
        #[strong]
        server,
        #[strong]
        rows,
        move || {
            let server = server.clone();
            let rows = rows.clone();
            glib::spawn_future_local(async move {
                let found = runtime::run(async move { server.activity().await }).await;
                for row in rows.take() {
                    activity.remove(&row);
                }
                let mut made: Vec<adw::ActionRow> = Vec::new();
                let line = |title: String, subtitle: String| {
                    adw::ActionRow::builder()
                        .title(glib::markup_escape_text(&title))
                        .subtitle(glib::markup_escape_text(&subtitle))
                        .subtitle_lines(3)
                        .css_classes(["property"])
                        .build()
                };
                match found {
                    Ok(found) => {
                        for node in &found.nodes {
                            let busy = node.processing.as_ref().map_or(0, Vec::len);
                            made.push(line(
                                node.node_name.clone(),
                                gettext_f(
                                    "{0} in hand · {1} done · {2} failed",
                                    &[
                                        &busy.to_string(),
                                        &node.processed_count.unwrap_or(0).to_string(),
                                        &node.failed_count.unwrap_or(0).to_string(),
                                    ],
                                ),
                            ));
                        }
                        let waiting: u32 = found.queue_stats.iter().map(|queue| queue.depth).sum();
                        made.push(line(gettext("Waiting"), waiting.to_string()));
                        for transcode in &found.transcodes {
                            made.push(line(
                                gettext("Converting"),
                                girens_core::util::detail_line([
                                    transcode.title.clone(),
                                    Some(transcode.quality.clone()),
                                    Some(transcode.node_name.clone()),
                                ]),
                            ));
                        }
                        for failure in found.recent_failures.iter().take(5) {
                            made.push(line(
                                gettext("Failed"),
                                girens_core::util::detail_line([
                                    failure.event_type.clone(),
                                    failure.error_message.clone(),
                                ]),
                            ));
                        }
                    }
                    Err(err) => made.push(line(gettext("Not known"), err.to_string())),
                }
                for row in made {
                    activity.add(&row);
                    rows.borrow_mut().push(row.upcast());
                }
            });
        }
    ));
    let again = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(gettext("Look again"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    again.connect_clicked(glib::clone!(
        #[strong]
        look,
        move |_| look()
    ));
    activity.set_header_suffix(Some(&again));
    look();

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
            about.add(&line(gettext("Address"), info.url.clone()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_are_read_from_what_was_typed() {
        assert_eq!(codes("en, NL;de  fr"), ["en", "nl", "de", "fr"]);
        assert!(codes("  ").is_empty());
    }
}
