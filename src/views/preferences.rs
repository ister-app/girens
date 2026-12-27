//! The preferences dialog. Everything in it is stored in GSettings, which
//! the player reads.

use adw::prelude::*;
use gtk::{gio, glib};

use crate::config;
use crate::i18n::gettext;

use girens_core::player::TRANSCODE_RESOLUTIONS as RESOLUTIONS;

pub fn present(parent: &impl IsA<gtk::Widget>) {
    present_page(parent, None);
}

/// The page a name stands for: the pages of before the preferences were
/// put in this order are still asked for by their old names.
fn page_named(name: &str) -> &str {
    match name {
        "general" => "playback",
        "devices" => "sharing",
        other => other,
    }
}

/// Opens the preferences at the page with this name (`playback`,
/// `languages`, `sharing`, `devices`, `account`, `server` or
/// `diagnostics`), or at the first.
pub fn present_page(parent: &impl IsA<gtk::Widget>, page_name: Option<&str>) {
    let settings = gio::Settings::new(config::APP_ID);

    let direct = adw::SwitchRow::builder()
        .title(gettext("Play media as it is"))
        .subtitle(gettext(
            "The server sends the file without converting it first. Leave it off when something does not play.",
        ))
        .build();
    settings.bind("play-media-direct", &direct, "active").build();

    let labels: Vec<&str> = RESOLUTIONS.iter().map(|(label, _)| *label).collect();
    let resolution = adw::ComboRow::builder()
        .title(gettext("Resolution when converting"))
        .model(&gtk::StringList::new(&labels))
        .build();
    let stored = settings.string("transcode-media-to-resolution");
    let selected = RESOLUTIONS
        .iter()
        .position(|(_, value)| *value == stored)
        .unwrap_or(1);
    resolution.set_selected(selected as u32);
    resolution.connect_selected_notify(glib::clone!(
        #[strong]
        settings,
        move |row| {
            let Some((_, value)) = RESOLUTIONS.get(row.selected() as usize) else {
                return;
            };
            if let Err(err) = settings.set_string("transcode-media-to-resolution", value) {
                log::warn!("Could not save the transcode resolution: {err}");
            }
        }
    ));
    // Not every server lets the player choose what it converts to.
    let chooses = crate::session::Session::current()
        .server()
        .is_none_or(|server| server.supports(crate::backend::Feature::TranscodeResolution));
    if chooses {
        // The resolution only matters while converting.
        direct
            .bind_property("active", &resolution, "sensitive")
            .invert_boolean()
            .sync_create()
            .build();
    } else {
        resolution.set_sensitive(false);
        resolution.set_subtitle(&gettext("The server in use decides this itself"));
    }

    let music_clips = adw::SwitchRow::builder()
        .title(gettext("Prefer music clips"))
        .subtitle(gettext(
            "When playing music and the track has a music clip, play that instead of the audio.",
        ))
        .build();
    settings
        .bind("prefer-music-clips", &music_clips, "active")
        .build();

    let passthrough = adw::SwitchRow::builder()
        .title(gettext("Pass surround sound through"))
        .subtitle(gettext(
            "Send Dolby and DTS sound to the receiver as it is. The formats have to be enabled for the output in the sound settings of the system.",
        ))
        .build();
    settings
        .bind("audio-passthrough", &passthrough, "active")
        .build();

    let surround = adw::SwitchRow::builder()
        .title(gettext("Keep surround sound"))
        .subtitle(gettext(
            "Have a video that is converted keep all channels of its sound, instead of stereo.",
        ))
        .build();
    settings.bind("keep-surround", &surround, "active").build();

    let playback = adw::PreferencesGroup::builder()
        .title(gettext("Playback"))
        .build();
    playback.add(&direct);
    playback.add(&resolution);
    playback.add(&music_clips);
    playback.add(&surround);
    playback.add(&passthrough);
    // Kept with the account, by a server that keeps settings there.
    if let Some(skip) = super::server_prefs::skip_intros_row() {
        playback.add(&skip);
    }

    let page = adw::PreferencesPage::builder()
        .name("playback")
        .title(gettext("Playback"))
        .icon_name("media-playback-start-symbolic")
        .build();
    page.add(&playback);
    page.add(&super::sleep::preferences_group());
    let dialog = adw::PreferencesDialog::builder()
        .title(gettext("Preferences"))
        // Room for all of it; the default cuts the last group in two.
        .content_height(640)
        .build();
    dialog.add(&page);
    // Of an Ister server: the languages of the account.
    let mut server_pages = super::server_prefs::pages();
    if let Some(at) = server_pages
        .iter()
        .position(|page| page.name().as_deref() == Some("languages"))
    {
        dialog.add(&server_pages.remove(at));
    }
    // With a server that has them: who may see and control what plays,
    // and the devices of the user.
    if let Some(page) = super::remote::preferences_page(page_name == Some("devices")) {
        dialog.add(&page);
    }
    dialog.add(&account_page(&settings, &dialog, parent));
    // And the server itself, for who runs it.
    for page in server_pages {
        dialog.add(&page);
    }
    if let Some(name) = page_name {
        dialog.set_visible_page_name(page_named(name));
    }
    dialog.present(Some(parent));
}

/// Who is signed in, and what goes with the account.
fn account_page(
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    parent: &impl IsA<gtk::Widget>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .name("account")
        .title(gettext("Account"))
        .icon_name("avatar-default-symbolic")
        .build();
    let session = crate::session::Session::current();
    let account = session.stored_account();
    let server = session.server();

    let group = adw::PreferencesGroup::builder()
        .title(gettext("Account"))
        .build();
    if let Some(account) = &account {
        let who = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&account.name))
            .build();
        if let Some(server) = &server {
            let host = server.host();
            let name = server.friendly_name().map(str::to_owned);
            who.set_subtitle(&glib::markup_escape_text(&match name {
                Some(name) if name != host => format!("{name} · {host}"),
                _ => host,
            }));
        }
        who.add_prefix(&gtk::Image::from_icon_name("avatar-default-symbolic"));
        group.add(&who);
    }
    let accounts = adw::ActionRow::builder()
        .title(gettext("Accounts and Servers"))
        .subtitle(gettext(
            "Go to another account, profile or server, add one, or sign out.",
        ))
        .activatable(true)
        .build();
    accounts.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    accounts.connect_activated({
        let (dialog, parent) = (dialog.downgrade(), parent.as_ref().downgrade());
        move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
            if let Some(parent) = parent.upgrade() {
                let _ = parent.activate_action("win.accounts", None);
            }
        }
    });
    group.add(&accounts);
    page.add(&group);

    // Only an account of plex.tv has a Home with profiles.
    let plex = account
        .as_ref()
        .is_some_and(|account| account.kind == crate::store::AccountKind::Plex);
    if plex {
        let ask_profile = adw::SwitchRow::builder()
            .title(gettext("Ask who is watching"))
            .subtitle(gettext(
                "Choose the profile of the Plex Home at every start, instead of continuing as the one used last.",
            ))
            .build();
        settings
            .bind("ask-profile-at-start", &ask_profile, "active")
            .build();
        let profiles = adw::PreferencesGroup::builder()
            .title(gettext("Profiles"))
            .build();
        profiles.add(&ask_profile);
        page.add(&profiles);
    }
    page
}
