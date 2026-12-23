//! Finding out what went wrong on an Ister server, for who runs it: the
//! work that kept failing, what is incomplete, what the upkeep found, how
//! the conversion of a file stands, why a file is or is not in a library
//! and the settings of a node. What there is to read comes as lines in
//! the language of the user, the same for every application.

use std::cell::RefCell;

use girens_core::diagnostics as words;
use girens_ister::admin::ActivityWatch;
use girens_ister::diagnostics::{ConsistencyCheck, DeadLetterFilter, Diagnose, PathDiagnosis};
use girens_model::ItemId;

use crate::admin::ServerActivity;
use crate::error::BridgeError;
use crate::{server, Bridge};

/// How a line is meant.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReportTone {
    Plain,
    Good,
    /// Worth a look.
    Warning,
    /// Something is wrong.
    Bad,
}

/// Something that is known, under what it is called.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ReportLine {
    pub title: String,
    /// May be empty, and may have more than one line.
    pub text: String,
    pub tone: ReportTone,
}

/// Lines that belong together. The title is empty for the lines a report
/// opens with: what to make of the rest.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ReportSection {
    pub title: String,
    pub lines: Vec<ReportLine>,
}

pub(crate) fn line(line: words::Line) -> ReportLine {
    ReportLine {
        title: line.title,
        text: line.text,
        tone: match line.tone {
            words::Tone::Plain => ReportTone::Plain,
            words::Tone::Good => ReportTone::Good,
            words::Tone::Warning => ReportTone::Warning,
            words::Tone::Bad => ReportTone::Bad,
        },
    }
}

pub(crate) fn sections(sections: Vec<words::Section>) -> Vec<ReportSection> {
    sections
        .into_iter()
        .map(|section| ReportSection {
            title: section.title,
            lines: section.lines.into_iter().map(line).collect(),
        })
        .collect()
}

/// Work whose handler kept failing, as it waits to be looked at.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct FailedWork {
    pub id: String,
    /// What kind of work, as the server names it; what to select all of a
    /// kind with.
    pub kind: Option<String>,
    pub queue: Option<String>,
    pub message: Option<String>,
    /// How long ago it failed, in words.
    pub ago: Option<String>,
    /// Where in the server it failed; long.
    pub trace: Option<String>,
    /// What the work was about, as the server wrote it down; long.
    pub payload: Option<String>,
}

/// Something to look for in the libraries that is not as it should be.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct LibraryCheck {
    /// What to hand to `library_findings`.
    pub id: String,
    pub title: String,
    pub description: String,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Finding {
    pub id: String,
    /// What it is, in words: a film, an episode, a file.
    pub kind: String,
    pub title: Option<String>,
    /// The path of the file, or what is shared.
    pub detail: Option<String>,
    /// What to hand to `redo_for` to have the server try again; none when
    /// there is nothing to try.
    pub redo: Option<String>,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Findings {
    /// How many there are in all; `items` may hold fewer.
    pub total: u32,
    pub items: Vec<Finding>,
}

/// What came of asking the server to do something again.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Redone {
    /// For how many it was started.
    pub started: u32,
    /// How many the server does not have, or has nothing to do again for.
    pub skipped: u32,
}

/// A file of an item, to ask the server about.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerFile {
    pub id: String,
    pub path: String,
}

/// What the server knows about a path.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PathReport {
    pub sections: Vec<ReportSection>,
    /// The file the server made of the path, when it did: what to hand to
    /// `transcode_report` and `look_at_file_again`.
    pub file: Option<String>,
    /// The directory the path is in and the node that holds it: what to
    /// hand to `check_missing_files`.
    pub directory: Option<String>,
    pub node: Option<String>,
}

fn path_report(diagnosis: PathDiagnosis) -> PathReport {
    PathReport {
        sections: sections(words::path_report(&diagnosis)),
        file: diagnosis
            .rows
            .and_then(|rows| rows.media_file)
            .map(|file| file.id),
        directory: diagnosis.directory_id,
        node: diagnosis.serving_node_url,
    }
}

fn filter(ids: Option<Vec<String>>, kind: Option<String>) -> DeadLetterFilter {
    DeadLetterFilter {
        ids,
        event_type: kind,
        queue: None,
    }
}

fn check(id: &str) -> Result<ConsistencyCheck, BridgeError> {
    ConsistencyCheck::ALL
        .into_iter()
        .find(|check| format!("{check:?}") == id)
        .ok_or_else(|| BridgeError::failed("there is no such check"))
}

thread_local! {
    /// What keeps the activity of the server up to date, between two
    /// calls of `watch_server_activity`, with the server it is of.
    static WATCH: RefCell<Option<(String, ActivityWatch)>> = const { RefCell::new(None) };
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Whether the connected server has what this is about, which an
    /// Ister server has from 6.6 on. Only worth asking for an admin.
    pub async fn has_diagnostics(&self) -> Result<bool, BridgeError> {
        self.admin(|server| async move { Ok(server.knows_diagnostics().await) })
            .await
    }

    /// Waits until what the server is busy with changed, and gives it:
    /// the first time at once. Call it again for the next change, and
    /// `unwatch_server_activity` when nobody looks any more. Nothing when
    /// the server stopped telling.
    pub async fn watch_server_activity(&self) -> Result<Option<ServerActivity>, BridgeError> {
        self.on_core_while_wanted(|| async {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server is not run from here"));
            };
            let address = ister.api_url().to_owned();
            let kept = WATCH
                .take()
                .filter(|(of, _)| *of == address)
                .map(|(_, watch)| watch);
            let (watch, told) = girens_core::runtime::run(async move {
                let mut watch = match kept {
                    Some(watch) => watch,
                    None => ister.watch_activity().await,
                };
                let told = watch.next().await;
                (watch, told)
            })
            .await;
            WATCH.set(Some((address, watch)));
            Ok(match told {
                Some(activity) => Some(crate::admin::activity(activity?)),
                None => None,
            })
        })
        .await
    }

    /// Ends what `watch_server_activity` started.
    pub async fn unwatch_server_activity(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            WATCH.take();
            Ok(())
        })
        .await
    }

    /// How much work the server gave up on and waits to be looked at.
    pub async fn failed_work_count(&self) -> Result<u32, BridgeError> {
        self.admin(|server| async move { server.dead_letter_count().await }).await
    }

    /// The work that kept failing, the oldest first.
    pub async fn failed_work(&self) -> Result<Vec<FailedWork>, BridgeError> {
        self.admin(|server| async move {
            Ok(server
                .dead_letters(500)
                .await?
                .into_iter()
                .map(|letter| FailedWork {
                    id: letter.id,
                    kind: letter.event_type,
                    queue: letter.queue,
                    message: letter.error_message,
                    ago: letter.occurred_at.as_deref().map(words::ago),
                    trace: letter.stack_trace,
                    payload: letter.payload,
                })
                .collect())
        })
        .await
    }

    /// Has failed work tried again: the work with these `ids`, all of a
    /// `kind`, or all there is when neither is given. Gives how many;
    /// what fails again is back among the failed work.
    pub async fn retry_failed_work(
        &self,
        ids: Option<Vec<String>>,
        kind: Option<String>,
    ) -> Result<u32, BridgeError> {
        self.admin(move |server| async move { server.replay_dead_letters(&filter(ids, kind)).await })
            .await
    }

    /// Throws failed work away for good; selected as for
    /// `retry_failed_work`. Gives how many.
    pub async fn discard_failed_work(
        &self,
        ids: Option<Vec<String>>,
        kind: Option<String>,
    ) -> Result<u32, BridgeError> {
        self.admin(move |server| async move { server.discard_dead_letters(&filter(ids, kind)).await })
            .await
    }

    /// What can be looked for in the libraries that is not as it should
    /// be.
    pub fn library_checks(&self) -> Vec<LibraryCheck> {
        ConsistencyCheck::ALL
            .into_iter()
            .map(|check| {
                let (title, description) = words::check_texts(check);
                LibraryCheck {
                    id: format!("{check:?}"),
                    title,
                    description,
                }
            })
            .collect()
    }

    /// What a check finds, in one library or in all; the first 200.
    pub async fn library_findings(
        &self,
        check_id: String,
        library: Option<String>,
    ) -> Result<Findings, BridgeError> {
        let check = check(&check_id)?;
        self.admin(move |server| async move {
            let report = server.consistency_report(check, library.as_deref(), 200).await?;
            Ok(Findings {
                total: report.total,
                items: report
                    .items
                    .into_iter()
                    .map(|item| Finding {
                        redo: item.event().map(str::to_owned),
                        kind: words::kind_name(&item.kind),
                        id: item.id,
                        title: item.title,
                        detail: item.detail,
                    })
                    .collect(),
            })
        })
        .await
    }

    /// Has the server do again what it does for something it just found:
    /// fetch the details, or look into the file. `redo` is what a finding
    /// names, `ids` the findings it is for. Nothing the server has is
    /// thrown away first.
    pub async fn redo_for(&self, redo: String, ids: Vec<String>) -> Result<Redone, BridgeError> {
        self.admin(move |server| async move {
            let done = server.republish(&redo, &ids).await?;
            Ok(Redone {
                started: done.published,
                skipped: (done.not_found.len() + done.unsupported.len()) as u32,
            })
        })
        .await
    }

    /// Has the server look into a file again: its streams, how long it
    /// plays, the subtitles inside it.
    pub async fn look_at_file_again(&self, file: String) -> Result<Redone, BridgeError> {
        self.redo_for("MEDIA_FILE_FOUND".into(), vec![file]).await
    }

    /// What the upkeep jobs found last, and when the jobs for all nodes
    /// last ran.
    pub async fn maintenance_report(&self) -> Result<Vec<ReportSection>, BridgeError> {
        self.admin(|server| async move {
            Ok(sections(words::maintenance_report(&server.maintenance().await?)))
        })
        .await
    }

    /// Whether the server can be asked about the files of this item.
    pub fn has_server_files(&self, item: String) -> bool {
        girens_ister::IsterServer::has_media_files(ItemId::new(&item))
    }

    /// The files of a film or an episode.
    pub async fn server_files(&self, item: String) -> Result<Vec<ServerFile>, BridgeError> {
        self.admin(move |server| async move {
            Ok(server
                .media_files(ItemId::new(&item))
                .await?
                .into_iter()
                .map(|file| ServerFile {
                    id: file.id,
                    path: file.path,
                })
                .collect())
        })
        .await
    }

    /// How the conversion of a file stands.
    pub async fn transcode_report(&self, file: String) -> Result<Vec<ReportSection>, BridgeError> {
        self.admin(move |server| async move {
            Ok(sections(words::transcode_report(&server.transcode_state(&file).await?)))
        })
        .await
    }

    /// Why the file at a path, as the server stores it, is or is not in a
    /// library.
    pub async fn path_report(&self, path: String) -> Result<PathReport, BridgeError> {
        self.admin(move |server| async move {
            Ok(path_report(server.diagnose_path(&Diagnose::Path(path)).await?))
        })
        .await
    }

    /// Like `path_report`, for a file known by its id.
    pub async fn file_report(&self, file: String) -> Result<PathReport, BridgeError> {
        self.admin(move |server| async move {
            Ok(path_report(server.diagnose_path(&Diagnose::MediaFile(file)).await?))
        })
        .await
    }

    /// Has a node check which files of a directory are gone; what it
    /// finds is in `maintenance_report` once it is done. `false` when it
    /// was checking already.
    pub async fn check_missing_files(
        &self,
        node: Option<String>,
        directory: String,
    ) -> Result<bool, BridgeError> {
        self.admin(move |server| async move {
            server.check_missing_files(node.as_deref(), &directory).await
        })
        .await
    }

    /// The settings a node really runs with, each with where its value
    /// comes from: the node at this address (see `server_details`), or
    /// the one the app talks to.
    pub async fn node_config(&self, node: Option<String>) -> Result<Vec<ReportSection>, BridgeError> {
        self.admin(move |server| async move {
            Ok(sections(words::config_report(&server.node_config(node.as_deref()).await?)))
        })
        .await
    }
}
