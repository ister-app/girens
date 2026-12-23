//! What an Ister server makes of files that are to be sent into a
//! library, put into words: the same lines for every application.

use girens_ister::library_upload::{Directory, Preview, PreviewEntry, PreviewRoot, Recognition};

use crate::diagnostics::{format_bytes, Line, Tone};
use crate::i18n::{gettext, gettext_f, ngettext_f};

/// What kind of file the server sees.
fn kind_name(kind: &str) -> String {
    match kind {
        "MEDIA" => gettext("Video"),
        "AUDIO" => gettext("Sound"),
        "IMAGE" => gettext("Picture"),
        "SUBTITLE" => gettext("Subtitles"),
        "NFO" => gettext("Description"),
        "EPUB" => gettext("Book"),
        "COMIC" => gettext("Comic"),
        "GAME" | "GAME_MARKER" | "GAME_TREE_FILE" => gettext("Game"),
        other => other.to_lowercase(),
    }
}

/// What the server reads in the name and place of a file.
pub fn recognised(found: &Recognition) -> String {
    let number = |value: Option<i32>| value.map(|value| value.to_string());
    let mut parts: Vec<String> = Vec::new();
    if let Some(artist) = &found.artist {
        parts.push(artist.clone());
    }
    if let Some(album) = &found.album {
        parts.push(album.clone());
    }
    if let Some(disc) = number(found.disc) {
        parts.push(gettext_f("disc {}", &[&disc]));
    }
    if let Some(track) = number(found.track) {
        parts.push(gettext_f("track {}", &[&track]));
    }
    if let Some(author) = &found.author {
        parts.push(author.clone());
    }
    if let Some(book) = &found.book {
        parts.push(book.clone());
    }
    if let Some(chapter) = number(found.chapter) {
        parts.push(gettext_f("chapter {}", &[&chapter]));
    }
    if let Some(series) = &found.series {
        parts.push(series.clone());
    }
    if let Some(volume) = found.volume {
        // A volume between two others has half a number.
        let volume = if volume.fract() == 0.0 { format!("{volume:.0}") } else { volume.to_string() };
        parts.push(gettext_f("volume {}", &[&volume]));
    }
    if let Some(title) = &found.title {
        parts.push(match found.year {
            Some(year) => format!("{title} ({year})"),
            None => title.clone(),
        });
    } else if let Some(year) = found.year {
        parts.push(year.to_string());
    }
    if let Some(season) = number(found.season) {
        parts.push(gettext_f("season {}", &[&season]));
    }
    if let Some(episodes) = found.episodes.as_ref().filter(|episodes| !episodes.is_empty()) {
        let numbers: Vec<String> = episodes.iter().map(i32::to_string).collect();
        parts.push(gettext_f("episode {}", &[&numbers.join(", ")]));
    }
    if let Some(platform) = &found.platform {
        parts.push(platform.to_lowercase());
    }
    let what = found.kind.as_deref().map(kind_name).unwrap_or_default();
    match (what.is_empty(), parts.is_empty()) {
        (_, true) => what,
        (true, false) => parts.join(" · "),
        (false, false) => format!("{what}: {}", parts.join(" · ")),
    }
}

/// What becomes of one file: its place in the folder as the title, and
/// under it what the server makes of it or why it is left out.
pub fn file_line(entry: &PreviewEntry) -> Line {
    let (text, tone) = match entry.status.as_str() {
        "RECOGNISED" => (
            entry.recognition.as_ref().map(recognised).unwrap_or_default(),
            Tone::Good,
        ),
        "IGNORED" => (
            match (entry.ignore_reason.as_deref(), entry.detail.as_deref()) {
                (Some("FOLDER_NOT_SCANNED"), Some(folder)) => {
                    gettext_f("Left out: the server does not look inside {}", &[folder])
                }
                (Some("FOLDER_NOT_SCANNED"), None) => gettext("Left out: the server does not look in this folder"),
                (Some("GAME_INCOMPLETE"), _) => {
                    gettext("Left out: the file that tells which game this is, is not among the files")
                }
                _ => gettext("Left out: the server takes no such file here"),
            },
            Tone::Warning,
        ),
        "EXISTS" => (gettext("Is there already"), Tone::Warning),
        "BUSY" => (gettext("Another upload is writing this file"), Tone::Warning),
        "DUPLICATE" => (gettext("Two files would land in the same place"), Tone::Bad),
        "INVALID" => (
            match entry.detail.as_deref() {
                Some(why) => gettext_f("Cannot be stored: {}", &[why]),
                None => gettext("Cannot be stored under this name"),
            },
            Tone::Bad,
        ),
        other => (other.to_lowercase(), Tone::Plain),
    };
    Line {
        title: entry.relative_path.clone(),
        text,
        tone,
    }
}

/// What the server takes a folder for.
fn level_name(level: &str) -> Option<String> {
    Some(match level {
        "MOVIE" => gettext("a film"),
        "SHOW" => gettext("a show"),
        "SEASON" => gettext("a season"),
        "EPISODE" => gettext("an episode"),
        "ARTIST" => gettext("an artist"),
        "ALBUM" => gettext("an album"),
        "SERIES" => gettext("a series"),
        "GAME_PLATFORM" => gettext("a platform of games"),
        "GAME" => gettext("a game"),
        _ => return None,
    })
}

/// A folder the upload makes or adds to, with what the server takes it
/// for: that shows a folder that is put in the wrong place.
pub fn root_line(root: &PreviewRoot) -> Line {
    let level = root.level.as_deref().and_then(level_name);
    let text = match (root.existing, level) {
        (true, Some(level)) => gettext_f("Is there already and gets more in it; the server sees it as {}", &[&level]),
        (true, None) => gettext("Is there already and gets more in it"),
        (false, Some(level)) => gettext_f("A new folder; the server sees it as {}", &[&level]),
        (false, None) => gettext("A new folder; the server does not know what it is"),
    };
    Line {
        title: root.name.clone(),
        // A folder the server cannot place is likely in the wrong one.
        tone: if root.level.as_deref().and_then(level_name).is_some() { Tone::Plain } else { Tone::Warning },
        text,
    }
}

/// How much of a preview would be sent, and how much is left out.
pub fn summary(preview: &Preview) -> String {
    let sent = ngettext_f("{} file", "{} files", preview.upload_files);
    let sent = format!("{sent}, {}", format_bytes(preview.upload_bytes as f64));
    let left = (preview.entries.len() as u32).saturating_sub(preview.upload_files);
    if left == 0 {
        return gettext_f("To send: {}", &[&sent]);
    }
    let left = ngettext_f("{} is left out", "{} are left out", left);
    gettext_f("To send: {0}; {1}", &[&sent, &left])
}

/// What there is to know about a directory before choosing it.
pub fn directory_about(directory: &Directory) -> String {
    let mut parts = vec![directory.library_name.clone()];
    if let Some(path) = &directory.path {
        parts.push(path.clone());
    }
    if !directory.writable {
        parts.push(gettext("the server cannot write here"));
    } else if let Some(free) = directory.free_bytes {
        parts.push(gettext_f("{} free", &[&format_bytes(free as f64)]));
    }
    parts.join(" · ")
}

/// How far an upload is.
pub fn progress(files_done: u32, files: u32, bytes_done: u64, bytes: u64) -> String {
    gettext_f(
        "{0} of {1} files · {2} of {3}",
        &[
            &files_done.to_string(),
            &files.to_string(),
            &format_bytes(bytes_done as f64),
            &format_bytes(bytes as f64),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(value: serde_json::Value) -> PreviewEntry {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn what_the_server_reads_in_a_name_is_said_in_a_line() {
        let episode = entry(serde_json::json!({
            "relativePath": "Season 1/s01e02.mkv", "status": "RECOGNISED",
            "recognition": { "kind": "MEDIA", "title": "Marathon", "year": 2021, "season": 1, "episodes": [2, 3] },
        }));
        let line = file_line(&episode);
        assert_eq!(line.text, "Video: Marathon (2021) · season 1 · episode 2, 3");
        assert_eq!(line.tone, Tone::Good);
        let track = entry(serde_json::json!({
            "relativePath": "01.flac", "status": "RECOGNISED",
            "recognition": { "kind": "AUDIO", "artist": "Heron", "album": "Night Flight", "track": 1 },
        }));
        assert_eq!(file_line(&track).text, "Sound: Heron · Night Flight · track 1");
    }

    #[test]
    fn a_file_that_is_left_out_says_why() {
        let ignored = entry(serde_json::json!({
            "relativePath": "extras/a.mkv", "status": "IGNORED",
            "ignoreReason": "FOLDER_NOT_SCANNED", "detail": "extras",
        }));
        let line = file_line(&ignored);
        assert_eq!(line.text, "Left out: the server does not look inside extras");
        assert_eq!(line.tone, Tone::Warning);
        assert_eq!(file_line(&entry(serde_json::json!({ "relativePath": "a", "status": "EXISTS" }))).text, "Is there already");
    }

    #[test]
    fn a_folder_tells_what_the_server_takes_it_for() {
        let album: PreviewRoot = serde_json::from_value(serde_json::json!({ "name": "Night Flight", "level": "ARTIST" })).unwrap();
        assert_eq!(root_line(&album).text, "A new folder; the server sees it as an artist");
        let odd: PreviewRoot = serde_json::from_value(serde_json::json!({ "name": "x", "level": "NONE", "existing": true })).unwrap();
        assert_eq!(root_line(&odd).tone, Tone::Warning);
    }
}
