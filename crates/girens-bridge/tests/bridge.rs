//! Uses the bridge as an application in another language would: from
//! threads of its own, against a mock server that answers with recorded
//! responses of a real Plex Media Server.
//!
//! There is one core per process, so this is one test that goes through
//! everything in turn.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use girens_bridge::{
    AccountKind, Bridge, BridgeError, Config, Device, Event, HostError, KeyStore, Kind, Listener,
    SettingsStore,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "test-token";

#[derive(Default)]
struct Settings(Mutex<HashMap<String, String>>);

impl SettingsStore for Settings {
    fn read(&self, key: String) -> Option<String> {
        self.0.lock().unwrap().get(&key).cloned()
    }

    fn write(&self, key: String, value: String) {
        self.0.lock().unwrap().insert(key, value);
    }
}

#[derive(Default)]
struct Keys(Mutex<HashMap<String, String>>);

impl KeyStore for Keys {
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

struct Disk;

impl Device for Disk {
    fn free_space(&self, _path: String) -> Option<u64> {
        None
    }
}

#[derive(Default)]
struct Heard(Mutex<Vec<Event>>);

impl Listener for Heard {
    fn event(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

fn fixture(name: &str) -> ResponseTemplate {
    let file = format!(
        "{}/../girens-plex/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let body = std::fs::read_to_string(&file).unwrap_or_else(|err| panic!("{file}: {err}"));
    ResponseTemplate::new(200).set_body_raw(body, "application/json")
}

async fn serve(mock: &MockServer, url_path: &str, name: &str) {
    Mock::given(method("GET"))
        .and(path(url_path))
        .respond_with(fixture(name))
        .mount(mock)
        .await;
}

fn start(
    home: &std::path::Path,
    settings: &Arc<Settings>,
    keys: &Arc<Keys>,
    heard: &Arc<Heard>,
) -> Result<Arc<Bridge>, BridgeError> {
    Bridge::start(
        Config {
            config_dir: home.join("config").to_string_lossy().into_owned(),
            cache_dir: home.join("cache").to_string_lossy().into_owned(),
            version: "0".into(),
            device_name: "test".into(),
            languages: vec!["nl-NL".into(), "en".into()],
        },
        settings.clone(),
        keys.clone(),
        Arc::new(Disk),
        heard.clone(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn an_application_signs_in_and_looks_around() {
    let home = std::env::temp_dir().join(format!("girens-bridge-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let (settings, keys, heard) = (Arc::default(), Arc::default(), Arc::default());
    let bridge = start(&home, &settings, &keys, &heard).unwrap();
    // There is one core per process.
    assert!(matches!(
        start(&home, &settings, &keys, &heard),
        Err(BridgeError::Stopped { .. })
    ));

    // Settings start from the defaults of the GNOME application, and what
    // changes goes to the store of the application.
    assert_eq!(bridge.setting("volume-level".into()).await.unwrap(), "75");
    bridge
        .set_setting("volume-level".into(), "40".into())
        .await
        .unwrap();
    assert_eq!(bridge.setting("volume-level".into()).await.unwrap(), "40");
    assert_eq!(settings.0.lock().unwrap()["volume-level"], "40");

    // Nobody is signed in yet.
    bridge.prepare().await.unwrap();
    assert!(!bridge.restore_account().await.unwrap());
    assert!(!bridge.connect_stored_server().await.unwrap());
    assert!(bridge.accounts().await.unwrap().is_empty());
    assert!(bridge.server().await.unwrap().is_none());
    assert!(matches!(
        bridge.sections().await,
        Err(BridgeError::NotConnected { .. })
    ));

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/"))
        .and(header("x-plex-token", TOKEN))
        .respond_with(fixture("server_root"))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/"))
        .respond_with(ResponseTemplate::new(401))
        .with_priority(10)
        .mount(&mock)
        .await;
    serve(&mock, "/library/sections", "library_sections").await;
    serve(&mock, "/library/onDeck", "on_deck").await;
    serve(&mock, "/library/sections/1/all", "section_movie_all").await;
    serve(&mock, "/library/metadata/1", "show_metadata").await;
    serve(&mock, "/library/metadata/1/children", "show_children").await;
    Mock::given(method("GET"))
        .and(path("/library/metadata/404"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(r#"{"MediaContainer":{"size":0}}"#, "application/json"),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/photo/:/transcode"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"picture".to_vec()))
        .mount(&mock)
        .await;

    // A wrong token is told apart from a server that is not there.
    assert!(matches!(
        bridge.connect_url(mock.uri(), "wrong".into()).await,
        Err(BridgeError::Unauthorized { .. })
    ));
    assert!(matches!(
        bridge.connect_url("http://127.0.0.1:1".into(), TOKEN.into()).await,
        Err(BridgeError::Network { .. })
    ));

    bridge.connect_url(mock.uri(), TOKEN.into()).await.unwrap();
    let server = bridge.server().await.unwrap().expect("a server is connected");
    assert!(server.id.starts_with("machineIdentifier-"));
    assert!(server.can_download);
    let accounts = bridge.accounts().await.unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].kind, AccountKind::Server);
    assert!(accounts[0].active);
    assert_eq!(accounts[0].server_url.as_deref(), Some(mock.uri().as_str()));
    // The token went to the keyring of the application, and nowhere else.
    assert!(keys.0.lock().unwrap().values().any(|token| token == TOKEN));
    let config = std::fs::read_to_string(home.join("config").join("config")).unwrap();
    assert!(!config.contains(TOKEN));

    let sections = bridge.sections().await.unwrap();
    assert!(sections.iter().any(|section| section.kind == Kind::Movie));
    assert!(!bridge.on_deck().await.unwrap().is_empty());
    let page = bridge
        .section_items("1".into(), None, 0, 3, None)
        .await
        .unwrap();
    assert!(page.total > 3);
    assert!(page.items.iter().all(|item| item.kind == Kind::Movie && item.playable));
    let show = bridge.item("1".into()).await.unwrap();
    assert_eq!(show.kind, Kind::Show);
    assert!(!show.playable);
    let seasons = bridge.children("1".into()).await.unwrap();
    assert!(seasons.iter().all(|season| season.kind == Kind::Season));
    assert!(matches!(
        bridge.item("404".into()).await,
        Err(BridgeError::NotFound { .. })
    ));

    // A picture is a file in the cache of the server.
    let picture = show.cover.clone().expect("the show has a cover");
    let file = bridge
        .cover(show.id.clone(), picture, 200, 300)
        .await
        .unwrap()
        .expect("the cover was downloaded");
    assert!(file.starts_with(&*home.join("cache").join(&server.id).to_string_lossy()));
    assert_eq!(std::fs::read(&file).unwrap(), b"picture");

    // Nothing plays, nothing is kept and no other player is known yet.
    let player = bridge.player_state().await.unwrap();
    assert!(player.current.is_none() && !player.playing && player.queue.is_empty());
    assert_eq!(player.volume, 40);
    assert!(bridge.kept().await.unwrap().is_empty());
    assert!(bridge.offline_items().await.unwrap().is_empty());
    assert!(!bridge.is_downloaded(show.id.clone()).await.unwrap());
    assert!(!bridge.downloads_busy().await.unwrap());
    assert!(matches!(
        bridge.play_offline(show.id.clone()).await,
        Err(BridgeError::NotFound { .. })
    ));
    let remote = bridge.remote_state().await.unwrap();
    assert!(remote.sessions.is_empty() && remote.following.is_none());
    assert!(!remote.can_follow && !remote.can_move);
    assert!(matches!(
        bridge.follow("nothing".into()).await,
        Err(BridgeError::NotFound { .. })
    ));

    // Calls come from any thread, many at once.
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let bridge = bridge.clone();
            std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap();
                runtime.block_on(async {
                    for _ in 0..10 {
                        assert!(!bridge.sections().await.unwrap().is_empty());
                        assert_eq!(bridge.setting("volume-level".into()).await.unwrap(), "40");
                    }
                });
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }

    // The next start continues where this one stopped.
    assert!(bridge.connect_stored_server().await.unwrap());

    // Signing out leaves nothing behind.
    bridge.remove_account(accounts[0].id.clone()).await.unwrap();
    assert!(bridge.accounts().await.unwrap().is_empty());
    assert!(bridge.server().await.unwrap().is_none());
    assert!(keys.0.lock().unwrap().is_empty());

    // Leaving tells the server, which has nothing to hear now.
    bridge.shutdown().await.unwrap();

    // Nothing of this was worth telling the user.
    let heard = heard.0.lock().unwrap();
    let told = |event: &Event| matches!(event, Event::Message { .. } | Event::Failure);
    assert!(!heard.iter().any(told), "{heard:?}");
    let _ = std::fs::remove_dir_all(&home);
}
