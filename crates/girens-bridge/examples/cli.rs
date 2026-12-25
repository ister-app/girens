//! A player without windows, to try the bridge by hand or from a script.
//! It reads one command a line:
//!
//! ```text
//! ister <address> <file>   sign in to an Ister server; the page to sign in
//!                          at is written to <file>
//! server <url> <token>     sign in to a Plex server by its address
//! sections | deck | items <section> | children <id> | search <text>
//! play <id> | pause | resume | seek <ms> | next | stop | volume <0-100>
//! keep <id> | unkeep <id> | sync | offline | play-offline <id>
//! sessions | follow | unfollow | send-pause | send-play | send-seek <ms>
//! state                    what plays, and the queue
//! quit                     say goodbye to the server before leaving
//! wait <seconds>
//! ```
//!
//! Settings and tokens last as long as the program runs; files go to
//! `$GIRENS_CLI_HOME` (default: a folder in the temporary directory).

use std::collections::HashMap;
use std::io::BufRead;
use std::sync::{Arc, Mutex};

use girens_bridge::{
    Bridge, BridgeError, Config, Device, Event, HostError, Item, KeyStore, Kind, Listener,
    PlayerEvent, RemoteControl, SettingsStore, Start,
};

#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl SettingsStore for Memory {
    fn read(&self, key: String) -> Option<String> {
        self.0.lock().unwrap().get(&key).cloned()
    }

    fn write(&self, key: String, value: String) {
        self.0.lock().unwrap().insert(key, value);
    }
}

impl KeyStore for Memory {
    fn lookup(&self, key: String) -> Result<Option<String>, HostError> {
        Ok(self.0.lock().unwrap().get(&key).cloned())
    }

    fn store(&self, key: String, _label: String, token: String) -> Result<(), HostError> {
        self.0.lock().unwrap().insert(key, token);
        Ok(())
    }

    fn clear(&self, key: String) -> Result<(), HostError> {
        self.0.lock().unwrap().remove(&key);
        Ok(())
    }
}

struct NoDisk;

impl Device for NoDisk {
    fn free_space(&self, _path: String) -> Option<u64> {
        None
    }
}

struct Print;

impl Listener for Print {
    fn event(&self, event: Event) {
        match event {
            Event::Message { text } => println!("message: {text}"),
            Event::Failure => println!("failure"),
            // Once a second is too much to read.
            Event::Player {
                event: PlayerEvent::Position { position_ms },
            } if position_ms % 5000 >= 1000 => {}
            Event::Player { event } => println!("player: {event:?}"),
            Event::Downloads { event } => println!("downloads: {event:?}"),
            Event::RemoteChanged => {}
        }
    }
}

fn line(item: &Item) -> String {
    let kind = format!("{:?}", item.kind).to_lowercase();
    format!("{:<8} {}  {}", kind, item.id, item.title)
}

async fn run(bridge: &Bridge, command: &str, rest: &[&str]) -> Result<(), BridgeError> {
    let first = rest.first().copied().unwrap_or_default().to_owned();
    match command {
        "ister" => {
            let login = bridge.start_ister_login(first).await?;
            match rest.get(1) {
                Some(file) => std::fs::write(file, &login.url).map_err(|err| {
                    BridgeError::Failed {
                        message: err.to_string(),
                    }
                })?,
                None => println!("sign in at {}", login.url),
            }
            bridge.finish_ister_login().await?;
            println!("signed in: {:?}", bridge.server().await?);
        }
        "server" => {
            let token = rest.get(1).copied().unwrap_or_default().to_owned();
            bridge.connect_url(first, token).await?;
            println!("connected: {:?}", bridge.server().await?);
        }
        "sections" => {
            for section in bridge.sections().await? {
                let kind = format!("{:?}", section.kind).to_lowercase();
                println!("{:<8} {}  {}", kind, section.id, section.title);
            }
        }
        "deck" => bridge.on_deck().await?.iter().for_each(|item| println!("{}", line(item))),
        "items" => {
            let page = bridge.section_items(first, None, 0, 20, None).await?;
            println!("{} of {}", page.items.len(), page.total);
            page.items.iter().for_each(|item| println!("{}", line(item)));
        }
        "children" => bridge
            .children(first)
            .await?
            .iter()
            .for_each(|item| println!("{}", line(item))),
        "search" => {
            for kind in [Kind::Movie, Kind::Show, Kind::Artist, Kind::Album, Kind::Track] {
                let found = bridge.search(rest.join(" "), kind, 5).await?;
                found.iter().for_each(|item| println!("{}", line(item)));
            }
        }
        "play" => bridge.play(first, false, Start::Beginning, false).await?,
        "pause" => bridge.pause().await?,
        "resume" => bridge.resume().await?,
        "seek" => bridge.seek_to(first.parse().unwrap_or(0)).await?,
        "next" => bridge.next().await?,
        "stop" => bridge.stop().await?,
        "volume" => bridge.set_volume(first.parse().unwrap_or(75)).await?,
        "keep" => {
            let kept = girens_bridge::Kept {
                id: first,
                converted: false,
                only_unwatched: false,
                max_items: None,
                height: None,
            };
            bridge.keep(kept).await?;
        }
        "unkeep" => bridge.stop_keeping(first).await?,
        "sync" => bridge.run_downloads().await?,
        "offline" => bridge
            .offline_items()
            .await?
            .iter()
            .for_each(|item| println!("{}", line(item))),
        "play-offline" => bridge.play_offline(first).await?,
        "sessions" => {
            let remote = bridge.remote_state().await?;
            for session in &remote.sessions {
                println!(
                    "session {}: {:?} on {:?}, paused {}, at {} ms, own {}, followed by {}",
                    session.id,
                    session.title,
                    session.device_name,
                    session.paused,
                    session.position_ms,
                    session.own,
                    session.followers,
                );
            }
            let devices: Vec<_> = remote.devices.iter().map(|device| &device.name).collect();
            println!("devices: {devices:?}, following {:?}", remote.following);
        }
        // The first session that is not of this player.
        "follow" | "send-pause" | "send-play" | "send-seek" => {
            let remote = bridge.remote_state().await?;
            let Some(other) = remote.sessions.iter().find(|session| !session.own) else {
                println!("nothing plays elsewhere");
                return Ok(());
            };
            let id = other.id.clone();
            match command {
                "follow" => bridge.follow(id).await?,
                "send-pause" => bridge.remote_control(id, RemoteControl::Pause).await?,
                "send-play" => bridge.remote_control(id, RemoteControl::Play).await?,
                _ => {
                    let position_ms = first.parse().unwrap_or(0);
                    bridge
                        .remote_control(id, RemoteControl::Seek { position_ms })
                        .await?;
                }
            }
        }
        "unfollow" => bridge.stop_following().await?,
        "quit" => bridge.shutdown().await?,
        "state" => {
            let state = bridge.player_state().await?;
            println!(
                "state: {:?}, playing {}, paused {}, at {} ms, volume {}, entry {} of {}",
                state.current.map(|item| item.title),
                state.playing,
                state.paused,
                state.position_ms,
                state.volume,
                state.queue_index + 1,
                state.queue.len(),
            );
            let audio: Vec<_> = state.audio_streams.iter().map(|stream| &stream.title).collect();
            println!("audio: {audio:?}");
        }
        "wait" => {
            tokio::time::sleep(std::time::Duration::from_secs(first.parse().unwrap_or(1))).await;
        }
        other => println!("unknown command: {other}"),
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let home = std::env::var_os("GIRENS_CLI_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("girens-cli"));
    let memory: Arc<Memory> = Arc::default();
    let bridge = Bridge::start(
        Config {
            config_dir: home.join("config").to_string_lossy().into_owned(),
            cache_dir: home.join("cache").to_string_lossy().into_owned(),
            version: env!("CARGO_PKG_VERSION").into(),
            device_name: "girens-cli".into(),
            languages: vec!["en".into()],
        },
        memory.clone(),
        memory,
        Arc::new(NoDisk),
        Arc::new(Print),
    )
    .expect("the core starts");
    bridge.prepare().await.expect("the core answers");

    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let mut words = line.split_whitespace();
        let Some(command) = words.next() else { continue };
        let rest: Vec<&str> = words.collect();
        println!("> {line}");
        if let Err(err) = run(&bridge, command, &rest).await {
            println!("error: {err:?}");
        }
    }
}
