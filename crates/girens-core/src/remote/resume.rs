//! The queue that last played sound, laid ready again when the application
//! starts: paused, at the entry and the place where it was. Only which
//! queue it was is kept here; the queue itself, and where it was, are with
//! the server.
use girens_model::model::Item;
use girens_model::time::Duration;
use girens_model::{ItemId, PlayQueue};

use super::Link;
use crate::backend::Server;
use crate::player::StartMode;
use crate::session::Session;
use crate::{runtime, task};

/// The setting that names the queue: server, user and queue.
const KEY: &str = "last-audio-queue";
/// How near its end, in milliseconds, something counts as played out.
const END: u64 = 5000;
/// How long a Plex server is given to tell what plays elsewhere.
const PLEX_LOOK: Duration = Duration::from_secs(3);

thread_local! {
    /// For whom it was tried since the application started.
    static TRIED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// What is kept of a queue, and read back: `None` for what was not written
/// for this user on this server.
fn written(machine: &str, user: &str, queue: &str) -> String {
    format!("{machine}\n{user}\n{queue}")
}

fn read<'a>(kept: &'a str, machine: &str, user: &str) -> Option<&'a str> {
    let mut parts = kept.split('\n');
    let found = (parts.next()? == machine && parts.next()? == user).then(|| parts.next())??;
    (!found.is_empty()).then_some(found)
}

/// Where to start the entry of a queue that is laid ready: where it was,
/// or its beginning when it was played out. For the last entry that is the
/// beginning of the queue: playing it again means all of it.
fn start(queue: &mut PlayQueue, progress: u64) -> u64 {
    let Some(index) = queue.selected_index() else {
        return 0;
    };
    let over = queue.items[index].duration.is_some_and(|duration| progress + END >= duration);
    if !over {
        return progress;
    }
    if index + 1 == queue.items.len() {
        queue.selected_item_id = queue.items[0].play_queue_item_id;
    }
    0
}

impl Link {
    /// Keeps which queue plays, when it is sound that plays; anything else
    /// that starts makes that there is nothing to lay ready.
    pub(super) fn remember_queue(&self, item: &Item) {
        // Playing along is with the queue of someone else.
        if self.inner.player.is_following() {
            return;
        }
        let session = Session::current();
        let (Some(machine), Some(user)) = (session.machine_identifier(), session.user_key()) else {
            return;
        };
        let queue = self.inner.player.server_queue().map(|(queue, _)| queue);
        let kept = match queue {
            Some(queue) if item.kind.is_audio() && self.backend().is_some() => written(&machine, &user, queue.as_str()),
            _ => String::new(),
        };
        let settings = crate::host::settings();
        if settings.string(KEY) != kept {
            if let Err(err) = settings.set_string(KEY, &kept) {
                log::debug!("Could not keep which queue plays: {err}");
            }
        }
    }

    /// Lays the queue that last played sound ready again, when the server
    /// still has it and it plays nowhere else.
    pub(super) fn lay_ready_again(&self) {
        let session = Session::current();
        let (Some(server), Some(machine), Some(user)) = (session.server(), session.machine_identifier(), session.user_key())
        else {
            return;
        };
        let settings = crate::host::settings();
        let Some(queue) = read(&settings.string(KEY), &machine, &user).map(ItemId::new) else {
            return;
        };
        // Once for a user on a server: after that it is the user who says
        // what plays, also when the connection is made again.
        let who = written(&machine, &user, "");
        if TRIED.with_borrow(|tried| tried.as_deref() == Some(&who)) {
            return;
        }
        TRIED.set(Some(who));
        let link = self.clone();
        task::spawn_local(async move {
            let asked = {
                let server = server.clone();
                runtime::run(async move {
                    let fetched = server.refresh_play_queue(queue).await?;
                    // Ister keeps where it was with the queue, and tells
                    // at once what plays; Plex keeps it with the item.
                    let ister = match &server {
                        Server::Ister(ister) => {
                            Some((ister.play_queue_progress(queue).await?, ister.sessions().await?))
                        }
                        _ => None,
                    };
                    Ok::<_, girens_model::Error>((fetched, ister))
                })
                .await
            };
            let (mut fetched, ister) = match asked {
                Ok(found) => found,
                // The server has it no more: nothing to ask for again.
                Err(girens_model::Error::NotFound(_)) => {
                    let _ = settings.set_string(KEY, "");
                    return;
                }
                // It may be there the next time.
                Err(err) => {
                    log::debug!("Could not lay ready what played last: {err}");
                    return;
                }
            };
            let (progress, sessions) = match ister {
                Some((progress, sessions)) => (Some(progress), sessions),
                None => {
                    task::sleep(PLEX_LOOK).await;
                    (None, link.sessions())
                }
            };
            // It plays elsewhere: that is where it is, not here.
            if sessions.iter().any(|session| session.queue_id() == queue && !link.is_own(session)) {
                return;
            }
            let entry = fetched.selected_index().and_then(|index| fetched.items.get(index));
            if !entry.is_some_and(|item| item.kind.is_audio()) {
                // It went on to something else than sound.
                let _ = settings.set_string(KEY, "");
                return;
            }
            let mode = match progress {
                Some(progress) => match start(&mut fetched, progress) {
                    0 => StartMode::Beginning,
                    at => StartMode::At(at),
                },
                None => StartMode::Resume,
            };
            link.inner.player.lay_ready(fetched, mode);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queue_is_read_back_for_who_wrote_it_only() {
        let kept = written("server", "user", "q1");
        assert_eq!(read(&kept, "server", "user"), Some("q1"));
        assert_eq!(read(&kept, "server", "another"), None);
        assert_eq!(read(&kept, "elsewhere", "user"), None);
        assert_eq!(read("", "server", "user"), None);
    }

    fn queue(durations: &[u64], selected: usize) -> PlayQueue {
        let items: Vec<Item> = durations
            .iter()
            .enumerate()
            .map(|(index, duration)| Item {
                duration: Some(*duration),
                play_queue_item_id: Some(ItemId::new(&format!("q:{index}"))),
                ..Item::default()
            })
            .collect();
        PlayQueue { id: ItemId::new("q"), selected_item_id: items[selected].play_queue_item_id, shuffled: false, items }
    }

    #[test]
    fn what_was_played_out_starts_again() {
        // In the middle of an entry: there.
        let mut middle = queue(&[60_000, 60_000], 0);
        assert_eq!(start(&mut middle, 20_000), 20_000);
        // At the end of an entry that is not the last: that entry again.
        let mut ended = queue(&[60_000, 60_000], 0);
        assert_eq!(start(&mut ended, 58_000), 0);
        assert_eq!(ended.selected_index(), Some(0));
        // At the end of the last: the whole queue again.
        let mut out = queue(&[60_000, 60_000], 1);
        assert_eq!(start(&mut out, 59_000), 0);
        assert_eq!(out.selected_index(), Some(0));
    }
}
