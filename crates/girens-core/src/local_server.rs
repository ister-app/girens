//! The Ister server that comes with the app, for someone who has no server:
//! started on this computer when it is needed and stopped with the app.
//!
//! The server is a program of its own beside the app. It brings its own
//! database and sign-in (its "standalone" mode), so nothing has to be
//! installed. It is given a pipe as its standard input and stops when that
//! closes: however the app ends, the server does not stay behind.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use girens_model::{Error, Result};
use serde::{Deserialize, Serialize};

use girens_ister::auth::Provider;
pub use girens_ister::local::{Library, Settings};

use crate::host;
use crate::i18n::gettext;
use crate::runtime;
use crate::session::Session;

/// Names the program of another place than beside the app: for developing,
/// and for a package that keeps its programs elsewhere.
const PROGRAM_VARIABLE: &str = "GIRENS_ISTER_SERVER";
/// A first start makes the database and its tables, on a slow disk too.
const START_TIMEOUT: Duration = Duration::from_secs(300);
/// The server lets the requests under way finish and stops its database.
const STOP_TIMEOUT: Duration = Duration::from_secs(45);
const LOG_LIMIT: u64 = 4 * 1024 * 1024;

/// What stays the same between runs: an account remembers the address of
/// its server, so the port must not change.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Facts {
    port: u16,
    management_port: u16,
    /// What the server asks of whoever sets it up; only this app knows it.
    secret: String,
}

struct Process {
    child: Child,
    /// Open for as long as the server is to run.
    stdin: Option<ChildStdin>,
}

static PROCESS: Mutex<Option<Process>> = Mutex::new(None);

fn process() -> MutexGuard<'static, Option<Process>> {
    PROCESS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn executable(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Where the server can be beside an app at `app`: next to it (Windows, a
/// build tree), in `libexec` of the same prefix (Linux), or among the
/// helpers of an application bundle (macOS).
fn candidates(app: &Path) -> Vec<PathBuf> {
    let name = executable("ister-server");
    let Some(directory) = app.parent() else {
        return Vec::new();
    };
    let mut found = vec![directory.join(&name), directory.join("ister-server").join(&name)];
    if let Some(prefix) = directory.parent() {
        found.push(prefix.join("libexec").join("girens").join(&name));
        found.push(prefix.join("Helpers").join(&name));
    }
    found
}

/// The server that came with the app, when one did.
pub fn program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os(PROGRAM_VARIABLE).map(PathBuf::from) {
        return named.is_file().then_some(named);
    }
    let app = std::env::current_exe().ok()?;
    candidates(&app).into_iter().find(|path| path.is_file())
}

/// Where the server keeps its database and everything else.
pub fn data_dir() -> PathBuf {
    host::config_dir().join("server")
}

pub fn log_file() -> PathBuf {
    data_dir().join("server.log")
}

fn facts_file() -> PathBuf {
    host::config_dir().join("local-server.json")
}

fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

pub(crate) fn io_error(path: &Path, source: std::io::Error) -> Error {
    Error::Io { path: path.display().to_string(), source }
}

/// The facts kept from the first run, or new ones for a first run.
fn facts() -> Result<Facts> {
    let file = facts_file();
    if let Some(facts) = std::fs::read(&file).ok().and_then(|text| serde_json::from_slice::<Facts>(&text).ok()) {
        return Ok(facts);
    }
    let mut secret = [0u8; 24];
    getrandom::fill(&mut secret).map_err(|error| Error::Server(format!("no random numbers: {error}")))?;
    let facts = Facts {
        port: free_port().map_err(|source| io_error(&file, source))?,
        management_port: free_port().map_err(|source| io_error(&file, source))?,
        secret: secret.iter().map(|byte| format!("{byte:02x}")).collect(),
    };
    if let Some(directory) = file.parent() {
        std::fs::create_dir_all(directory).map_err(|source| io_error(directory, source))?;
    }
    let text = serde_json::to_vec_pretty(&facts).unwrap_or_default();
    write_private(&file, &text).map_err(|source| io_error(&file, source))?;
    Ok(facts)
}

pub(crate) fn write_private(file: &Path, text: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(file)?.write_all(text)
}

/// The address of the server on this computer, whether it runs or not.
/// `None` before its first run.
pub fn address() -> Option<String> {
    let text = std::fs::read(facts_file()).ok()?;
    let facts: Facts = serde_json::from_slice(&text).ok()?;
    Some(address_of(&facts))
}

fn address_of(facts: &Facts) -> String {
    format!("http://127.0.0.1:{}", facts.port)
}

/// Where other devices in the house reach the server of this computer:
/// its address on the network the computer reaches the world through.
/// `None` without a network, or before the first run.
pub fn network_address() -> Option<String> {
    let text = std::fs::read(facts_file()).ok()?;
    let facts: Facts = serde_json::from_slice(&text).ok()?;
    // Nothing is sent: connecting a socket without connections only makes
    // the system choose the address it would send from.
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let own = socket.local_addr().ok()?.ip();
    (!own.is_loopback() && !own.is_unspecified()).then(|| format!("http://{own}:{}", facts.port))
}

/// Whether `url`, the address an account remembers, is the server of this
/// computer.
pub fn is_address(url: &str) -> bool {
    address().is_some_and(|own| url.trim_end_matches('/') == own)
}

/// What the server is asked for when it is set up.
pub fn setup_secret() -> Option<String> {
    let text = std::fs::read(facts_file()).ok()?;
    serde_json::from_slice::<Facts>(&text).ok().map(|facts| facts.secret)
}

pub fn is_running() -> bool {
    process().as_mut().is_some_and(|process| matches!(process.child.try_wait(), Ok(None)))
}

/// The last lines of the log, for an error that says why the server stopped.
fn log_tail() -> String {
    let text = std::fs::read(log_file()).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<&str> = text.lines().rev().take(8).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

/// The log of the last runs, started anew when it grew too long.
fn open_log() -> std::io::Result<std::fs::File> {
    let file = log_file();
    let long = std::fs::metadata(&file).is_ok_and(|meta| meta.len() > LOG_LIMIT);
    std::fs::OpenOptions::new().create(true).append(!long).write(true).truncate(long).open(file)
}

fn spawn(program: &Path, facts: &Facts) -> Result<Process> {
    let data = data_dir();
    std::fs::create_dir_all(&data).map_err(|source| io_error(&data, source))?;
    let log = open_log().map_err(|source| io_error(&log_file(), source))?;
    let errors = log.try_clone().map_err(|source| io_error(&log_file(), source))?;
    let mut command = Command::new(program);
    command
        .env("APP_ISTER_MODE", "standalone")
        .env("APP_ISTER_STANDALONE_DATADIR", &data)
        .env("APP_ISTER_STANDALONE_STOPWITHSTDIN", "true")
        .env("APP_ISTER_IDP_SETUPSECRET", &facts.secret)
        .env("SERVER_PORT", facts.port.to_string())
        .env("MANAGEMENT_SERVER_PORT", facts.management_port.to_string())
        .stdin(Stdio::piped())
        .stdout(log)
        .stderr(errors);
    if let Some(directory) = program.parent() {
        // The tools that came with the server, where they did.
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
    let mut child = command.spawn().map_err(|source| io_error(program, source))?;
    let stdin = child.stdin.take();
    Ok(Process { child, stdin })
}

/// Starts the server when it does not run yet and waits until it answers.
/// Gives its address.
pub async fn start() -> Result<String> {
    let program = program().ok_or_else(|| Error::Server("this app came without a server".into()))?;
    let facts = facts()?;
    let address = address_of(&facts);
    if !is_running() {
        let started = spawn(&program, &facts)?;
        *process() = Some(started);
    }
    wait_until_ready(&address).await?;
    Ok(address)
}

/// Waits until the server at `address` answers: after a start, and after it
/// started anew with other settings.
pub async fn wait_until_ready(address: &str) -> Result<()> {
    let http = girens_model::net::client_builder().build().unwrap_or_default();
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if !is_running() {
            *process() = None;
            return Err(Error::Server(format!("the server stopped while starting:\n{}", log_tail())));
        }
        if girens_ister::auth::discover(&http, address).await.is_ok() {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(Error::Server(format!("the server does not answer:\n{}", log_tail())));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Lets the server finish what it is doing and stop. Blocks for as long as
/// that takes; call it when the app closes.
pub fn stop() {
    let Some(mut process) = process().take() else {
        return;
    };
    // Its standard input ending is what the server stops at.
    drop(process.stdin.take());
    let deadline = Instant::now() + STOP_TIMEOUT;
    loop {
        match process.child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if Instant::now() > deadline => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    log::warn!("The local server did not stop in time; ending it");
    let _ = process.child.kill();
    let _ = process.child.wait();
}

/// A server on this computer as far as the app knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalServer {
    pub address: String,
    /// Whether nobody has an account there yet: the first one is to be made.
    pub needs_setup: bool,
}

impl Session {
    /// Whether this app came with a server to run on this computer.
    pub fn has_local_server(&self) -> bool {
        program().is_some()
    }

    /// Starts the server of this computer and tells whether it is new.
    pub async fn start_local_server(&self) -> Result<LocalServer> {
        runtime::run(async move {
            let address = start().await?;
            let needs_setup = girens_ister::local::setup_needed(&Self::http(), &address).await?;
            Ok(LocalServer { address, needs_setup })
        })
        .await
    }

    /// Makes the first account of the server of this computer, its
    /// administrator, and signs in with it.
    pub async fn set_up_local_server(&self, username: String, password: String, name: String) -> Result<()> {
        let (address, well_known, provider, tokens) = runtime::run(async move {
            let address = start().await?;
            let http = Self::http();
            let well_known = girens_ister::auth::discover(&http, &address).await?;
            let setup = girens_ister::local::Setup { username, password, name, secret: setup_secret() };
            let tokens = girens_ister::local::set_up(&http, &well_known.api_url, &setup).await?;
            let provider = Provider::fetch(&http, &well_known.openid_url).await?;
            Ok::<_, Error>((address, well_known, provider, tokens))
        })
        .await?;
        self.remember_ister(address, well_known, provider, tokens).await
    }

    /// The connected server when it is the one of this computer.
    fn local_ister(&self) -> Result<girens_ister::IsterServer> {
        self.server()
            .and_then(|server| server.as_ister().cloned())
            .filter(|server| is_address(server.api_url()))
            .ok_or_else(|| Error::Server(gettext("Not connected to the server on this computer.")))
    }

    /// Whether the connected server is the one this app runs on this computer.
    pub fn is_on_local_server(&self) -> bool {
        self.local_ister().is_ok()
    }

    /// What the administrator chose for the server of this computer.
    pub async fn local_server_settings(&self) -> Result<Settings> {
        let server = self.local_ister()?;
        runtime::run(async move { server.local_settings().await }).await
    }

    /// Saves the settings and waits until the server runs with them.
    pub async fn save_local_server_settings(&self, mut settings: Settings) -> Result<()> {
        let server = self.local_ister()?;
        // Where other devices reach the server follows from the network this
        // computer is on now, so no interface has to remember to fill it in.
        settings.address = if settings.on_network { network_address() } else { None };
        runtime::run(async move {
            if server.save_local_settings(&settings).await? {
                // It stops answering first; asking at once would find the old one.
                tokio::time::sleep(Duration::from_secs(1)).await;
                wait_until_ready(server.api_url()).await?;
            }
            Ok(())
        })
        .await
    }

    /// Stops the server of this computer, when the app closes.
    pub fn stop_local_server(&self) {
        stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_looked_for_where_a_package_puts_it() {
        let found = candidates(Path::new("/app/bin/girens"));
        let name = executable("ister-server");
        assert!(found.contains(&Path::new("/app/bin").join(&name)));
        assert!(found.contains(&Path::new("/app/libexec/girens").join(&name)));
        assert!(found.contains(&Path::new("/app/Helpers").join(&name)));
        assert!(candidates(Path::new("/")).is_empty());
    }

    #[test]
    fn the_address_is_of_this_computer_and_stays() {
        let facts = Facts { port: 41234, management_port: 41235, secret: "s".into() };
        assert_eq!(address_of(&facts), "http://127.0.0.1:41234");
        let text = serde_json::to_string(&facts).unwrap();
        assert_eq!(serde_json::from_str::<Facts>(&text).unwrap(), facts);
    }

    /// The whole way, with a real server: needs `GIRENS_ISTER_SERVER` to
    /// name one, with PostgreSQL and ffmpeg where it finds them.
    ///
    ///     GIRENS_ISTER_SERVER=… cargo test -p girens-core -- --ignored a_real_server
    #[test]
    #[ignore = "needs a server program with PostgreSQL"]
    fn a_real_server_starts_is_set_up_and_stops() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let http = Session::http();
            let address = start().await.unwrap();
            assert!(is_running());
            assert!(is_address(&address));
            assert!(girens_ister::local::setup_needed(&http, &address).await.unwrap());

            let setup = girens_ister::local::Setup {
                username: "tester".into(),
                password: "a password to test with".into(),
                name: "Tester".into(),
                secret: setup_secret(),
            };
            let tokens = girens_ister::local::set_up(&http, &address, &setup).await.unwrap();
            assert!(!tokens.access.is_empty());
            assert!(!girens_ister::local::setup_needed(&http, &address).await.unwrap());
            // A second administrator cannot be made this way.
            assert!(girens_ister::local::set_up(&http, &address, &setup).await.is_err());

            stop();
            assert!(!is_running());
            // The same server is there again, with what it knew.
            assert_eq!(start().await.unwrap(), address);
            assert!(!girens_ister::local::setup_needed(&http, &address).await.unwrap());
            stop();
        });
    }
}
