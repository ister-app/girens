//! This computer helping a cluster transcode.
//!
//! Somebody who is signed in to an Ister cluster adds their computer to it;
//! from then on the server program that came with the app asks that cluster
//! for FFmpeg runs and does them, for as long as the app is open. Nothing
//! reaches the computer: it makes every request itself.

use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use girens_ister::IsterServer;
use girens_model::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::host;
use crate::i18n::gettext;
use crate::local_server::{executable, io_error, program, write_private};
use crate::runtime;
use crate::session::Session;

const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// The cluster this computer was added to, and what it presents there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Membership {
    /// The address of the cluster, as the app signs in to it.
    server: String,
    /// The computer as the cluster knows it.
    id: String,
    token: String,
}

/// Where the computer stands with the cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Not added to the cluster the app is connected to.
    NotAdded,
    /// Added, but the helper has not heard from the cluster yet.
    Starting,
    /// An administrator of the cluster has not let it in yet.
    Waiting,
    /// Part of the cluster, with nothing to do.
    Ready,
    /// Transcoding for the cluster.
    Working,
    /// The cluster does not answer.
    Unreachable,
    /// Taken out of the cluster by somebody there.
    Removed,
}

struct Process {
    child: Child,
    /// Open for as long as the helper is to run.
    stdin: Option<ChildStdin>,
    server: String,
}

static PROCESS: Mutex<Option<Process>> = Mutex::new(None);

fn process() -> MutexGuard<'static, Option<Process>> {
    PROCESS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn membership_file() -> PathBuf {
    host::config_dir().join("helper.json")
}

fn work_dir() -> PathBuf {
    host::cache_dir().join("helper")
}

fn state_file() -> PathBuf {
    work_dir().join("state.json")
}

fn log_file() -> PathBuf {
    host::config_dir().join("helper.log")
}

fn membership() -> Option<Membership> {
    serde_json::from_slice(&std::fs::read(membership_file()).ok()?).ok()
}

fn membership_at(server: &str) -> Option<Membership> {
    membership().filter(|membership| membership.server == server)
}

/// What the helper wrote about itself, as a standing.
fn standing_of(state: &str) -> Standing {
    #[derive(Deserialize)]
    struct State {
        state: String,
        #[serde(default)]
        running: u32,
    }
    match serde_json::from_str::<State>(state) {
        Ok(state) => match state.state.as_str() {
            "waiting" => Standing::Waiting,
            "ready" if state.running > 0 => Standing::Working,
            "ready" => Standing::Ready,
            "removed" => Standing::Removed,
            _ => Standing::Unreachable,
        },
        Err(_) => Standing::Starting,
    }
}

fn is_running_for(server: &str) -> bool {
    process().as_mut().is_some_and(|process| process.server == server && matches!(process.child.try_wait(), Ok(None)))
}

fn spawn(membership: &Membership) -> Result<Process> {
    let program = program().ok_or_else(|| Error::Server("this app came without a server".into()))?;
    let work = work_dir();
    std::fs::create_dir_all(&work).map_err(|source| io_error(&work, source))?;
    // What an earlier run said about itself says nothing about this one.
    let _ = std::fs::remove_file(state_file());
    let log = std::fs::File::create(log_file()).map_err(|source| io_error(&log_file(), source))?;
    let errors = log.try_clone().map_err(|source| io_error(&log_file(), source))?;
    let mut command = Command::new(&program);
    command
        .env("APP_ISTER_MODE", "agent")
        .env("APP_ISTER_AGENT_SERVER", &membership.server)
        .env("APP_ISTER_AGENT_TOKEN", &membership.token)
        .env("APP_ISTER_AGENT_WORKDIR", work.join("runs"))
        .env("APP_ISTER_AGENT_STATEFILE", state_file())
        .env("APP_ISTER_AGENT_STOPWITHSTDIN", "true")
        .stdin(Stdio::piped())
        .stdout(log)
        .stderr(errors);
    if let Some(directory) = program.parent() {
        if directory.join(executable("ffmpeg")).is_file() {
            command.env("FFMPEG_DIR", directory);
        }
        command.current_dir(directory);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|source| io_error(&program, source))?;
    let stdin = child.stdin.take();
    Ok(Process { child, stdin, server: membership.server.clone() })
}

/// Whether the program that helps runs now.
pub fn is_running() -> bool {
    process().as_mut().is_some_and(|process| matches!(process.child.try_wait(), Ok(None)))
}

/// Stops helping, when the app closes or the computer leaves the cluster.
/// Blocks for the moment that takes.
pub fn stop() {
    let Some(mut process) = process().take() else {
        return;
    };
    // Its standard input ending is what the helper stops at.
    drop(process.stdin.take());
    let deadline = Instant::now() + STOP_TIMEOUT;
    loop {
        match process.child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if Instant::now() > deadline => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let _ = process.child.kill();
    let _ = process.child.wait();
}

/// Starts helping the cluster at `server` when this computer was added to
/// it and the helper does not run yet. Another cluster's helper is stopped:
/// the computer helps the one the app is connected to.
fn start_for(server: &str) -> Result<bool> {
    let Some(membership) = membership_at(server) else {
        return Ok(false);
    };
    if is_running_for(server) {
        return Ok(true);
    }
    stop();
    *process() = Some(spawn(&membership)?);
    Ok(true)
}

impl Session {
    fn cluster(&self) -> Result<IsterServer> {
        self.server()
            .and_then(|server| server.as_ister().cloned())
            // The server of this computer has the computer already.
            .filter(|server| !crate::local_server::is_address(server.api_url()))
            .ok_or_else(|| Error::Server(gettext("Not connected to an Ister server to help.")))
    }

    /// Whether this computer can be added to the connected server: the app
    /// came with the program for it, and the server is an Ister cluster.
    pub fn can_help_transcode(&self) -> bool {
        program().is_some() && self.cluster().is_ok()
    }

    /// Where this computer stands with the connected cluster.
    pub fn helper_standing(&self) -> Standing {
        let Ok(cluster) = self.cluster() else {
            return Standing::NotAdded;
        };
        if membership_at(cluster.api_url()).is_none() {
            return Standing::NotAdded;
        }
        if !is_running_for(cluster.api_url()) {
            // It ends by itself only when the cluster took the computer out.
            return match std::fs::read_to_string(state_file()).map(|state| standing_of(&state)) {
                Ok(Standing::Removed) => Standing::Removed,
                _ => Standing::Unreachable,
            };
        }
        std::fs::read_to_string(state_file()).map_or(Standing::Starting, |state| standing_of(&state))
    }

    /// Adds this computer to the connected cluster and starts helping. For
    /// somebody who is no administrator there, the help begins once an
    /// administrator lets the computer in.
    pub async fn help_transcode(&self) -> Result<()> {
        let cluster = self.cluster()?;
        let server = cluster.api_url().to_owned();
        if membership_at(&server).is_none() {
            let name = host::platform().device_name.clone();
            let added =
                runtime::run(async move { cluster.add_computer(&name, std::env::consts::OS).await }).await?;
            let membership = Membership { server: server.clone(), id: added.computer.id, token: added.token };
            let text = serde_json::to_vec(&membership).unwrap_or_default();
            write_private(&membership_file(), &text).map_err(|source| io_error(&membership_file(), source))?;
        }
        start_for(&server).map(drop)
    }

    /// Takes this computer out of the connected cluster again.
    pub async fn stop_helping_transcode(&self) -> Result<()> {
        let cluster = self.cluster()?;
        let Some(membership) = membership_at(cluster.api_url()) else {
            return Ok(());
        };
        stop();
        let id = membership.id.clone();
        let removed = runtime::run(async move { cluster.remove_computer(&id).await }).await;
        // Gone there already (an administrator removed it) is as good as removed.
        match removed {
            Ok(()) | Err(Error::Status { .. }) | Err(Error::Server(_)) => {}
            Err(other) => return Err(other),
        }
        std::fs::remove_file(membership_file()).map_err(|source| io_error(&membership_file(), source))
    }

    /// Goes on helping the connected cluster when this computer was added to
    /// it before: called once the app is connected.
    pub fn resume_helping_transcode(&self) {
        let Ok(cluster) = self.cluster() else {
            return;
        };
        if program().is_none() {
            return;
        }
        if let Err(err) = start_for(cluster.api_url()) {
            log::warn!("Could not start helping {}: {err}", cluster.api_url());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_helper_writes_is_read_as_a_standing() {
        assert_eq!(standing_of(r#"{"running":0,"state":"waiting"}"#), Standing::Waiting);
        assert_eq!(standing_of(r#"{"running":0,"state":"ready"}"#), Standing::Ready);
        assert_eq!(standing_of(r#"{"running":2,"state":"ready"}"#), Standing::Working);
        assert_eq!(standing_of(r#"{"running":0,"state":"unreachable"}"#), Standing::Unreachable);
        assert_eq!(standing_of(r#"{"running":0,"state":"removed"}"#), Standing::Removed);
        // Half written, or not yet: it is still starting.
        assert_eq!(standing_of(""), Standing::Starting);
    }

    #[test]
    fn a_membership_is_of_one_cluster() {
        let membership = Membership { server: "https://a.example".into(), id: "c".into(), token: "t".into() };
        let text = serde_json::to_string(&membership).unwrap();
        assert_eq!(serde_json::from_str::<Membership>(&text).unwrap(), membership);
    }

    /// The whole way, with a real server: needs `GIRENS_ISTER_SERVER` to
    /// name one, with PostgreSQL and ffmpeg where it finds them, and
    /// folders of its own for what the app keeps (`XDG_CONFIG_HOME` and
    /// `XDG_CACHE_HOME` on Linux), because it sets the server up.
    ///
    ///     GIRENS_ISTER_SERVER=… cargo test -p girens-core -- --ignored a_real_computer
    #[test]
    #[ignore = "starts a real server and a helper for it"]
    fn a_real_computer_joins_and_is_ready() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let http = Session::http();
            let address = crate::local_server::start().await.unwrap();
            let setup = girens_ister::local::Setup {
                username: "tester".into(),
                password: "a password to test with".into(),
                name: "Tester".into(),
                secret: crate::local_server::setup_secret(),
            };
            let tokens = girens_ister::local::set_up(&http, &address, &setup).await.unwrap();

            // What `help_transcode` does with the session of the app.
            let wanted = serde_json::json!({"name": "this computer", "platform": std::env::consts::OS});
            let answer = http
                .post(&format!("{address}/computers"))
                .bearer_auth(&tokens.access)
                .json(&wanted)
                .send()
                .await
                .unwrap();
            assert!(answer.status().is_success());
            let added: girens_ister::computers::Added = serde_json::from_str(&answer.text().await.unwrap()).unwrap();
            let membership = Membership { server: address.clone(), id: added.computer.id, token: added.token };
            write_private(&membership_file(), &serde_json::to_vec(&membership).unwrap()).unwrap();

            assert!(start_for(&address).unwrap());
            // An administrator added it, so it is let in at once.
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                let standing = std::fs::read_to_string(state_file()).map_or(Standing::Starting, |state| standing_of(&state));
                if standing == Standing::Ready {
                    break;
                }
                assert!(is_running(), "the helper ended: {}", std::fs::read_to_string(log_file()).unwrap_or_default());
                assert!(Instant::now() < deadline, "the helper stays {standing:?}");
                tokio::time::sleep(Duration::from_millis(200)).await;
            }

            stop();
            assert!(!is_running());
            crate::local_server::stop();
        });
    }
}
