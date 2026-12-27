//! Failure messages that are used inside `glib::clone!` blocks.
//!
//! xgettext does not look inside macro invocations, so a `gettext("…")`
//! written there would never reach the translators. Each message is
//! therefore a small function here.

use crate::i18n::{gettext, gettext_f, ngettext_f};

pub fn open_item() -> String {
    gettext("Could not open the item")
}

pub fn change_stream() -> String {
    gettext("Could not change the stream")
}

pub fn load_item() -> String {
    gettext("Could not load the item")
}

pub fn change_watched() -> String {
    gettext("Could not change the watched state")
}

pub fn load_on_deck() -> String {
    gettext("Could not load on deck")
}

pub fn load_recently_added() -> String {
    gettext("Could not load recently added")
}

pub fn load_sorts() -> String {
    gettext("Could not load the sort options")
}

pub fn load_library() -> String {
    gettext("Could not load the library")
}

pub fn load_playlists() -> String {
    gettext("Could not load the playlists")
}

pub fn search() -> String {
    gettext("Search failed")
}

pub fn load_show() -> String {
    gettext("Could not load the show")
}

pub fn load_episodes() -> String {
    gettext("Could not load the episodes")
}

pub fn load_synced_item() -> String {
    gettext("Could not load a synced item")
}

pub fn load_album() -> String {
    gettext("Could not load the album")
}

pub fn load_photo() -> String {
    gettext("Could not load the photo")
}

pub fn load_playlist() -> String {
    gettext("Could not load the playlist")
}

pub fn library_empty() -> String {
    gettext("This library is empty")
}

pub fn no_playlists() -> String {
    gettext("No playlists")
}

pub fn read_on(args: &[&str]) -> String {
    gettext_f("Read on · {}%", args)
}

pub fn could_not_change_playlist() -> String {
    gettext("Could not change the playlist")
}

pub fn could_not_save_rating() -> String {
    gettext("Could not save the rating")
}

pub fn could_not_load_play_history() -> String {
    gettext("Could not load the play history")
}

pub fn not_end() -> String {
    gettext("Not to the end")
}

pub fn remove_from_history() -> String {
    gettext("Remove from history")
}

pub fn could_not_remove_from_history() -> String {
    gettext("Could not remove it from the history")
}

pub fn could_not_choose_picture() -> String {
    gettext("Could not choose the picture")
}

pub fn could_not_reset_picture() -> String {
    gettext("Could not reset the picture")
}

pub fn could_not_load_photos() -> String {
    gettext("Could not load the photos")
}

pub fn rename_album() -> String {
    gettext("Rename Album")
}

pub fn could_not_rename_album() -> String {
    gettext("Could not rename the album")
}

pub fn album_goes_photos_in_stay() -> String {
    gettext("The album goes; the photos in it stay.")
}

pub fn could_not_delete_album() -> String {
    gettext("Could not delete the album")
}

pub fn could_not_add_album() -> String {
    gettext("Could not add it to the album")
}

pub fn could_not_change_favorite() -> String {
    gettext("Could not change the favorite")
}

pub fn could_not_follow_podcast() -> String {
    gettext("Could not follow the podcast")
}

pub fn follow_feed() -> String {
    gettext("Follow this feed")
}

pub fn follow() -> String {
    gettext("Follow")
}

pub fn could_not_search_for_podcasts() -> String {
    gettext("Could not search for podcasts")
}

pub fn remove_from_queue() -> String {
    gettext("Remove from the queue")
}

pub fn volume(count: u32) -> String {
    ngettext_f("{} volume", "{} volumes", count)
}

pub fn book_has_no_file_can() -> String {
    gettext("This book has no file that can be read here.")
}

pub fn recently_played() -> String {
    gettext("Recently played")
}

pub fn most_played() -> String {
    gettext("Most played")
}

pub fn highest_rated() -> String {
    gettext("Highest rated")
}

pub fn could_not_save_settings() -> String {
    gettext("Could not save the settings")
}

pub fn could_not_load_settings() -> String {
    gettext("Could not load the settings")
}

pub fn scan_was_started() -> String {
    gettext("The scan was started")
}

pub fn fetching_was_started() -> String {
    gettext("Fetching was started")
}

pub fn rebuilding_was_started() -> String {
    gettext("Rebuilding was started")
}

pub fn visible_everyone(args: &[&str]) -> String {
    gettext_f("{} · visible to everyone", args)
}

pub fn scan_library() -> String {
    gettext("Scan this library")
}

pub fn could_not_save() -> String {
    gettext("Could not save that")
}

pub fn runs_server_and_sees_everything() -> String {
    gettext("Runs the server and sees everything")
}

pub fn in_hand_done_failed(args: &[&str]) -> String {
    gettext_f("{0} in hand · {1} done · {2} failed", args)
}

pub fn waiting() -> String {
    gettext("Waiting")
}

pub fn converting() -> String {
    gettext("Converting")
}

pub fn failed() -> String {
    gettext("Failed")
}

pub fn not_known() -> String {
    gettext("Not known")
}

pub fn address() -> String {
    gettext("Address")
}

pub fn kept_on_device() -> String {
    gettext("Kept on this device")
}

pub fn keep_on_device() -> String {
    gettext("Could not keep it on this device")
}

pub fn selected(count: u32) -> String {
    ngettext_f("{} selected", "{} selected", count)
}

pub fn change_photos() -> String {
    gettext("Could not change the photos")
}

pub fn show_all() -> String {
    gettext("Show all")
}

pub fn sleep_timer_left(left: &str) -> String {
    gettext_f("Sleep Timer: {}", &[left])
}

pub fn new_playlist_row() -> String {
    gettext("New Playlist…")
}

pub fn less() -> String {
    gettext("Less")
}

pub fn downloads_finished() -> String {
    gettext("Downloads finished")
}

pub fn downloaded_now(count: u32) -> String {
    ngettext_f(
        "{} item is on this device now",
        "{} items are on this device now",
        count,
    )
}

/// How much the music cache holds; `size` as the user reads it.
pub fn cache_holds(tracks: u32, size: &str) -> String {
    gettext_f("{0} tracks, {1}", &[&tracks.to_string(), size])
}

pub fn continue_here() -> String {
    gettext("Continue here")
}

pub fn play_along() -> String {
    gettext("Play along")
}

pub fn last_on(when: &str) -> String {
    gettext_f("Last on {}", &[when])
}

/// The heading over what the user was busy with, in a library that holds
/// `kind`.
pub fn continue_with(kind: girens_model::model::ItemKind) -> String {
    if kind == girens_model::model::ItemKind::Artist {
        gettext("Continue listening")
    } else {
        gettext("Continue watching")
    }
}

pub fn time_left(time: &str) -> String {
    gettext_f("{} left", &[time])
}

pub fn not_fetched_yet() -> String {
    gettext("Not on the server yet")
}

pub fn played() -> String {
    gettext("Played")
}

pub fn begun() -> String {
    gettext("Begun")
}

pub fn server_fetches() -> String {
    gettext("The server is fetching the episode; it can be played in a moment")
}

pub fn could_not_fetch() -> String {
    gettext("Could not have the server fetch the episode")
}

/// The name of a server that is someone else's, in a list of servers.
pub fn shared_server(name: &str) -> String {
    gettext_f("{} (shared)", &[name])
}

pub fn could_not_order() -> String {
    gettext("Could not change the order of the episodes")
}

/// The title of the page with what in the library `library` fits rules.
pub fn filtered(library: &str) -> String {
    gettext_f("{}, filtered", &[library])
}

pub fn nothing_fits() -> String {
    gettext("Nothing in the library fits these rules")
}

pub fn looking_for_episodes() -> String {
    gettext("The server looks for new episodes")
}

pub fn could_not_add_picture() -> String {
    gettext("Could not add the picture")
}

pub fn could_not_remove_picture() -> String {
    gettext("Could not remove the picture")
}

pub fn remove_this_picture() -> String {
    gettext("Remove this picture")
}
