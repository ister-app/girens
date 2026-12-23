//! What an Ister server tells about itself, put into words: the same
//! lines for every application, in the language of the user.

use girens_ister::admin::{Activity, Capacity, EndedTranscode, NodeInfo, Transcode};
use girens_ister::diagnostics::{
    ConsistencyCheck, DeadLetter, Maintenance, MaintenanceRun, NodeConfig, PathDiagnosis, Rows,
    TranscodeRendition, TranscodeState,
};
use girens_model::time::{SystemTime, UNIX_EPOCH};

use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::util::{detail_line, format_duration, unix_seconds};

/// How a line is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    /// Worth a look.
    Warning,
    /// Something is wrong.
    Bad,
}

/// Something that is known, under what it is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub title: String,
    pub text: String,
    pub tone: Tone,
}

impl Line {
    pub fn new(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            tone: Tone::Plain,
        }
    }

    fn toned(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

/// Lines that belong together; the title is empty for the lines a report
/// opens with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub lines: Vec<Line>,
}

fn section(title: String, lines: Vec<Line>) -> Option<Section> {
    (!lines.is_empty()).then_some(Section { title, lines })
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// How long ago a moment was, for one written as ISO 8601; the moment as
/// it was written when it cannot be read.
pub fn ago(moment: &str) -> String {
    match unix_seconds(moment) {
        Some(then) => ago_from(now() - then),
        None => moment.to_owned(),
    }
}

fn ago_from(seconds: i64) -> String {
    let count = |per: i64| (seconds / per).clamp(1, u32::MAX as i64) as u32;
    if seconds < 60 {
        gettext("just now")
    } else if seconds < 3600 {
        ngettext_f("{} minute ago", "{} minutes ago", count(60))
    } else if seconds < 2 * 86400 {
        ngettext_f("{} hour ago", "{} hours ago", count(3600))
    } else {
        ngettext_f("{} day ago", "{} days ago", count(86400))
    }
}

/// `1.4 GB` for a number of bytes.
pub fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut value = bytes.max(0.0);
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 || value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn yes_no(yes: bool) -> String {
    if yes {
        gettext("Yes")
    } else {
        gettext("No")
    }
}

fn pieces(count: u32) -> String {
    ngettext_f("{} piece", "{} pieces", count)
}

// ---- What the server is busy with ----

/// The build, FFmpeg and database connections of a node in one line, and
/// whether something about them needs a look.
pub fn node_about(info: &NodeInfo) -> Option<Line> {
    let mut tone = Tone::Plain;
    let ffmpeg = info.ffmpeg_major_version.map(|version| {
        if version < 9 {
            tone = Tone::Warning;
        }
        if version < 0 {
            gettext("FFmpeg not recognised")
        } else {
            format!("FFmpeg {version}")
        }
    });
    let pool = info.db_pool.as_ref().map(|pool| {
        if pool.peak_waiting > 0 || pool.waiting > 0 {
            tone = Tone::Warning;
            gettext_f(
                "database connections {0} of {1}, {2} had to wait",
                &[
                    &pool.active.to_string(),
                    &pool.max.to_string(),
                    &pool.peak_waiting.max(pool.waiting).to_string(),
                ],
            )
        } else {
            gettext_f(
                "database connections {0} of {1}",
                &[&pool.active.to_string(), &pool.max.to_string()],
            )
        }
    });
    let started = info
        .started_at
        .as_deref()
        .map(|at| gettext_f("started {}", &[&ago(at)]));
    let text = detail_line([info.version.clone(), ffmpeg, pool, started]);
    (!text.is_empty()).then(|| Line::new(info.hostname.clone().unwrap_or_default(), text).toned(tone))
}

/// How far a conversion that runs is.
pub fn transcode_progress(transcode: &Transcode) -> Option<String> {
    let made = transcode.segments?;
    Some(match (transcode.start_segment, transcode.last_segment) {
        (Some(start), Some(last)) if start > 0 => gettext_f(
            "{0} from piece {1}, now at {2}",
            &[&pieces(made), &start.to_string(), &last.to_string()],
        ),
        (_, Some(last)) => gettext_f("{0}, now at {1}", &[&pieces(made), &last.to_string()]),
        _ => gettext("starting"),
    })
}

fn capacity_line(capacity: &Capacity) -> Line {
    let mut text = gettext_f(
        "{0} of {1} files at once",
        &[&capacity.file_slots_in_use.to_string(), &capacity.file_slots.to_string()],
    );
    let mut tone = Tone::Plain;
    if capacity.passes_waiting > 0 {
        text = detail_line([
            Some(text),
            Some(ngettext_f("{} conversion waits", "{} conversions wait", capacity.passes_waiting)),
        ]);
        if capacity.file_slots_in_use >= capacity.file_slots {
            tone = Tone::Warning;
        }
    }
    Line::new(capacity.node_name.clone(), text).toned(tone)
}

fn outcome_name(outcome: &str) -> String {
    match outcome {
        "FINISHED" => gettext("finished"),
        "STOPPED" => gettext("stopped"),
        "PREEMPTED" => gettext("made room for other work"),
        "FAILED" => gettext("failed"),
        other => other.to_ascii_lowercase(),
    }
}

fn ended_line(ended: &EndedTranscode, with_title: bool) -> Line {
    let made = ended.segments.filter(|made| *made > 0).map(pieces);
    let title = detail_line([
        with_title.then(|| ended.title.clone()).flatten(),
        Some(ended.quality.clone()),
        Some(outcome_name(&ended.outcome)),
    ]);
    let text = detail_line([
        ended.reason.clone(),
        made,
        ended.background.then(|| gettext("made ahead")),
        Some(ended.node_name.clone()),
        Some(ago(&ended.ended_at)),
    ]);
    let tone = match ended.outcome.as_str() {
        "FAILED" => Tone::Bad,
        _ => Tone::Plain,
    };
    Line::new(title, text).toned(tone)
}

/// How full the converters are and how the last conversions ended, for
/// under what the server is busy with. Nothing from a server that does
/// not tell.
pub fn activity_report(activity: &Activity) -> Vec<Section> {
    let capacity = activity.transcode_capacity.iter().map(capacity_line).collect();
    let ended = activity
        .ended_transcodes
        .iter()
        .take(20)
        .map(|ended| ended_line(ended, true))
        .collect();
    [
        section(gettext("Room for Converting"), capacity),
        section(gettext("Conversions That Ended"), ended),
    ]
    .into_iter()
    .flatten()
    .collect()
}

// ---- The conversion of one file ----

fn rendition_line(rendition: &TranscodeRendition) -> Line {
    let present = match rendition.segments_advertised {
        Some(all) => gettext_f(
            "{0} of {1} pieces",
            &[&rendition.segments_present.to_string(), &all.to_string()],
        ),
        None => pieces(rendition.segments_present),
    };
    let shared = rendition
        .segments_shared
        .map(|shared| gettext_f("{} in the shared store", &[&shared.to_string()]));
    let holes = (!rendition.missing.is_empty()).then(|| {
        let holes: Vec<String> = rendition
            .missing
            .iter()
            .map(|hole| {
                if hole.from == hole.to {
                    hole.from.to_string()
                } else {
                    format!("{}–{}", hole.from, hole.to)
                }
            })
            .collect();
        gettext_f("missing {}", &[&holes.join(", ")])
    });
    let coming = (!rendition.active_starts.is_empty()).then(|| {
        let starts: Vec<String> = rendition.active_starts.iter().map(u32::to_string).collect();
        gettext_f("being made from {}", &[&starts.join(", ")])
    });
    let how = if rendition.done {
        gettext("complete")
    } else if rendition.seekable {
        gettext("can start anywhere")
    } else {
        gettext("only from the start")
    };
    let tone = if rendition.done {
        Tone::Good
    } else if holes.is_some() && coming.is_none() {
        Tone::Warning
    } else {
        Tone::Plain
    };
    Line::new(
        rendition.rendition.clone(),
        detail_line([Some(present), shared, Some(how), holes, coming]),
    )
    .toned(tone)
}

fn transcode_verdict(state: &TranscodeState) -> Line {
    let failed = state.ended.iter().find(|ended| ended.outcome == "FAILED");
    let holes = state
        .renditions
        .iter()
        .any(|rendition| !rendition.missing.is_empty() && rendition.active_starts.is_empty());
    if !state.master_playlist && state.renditions.is_empty() {
        return Line::new(
            gettext("Nothing of this file is converted here"),
            gettext("It was not asked for on this node, or what was made is cleaned up. Nothing is wrong yet."),
        );
    }
    if let Some(failed) = failed.filter(|_| holes) {
        return Line::new(
            gettext("A conversion failed and left a gap"),
            failed.reason.clone().unwrap_or_default(),
        )
        .toned(Tone::Bad);
    }
    if let Some(why) = &state.legacy_timing {
        return Line::new(
            gettext("This file is only converted from its start"),
            gettext_f("It still plays, but going far ahead is slow. {}", &[why]),
        )
        .toned(Tone::Warning);
    }
    if !state.renditions.is_empty() && state.renditions.iter().all(|rendition| rendition.done) {
        return Line::new(gettext("Everything is converted"), String::new()).toned(Tone::Good);
    }
    if let Some(failed) = failed {
        return Line::new(
            gettext("A conversion failed"),
            failed.reason.clone().unwrap_or_default(),
        )
        .toned(Tone::Warning);
    }
    Line::new(
        gettext("Converted as it is asked for"),
        gettext("The pieces that are not there are made when a player needs them."),
    )
}

/// How the conversion of a file stands, with what to make of it first.
pub fn transcode_report(state: &TranscodeState) -> Vec<Section> {
    let node = vec![
        Line::new(gettext("Node"), state.node_name.clone()),
        Line::new(gettext("Players that have it open"), state.viewers.to_string()),
        Line::new(gettext("Files on this node"), yes_no(state.local_files)),
        Line::new(gettext("Shared store"), yes_no(state.shared_tmp)),
    ];
    let running = state
        .running
        .iter()
        .map(|pass| {
            Line::new(
                detail_line([
                    Some(pass.quality.clone()),
                    pass.background.then(|| gettext("made ahead")),
                ]),
                detail_line([transcode_progress(pass), Some(pass.node_name.clone())]),
            )
        })
        .collect();
    [
        section(String::new(), vec![transcode_verdict(state)]),
        section(gettext("Where"), node),
        section(
            gettext("Made Into"),
            state.renditions.iter().map(rendition_line).collect(),
        ),
        section(gettext("Running"), running),
        section(
            gettext("Ended"),
            state.ended.iter().map(|ended| ended_line(ended, false)).collect(),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

// ---- Why a file is or is not in a library ----

fn scan_outcome(outcome: &str) -> String {
    match outcome {
        "PICKED_UP" => gettext("A scan takes this file"),
        "FOLDER_SCANNED" => gettext("A scan looks in this folder"),
        "FOLDER_NOT_SCANNED" => gettext("A scan does not come here"),
        "UNSUPPORTED_FILE" => gettext("No scanner takes this kind of file here"),
        "GAME_TREE_FILE" => gettext("Part of a game, kept with the game"),
        other => other.to_owned(),
    }
}

fn has_rows(rows: Option<&Rows>) -> bool {
    rows.is_some_and(|rows| {
        rows.media_file.is_some()
            || rows.image.is_some()
            || rows.other_file.is_some()
            || rows.photo_asset_id.is_some()
            || rows.game_id.is_some()
    })
}

fn path_verdict(diagnosis: &PathDiagnosis) -> Line {
    let known = has_rows(diagnosis.rows.as_ref());
    let outcome = diagnosis.scan.as_ref().map(|scan| scan.outcome.as_str());
    let gone = diagnosis.file.as_ref().is_some_and(|file| !file.exists);
    if gone && known {
        return Line::new(
            gettext("The file is gone, but the server still knows it"),
            gettext("It was removed or renamed; what the server knows of it is left over."),
        )
        .toned(Tone::Warning);
    }
    if gone {
        return Line::new(gettext("There is no such file"), String::new()).toned(Tone::Bad);
    }
    match outcome {
        Some("FOLDER_NOT_SCANNED") => {
            let folder = diagnosis
                .scan
                .as_ref()
                .and_then(|scan| scan.pruned_at.clone())
                .unwrap_or_default();
            return Line::new(
                gettext_f("A scan stops at the folder “{}”", &[&folder]),
                gettext("Its name does not fit the layout the server expects, so nothing below it is looked at."),
            )
            .toned(Tone::Bad);
        }
        Some("UNSUPPORTED_FILE") => {
            return Line::new(
                gettext("No scanner of this library takes this kind of file here"),
                String::new(),
            )
            .toned(Tone::Bad)
        }
        Some("GAME_TREE_FILE") => {
            return Line::new(gettext("A file inside a game"), gettext("It is kept with the game, not on its own."))
        }
        Some("PICKED_UP") if !known => {
            return Line::new(
                gettext("A scan takes this file, but none saw it yet"),
                gettext("It was added after the last scan: scan the library."),
            )
            .toned(Tone::Warning)
        }
        _ => {}
    }
    let failed = !diagnosis.dead_letters.is_empty();
    let rows = diagnosis.rows.as_ref();
    if rows.and_then(|rows| rows.media_file.as_ref()).is_some_and(|file| file.streams == 0) {
        return Line::new(
            gettext("The server never looked into this file"),
            if failed {
                gettext("Looking into it failed; the failed work below tells why.")
            } else {
                gettext("Have the server look at the file again.")
            },
        )
        .toned(Tone::Bad);
    }
    if diagnosis.item.as_ref().is_some_and(|item| item.metadata.is_empty()) {
        return Line::new(
            gettext("No details were ever fetched for it"),
            if failed {
                gettext("Fetching them failed; the failed work below tells why.")
            } else {
                gettext("Nothing was found under this name, or it was never asked for.")
            },
        )
        .toned(Tone::Warning);
    }
    if failed {
        return Line::new(gettext("Work on this file failed"), String::new()).toned(Tone::Warning);
    }
    if !diagnosis.storage_checked {
        return Line::new(
            gettext("The node that holds this file could not be asked"),
            gettext("What follows is what the server wrote down; whether the file is there is not known."),
        )
        .toned(Tone::Warning);
    }
    Line::new(
        gettext("Nothing is wrong with this file as far as the server knows"),
        String::new(),
    )
    .toned(Tone::Good)
}

fn value_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(values) => values.iter().map(value_text).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

fn dead_letter_line(letter: &DeadLetter) -> Line {
    Line::new(
        detail_line([letter.event_type.clone(), letter.occurred_at.as_deref().map(ago)]),
        letter.error_message.clone().unwrap_or_default(),
    )
    .toned(Tone::Bad)
}

/// What the server knows about a path, with what to make of it first.
pub fn path_report(diagnosis: &PathDiagnosis) -> Vec<Section> {
    let mut file = Vec::new();
    if let Some(path) = &diagnosis.path {
        file.push(Line::new(gettext("Path"), path.clone()));
    }
    let directory = detail_line([diagnosis.directory_name.clone(), diagnosis.library_type.clone()]);
    if !directory.is_empty() {
        file.push(Line::new(gettext("Directory"), directory));
    }
    if let Some(node) = &diagnosis.serving_node {
        file.push(Line::new(gettext("Node"), node.clone()));
    }
    file.push(match &diagnosis.file {
        Some(stored) if stored.exists => Line::new(
            gettext("On the storage"),
            detail_line([
                Some(if stored.directory { gettext("A folder") } else { gettext("Yes") }),
                stored.size.filter(|_| !stored.directory).map(|size| format_bytes(size as f64)),
                stored
                    .last_modified
                    .as_deref()
                    .map(|at| gettext_f("changed {}", &[&ago(at)])),
            ]),
        ),
        Some(_) => Line::new(gettext("On the storage"), gettext("No")).toned(Tone::Bad),
        None => Line::new(gettext("On the storage"), gettext("Not looked at")),
    });

    let mut scan = Vec::new();
    if let Some(verdict) = &diagnosis.scan {
        scan.push(Line::new(gettext("Outcome"), scan_outcome(&verdict.outcome)));
        if let Some(folder) = &verdict.pruned_at {
            scan.push(Line::new(gettext("Stops at"), folder.clone()));
        }
        if !verdict.scanners.is_empty() {
            scan.push(Line::new(gettext("Taken by"), verdict.scanners.join(", ")));
        }
        let read: Vec<String> = verdict
            .recognition
            .iter()
            .map(|(name, value)| format!("{name}: {}", value_text(value)))
            .collect();
        if !read.is_empty() {
            scan.push(Line::new(gettext("Read from the path"), read.join(" · ")));
        }
    }

    let mut known = Vec::new();
    let rows = diagnosis.rows.clone().unwrap_or_default();
    if let Some(row) = &rows.media_file {
        let streams = if row.streams == 0 {
            gettext("never looked into")
        } else {
            ngettext_f("{} stream", "{} streams", row.streams)
        };
        known.push(
            Line::new(
                gettext("Media file"),
                detail_line([
                    Some(streams),
                    (row.duration_in_milliseconds > 0).then(|| format_duration(row.duration_in_milliseconds)),
                    Some(format_bytes(row.size as f64)),
                    row.date_created.as_deref().map(|at| gettext_f("found {}", &[&ago(at)])),
                    Some(row.id.clone()),
                ]),
            )
            .toned(if row.streams == 0 { Tone::Bad } else { Tone::Plain }),
        );
    }
    if let Some(row) = &rows.image {
        known.push(Line::new(
            gettext("Picture"),
            detail_line([row.kind.clone(), row.source.clone(), row.owner_type.clone(), Some(row.id.clone())]),
        ));
    }
    if let Some(row) = &rows.other_file {
        known.push(Line::new(gettext("Other file"), detail_line([row.kind.clone(), Some(row.id.clone())])));
    }
    if let Some(id) = &rows.photo_asset_id {
        known.push(Line::new(gettext("Photo"), id.clone()));
    }
    if let Some(id) = &rows.game_id {
        known.push(Line::new(gettext("Game"), id.clone()));
    }
    if known.is_empty() {
        known.push(Line::new(gettext("Written down"), gettext("Nothing: no scan saw this path")));
    }
    if let Some(item) = &diagnosis.item {
        known.push(Line::new(gettext("Belongs to"), format!("{} · {}", item.kind, item.id)));
        if item.metadata.is_empty() {
            known.push(Line::new(gettext("Details"), gettext("None")).toned(Tone::Warning));
        }
        for row in &item.metadata {
            known.push(Line::new(
                gettext_f("Details in {}", &[row.language.as_deref().unwrap_or("?")]),
                detail_line([
                    row.title.clone(),
                    (!row.description).then(|| gettext("no description")),
                    row.source.clone(),
                ]),
            ));
        }
        let pictures: Vec<String> = item
            .images
            .iter()
            .map(|count| format!("{} {}", count.count, count.kind.to_ascii_lowercase()))
            .collect();
        known.push(if pictures.is_empty() {
            Line::new(gettext("Pictures"), gettext("None")).toned(Tone::Warning)
        } else {
            Line::new(gettext("Pictures"), pictures.join(" · "))
        });
    }

    [
        section(String::new(), vec![path_verdict(diagnosis)]),
        section(gettext("File"), file),
        section(gettext("Scan"), scan),
        section(gettext("In the Library"), known),
        section(
            gettext("Failed Work"),
            diagnosis.dead_letters.iter().map(dead_letter_line).collect(),
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

// ---- Settings, upkeep and what is incomplete ----

/// The settings a node runs with: each with its value and where that
/// comes from.
pub fn config_report(config: &NodeConfig) -> Vec<Section> {
    let lines = config
        .properties
        .iter()
        .map(|property| {
            Line::new(
                property.name.clone(),
                detail_line([
                    Some(property.value.clone().unwrap_or_else(|| gettext("not set"))),
                    property.source.clone(),
                ]),
            )
        })
        .collect();
    let title = detail_line([Some(config.node_name.clone()), config.version.clone()]);
    section(title, lines).into_iter().collect()
}

fn job_name(job: &str) -> String {
    match job {
        "CACHE_CLEANUP" => gettext("Cleaning the cache"),
        "MISSING_FILES" => gettext("Looking for files that are gone"),
        other => other.to_owned(),
    }
}

fn maintenance_section(run: &MaintenanceRun) -> Section {
    let mut lines = Vec::new();
    if let Some(error) = &run.error {
        lines.push(Line::new(gettext("Failed"), error.clone()).toned(Tone::Bad));
    } else {
        let found = match run.job.as_str() {
            "CACHE_CLEANUP" => detail_line([
                Some(ngettext_f(
                    "{} file nothing refers to",
                    "{} files nothing refers to",
                    run.affected,
                )),
                (run.bytes > 0.0).then(|| format_bytes(run.bytes)),
                Some(if run.dry_run {
                    gettext("only counted")
                } else {
                    gettext("removed")
                }),
            ]),
            _ => ngettext_f(
                "{} file is gone but still known",
                "{} files are gone but still known",
                run.affected,
            ),
        };
        let tone = if run.affected > 0 { Tone::Warning } else { Tone::Good };
        lines.push(Line::new(gettext("Found"), found).toned(tone));
        lines.push(Line::new(gettext("Left alone"), run.kept.to_string()));
    }
    lines.push(Line::new(
        gettext("Ran"),
        detail_line([Some(ago(&run.ran_at)), Some(run.node_name.clone())]),
    ));
    if !run.examples.is_empty() {
        const SHOWN: usize = 10;
        let mut examples: Vec<String> = run.examples.iter().take(SHOWN).cloned().collect();
        if run.examples.len() > SHOWN {
            examples.push(gettext_f("and {} more", &[&(run.examples.len() - SHOWN).to_string()]));
        }
        lines.push(Line::new(gettext("Such as"), examples.join("\n")));
    }
    Section {
        title: gettext_f("{0}: {1}", &[&job_name(&run.job), &run.directory_name]),
        lines,
    }
}

/// What the upkeep jobs found last, and when the jobs for all nodes ran.
pub fn maintenance_report(maintenance: &Maintenance) -> Vec<Section> {
    let mut sections: Vec<Section> = maintenance.maintenance_runs.iter().map(maintenance_section).collect();
    let jobs = maintenance
        .scheduled_job_runs
        .iter()
        .map(|job| Line::new(job.name.clone(), ago(&job.last_run_at)))
        .collect();
    sections.extend(section(gettext("Jobs for All Nodes"), jobs));
    sections
}

/// What a check for incomplete things looks for, and what to do about
/// what it finds.
pub fn check_texts(check: ConsistencyCheck) -> (String, String) {
    match check {
        ConsistencyCheck::WithoutMetadata => (
            gettext("Without Details"),
            gettext("Films, shows, episodes, albums and books nothing was ever fetched for."),
        ),
        ConsistencyCheck::WithoutArtwork => (
            gettext("Without Pictures"),
            gettext("Films, shows, albums and books without a single picture."),
        ),
        ConsistencyCheck::FilesWithoutStreams => (
            gettext("Files Never Looked Into"),
            gettext("Files of films and episodes the server could not read; they do not play."),
        ),
        ConsistencyCheck::DuplicateTmdbIds => (
            gettext("Twice in a Library"),
            gettext("Films or shows that were taken for the same one: two folders for one title."),
        ),
    }
}

/// The name of a kind of item as the server writes it (`MEDIA_FILE`).
pub fn kind_name(kind: &str) -> String {
    match kind {
        "MOVIE" => gettext("Film"),
        "SHOW" => gettext("Show"),
        "EPISODE" => gettext("Episode"),
        "ALBUM" => gettext("Album"),
        "BOOK" => gettext("Book"),
        "MEDIA_FILE" => gettext("File"),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_time_ago_is_told_in_its_largest_part() {
        assert_eq!(ago_from(5), "just now");
        assert_eq!(ago_from(60), "1 minute ago");
        assert_eq!(ago_from(3 * 3600 + 5), "3 hours ago");
        assert_eq!(ago_from(47 * 3600), "47 hours ago");
        assert_eq!(ago_from(3 * 86400), "3 days ago");
        assert_eq!(ago("yesterday"), "yesterday");
    }

    #[test]
    fn bytes_are_told_in_a_unit_that_fits() {
        assert_eq!(format_bytes(0.0), "0 B");
        assert_eq!(format_bytes(999.0), "999 B");
        assert_eq!(format_bytes(184_602_479.0), "185 MB");
        assert_eq!(format_bytes(1_400_000_000.0), "1.4 GB");
    }

    fn verdict(diagnosis: serde_json::Value) -> Line {
        let diagnosis: PathDiagnosis = serde_json::from_value(diagnosis).unwrap();
        let report = path_report(&diagnosis);
        assert!(report[0].title.is_empty());
        report[0].lines[0].clone()
    }

    #[test]
    fn a_path_gets_the_reading_that_fits() {
        let new = verdict(json!({
            "storageChecked": true, "file": { "exists": true }, "scan": { "outcome": "PICKED_UP" },
        }));
        assert_eq!(new.title, "A scan takes this file, but none saw it yet");
        assert_eq!(new.tone, Tone::Warning);

        let left_over = verdict(json!({
            "storageChecked": true, "file": { "exists": false }, "scan": { "outcome": "PICKED_UP" },
            "rows": { "mediaFile": { "id": "f", "streams": 2 } },
        }));
        assert_eq!(left_over.title, "The file is gone, but the server still knows it");

        let skipped = verdict(json!({
            "storageChecked": true, "file": { "exists": true },
            "scan": { "outcome": "FOLDER_NOT_SCANNED", "prunedAt": "Some Show" },
        }));
        assert_eq!(skipped.title, "A scan stops at the folder “Some Show”");
        assert_eq!(skipped.tone, Tone::Bad);

        let unread = verdict(json!({
            "storageChecked": true, "file": { "exists": true }, "scan": { "outcome": "PICKED_UP" },
            "rows": { "mediaFile": { "id": "f", "streams": 0 } },
            "deadLetters": [{ "id": "d", "eventType": "MediaFileFoundData", "errorMessage": "moov atom not found" }],
        }));
        assert_eq!(unread.title, "The server never looked into this file");
        assert_eq!(unread.text, "Looking into it failed; the failed work below tells why.");

        let fine = verdict(json!({
            "storageChecked": true, "file": { "exists": true }, "scan": { "outcome": "PICKED_UP" },
            "rows": { "mediaFile": { "id": "f", "streams": 2 } },
            "item": { "type": "MOVIE", "id": "m", "metadata": [{ "language": "en", "title": "A", "description": true }] },
        }));
        assert_eq!(fine.tone, Tone::Good);
    }

    #[test]
    fn a_gap_nothing_fills_after_a_failure_is_what_to_look_at() {
        let state: TranscodeState = serde_json::from_value(json!({
            "mediaFileId": "f", "nodeName": "one", "masterPlaylist": true, "localFiles": true,
            "renditions": [{
                "rendition": "video_720p", "seekable": true, "segmentsAdvertised": 30, "segmentsPresent": 20,
                "missing": [{ "from": 5, "to": 9 }, { "from": 12, "to": 12 }], "activeStarts": [],
            }],
            "ended": [{
                "nodeName": "one", "mediaFileId": "f", "quality": "video_720p", "outcome": "FAILED",
                "reason": "FFmpeg stalled", "startedAt": "x", "endedAt": "x",
            }],
        }))
        .unwrap();
        let report = transcode_report(&state);
        assert_eq!(report[0].lines[0].title, "A conversion failed and left a gap");
        assert_eq!(report[0].lines[0].text, "FFmpeg stalled");
        let made = report.iter().find(|section| section.title == "Made Into").unwrap();
        assert_eq!(
            made.lines[0].text,
            "20 of 30 pieces · can start anywhere · missing 5–9, 12"
        );
        assert_eq!(made.lines[0].tone, Tone::Warning);
    }

    #[test]
    fn a_node_whose_pool_ran_out_needs_a_look() {
        let info: NodeInfo = serde_json::from_value(json!({
            "hostname": "box", "version": "6.6.0", "ffmpegMajorVersion": 9,
            "dbPool": { "max": 10, "active": 10, "idle": 0, "waiting": 0, "peakActive": 10, "peakWaiting": 3 },
        }))
        .unwrap();
        let line = node_about(&info).unwrap();
        assert_eq!(line.text, "6.6.0 · FFmpeg 9 · database connections 10 of 10, 3 had to wait");
        assert_eq!(line.tone, Tone::Warning);
    }
}
