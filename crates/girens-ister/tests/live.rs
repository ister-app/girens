//! Tests against a real server; run them with
//! `ISTER_URL=localhost:8080 ISTER_USER=ister ISTER_PASSWORD=ister cargo test -p girens-ister -- --ignored`.
//!
//! The password is traded for tokens directly, which only a development
//! provider allows; Girens itself signs in through the browser.
//!
//! CI (`.github/workflows/server-e2e.yml`) runs them against the test
//! environment of the chart, whose stand-in for a provider hands out tokens
//! by scope and is known by another address inside the cluster than outside:
//! `ISTER_TOKEN_URL=http://localhost:18081/default/token ISTER_TOKEN_HOST=mock-oidc:8080
//! ISTER_SCOPE=ister-admin`, next to `ISTER_URL=localhost:8080/api`.

use std::sync::Arc;

use girens_ister::auth::{self, Provider, Tokens};
use girens_ister::IsterServer;
use girens_model::model::ItemKind;
use girens_model::PlaybackState;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The provider and tokens of the stand-in of the chart's test environment.
/// Its tokens carry the address they were asked at, which has to be the one
/// the server knows it by. It gives no refresh token, without which there is
/// no session: a provider of our own passes the token on with one. The token
/// lasts an hour, so that provider is not asked again.
async fn sign_in_at_the_stand_in(token_url: &str) -> (Provider, Tokens) {
    let host = std::env::var("ISTER_TOKEN_HOST").unwrap_or_else(|_| "mock-oidc:8080".into());
    let scope = std::env::var("ISTER_SCOPE").unwrap_or_else(|_| "ister-admin".into());
    let mut answer: serde_json::Value = reqwest::Client::new()
        .post(token_url)
        .header("Host", host)
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", "ci"),
            ("client_secret", "ci-secret"),
            ("scope", scope.as_str()),
        ])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    answer["refresh_token"] = "of-the-stand-in".into();
    let passes_on = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(&passes_on)
        .await;
    let provider = Provider {
        authorization_endpoint: passes_on.uri(),
        token_endpoint: passes_on.uri(),
        revocation_endpoint: None,
        device_authorization_endpoint: None,
    };
    let tokens = auth::refresh(&girens_model::http::Client::new(), &provider, "of-the-stand-in").await.unwrap();
    (provider, tokens)
}

async fn sign_in_with_a_password(http: &girens_model::http::Client, openid_url: &str) -> (Provider, Tokens) {
    // An address without a user is a mistake, not a reason to pass.
    let user = std::env::var("ISTER_USER").expect("ISTER_USER next to ISTER_URL");
    let password = std::env::var("ISTER_PASSWORD").expect("ISTER_PASSWORD next to ISTER_URL");
    let provider = Provider::fetch(http, openid_url).await.unwrap();
    let form = [
        ("grant_type", "password"),
        ("client_id", "ister"),
        ("username", user.as_str()),
        ("password", password.as_str()),
        ("scope", "openid"),
    ];
    let answer: serde_json::Value = http
        .post(&provider.token_endpoint)
        .form(&form)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let refresh = answer["refresh_token"].as_str().unwrap();
    let tokens = auth::refresh(http, &provider, refresh).await.unwrap();
    (provider, tokens)
}

async fn connect() -> Option<IsterServer> {
    connect_as("6f1c2a0e-0000-4000-8000-00000000abcd").await
}

async fn connect_as(device: &str) -> Option<IsterServer> {
    let address = std::env::var("ISTER_URL").ok()?;
    let http = girens_model::http::Client::new();
    let well_known = auth::discover(&http, &address).await.unwrap();
    let (provider, tokens) = match std::env::var("ISTER_TOKEN_URL") {
        Ok(token_url) => sign_in_at_the_stand_in(&token_url).await,
        Err(_) => sign_in_with_a_password(&http, &well_known.openid_url).await,
    };
    let server = IsterServer::connect(
        http,
        well_known,
        provider,
        tokens,
        girens_ister::Player {
            languages: vec!["nld".into()],
            labels: girens_ister::Labels::default(),
            device: device.into(),
        },
        Arc::new(|_| {}),
    )
    .await
    .unwrap();
    // `ISTER_RECORD=<dir>` renews the test data of `tests/server.rs`.
    if let Ok(dir) = std::env::var("ISTER_RECORD") {
        server.record_into(std::path::Path::new(&dir));
    }
    Some(server)
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD"]
async fn browse_a_real_server() {
    let Some(server) = connect().await else {
        return;
    };
    println!("{} as {:?}", server.machine_identifier(), server.user());
    let sections = server.sections().await.unwrap();
    assert!(!sections.is_empty());
    for section in &sections {
        let page = server.section_items(section.key, 0, 50, None).await.unwrap();
        println!("{} ({:?}): {} of {}", section.title, section.kind, page.items.len(), page.total);
        let Some(first) = page.items.first() else {
            continue;
        };
        let item = server.item(first.rating_key).await.unwrap();
        assert_eq!(item.title, first.title);
        match section.kind {
            ItemKind::Show => {
                let seasons = server.children(item.rating_key).await.unwrap();
                let episodes = server.children(seasons[0].rating_key).await.unwrap();
                let all = server.all_leaves(item.rating_key).await.unwrap();
                println!("  {}: {} seasons, {} episodes in the first, {} in all; watched {:?}/{:?}",
                    item.title, seasons.len(), episodes.len(), all.len(), item.viewed_leaf_count, item.leaf_count);
                let episode = server.item(episodes[0].rating_key).await.unwrap();
                println!("  {} {:?} {:?} thumb {:?}", episode.title, episode.season_episode(), episode.duration, episode.thumb);
                let season = server.item(seasons[0].rating_key).await.unwrap();
                assert_eq!(season.kind, ItemKind::Season);
            }
            // Books and podcasts are looked at below.
            ItemKind::Artist if !section.key.as_str().starts_with("artist-") => {}
            ItemKind::Artist => {
                let albums = server.children(item.rating_key).await.unwrap();
                let tracks = server.children(albums[0].rating_key).await.unwrap();
                let all = server.all_leaves(item.rating_key).await.unwrap();
                println!("  {}: {} albums, {} tracks on the first, {} in all", item.title, albums.len(), tracks.len(), all.len());
                let every_album = server.section_albums(section.key).await.unwrap();
                assert!(every_album.len() >= albums.len());
                let discover = server.artist_discover(item.rating_key, 10).await.unwrap();
                println!("  most played {}, last played {}, rated {}, added {}, appears on {}",
                    discover.most_played.len(), discover.recently_played.len(), discover.highest_rated.len(),
                    discover.recently_added.len(), discover.appears_on.len());
                assert!(!discover.recently_added.is_empty());
                assert!(discover.recently_added.iter().all(|track| track.kind == ItemKind::Track));
                assert!(server.artist_discover(albums[0].rating_key, 10).await.unwrap().is_empty());
                // A list plays as a queue in its own order, from the track that was chosen.
                let second = &discover.recently_added[1];
                let queue = server
                    .create_artist_list_play_queue(item.rating_key, girens_model::ArtistList::RecentlyAdded, second.rating_key)
                    .await
                    .unwrap();
                let at = queue.selected_index().unwrap();
                assert_eq!(queue.items[at].rating_key, second.rating_key);
                let order: Vec<_> = queue.items.iter().map(|track| track.rating_key).collect();
                let listed: Vec<_> = discover.recently_added.iter().map(|track| track.rating_key).collect();
                assert_eq!(order[..listed.len().min(order.len())], listed[..listed.len().min(order.len())]);
                let track = server.item(tracks[0].rating_key).await.unwrap();
                println!("  {} by {:?} on {:?}: {}", track.title, track.grandparent_title, track.parent_title,
                    server.stream_url(&track, true, false).unwrap().split("token=").next().unwrap());
            }
            _ => {
                let part = item.parts().next().unwrap();
                println!("  {} ({:?}): {} streams, cover {:?}", item.title, item.year, part.streams.len(),
                    item.thumb.as_deref().map(|thumb| server.image_url(thumb, 200, 300).split("token=").next().unwrap().to_owned()));
            }
        }
    }
    // A book to listen to, when the server has one.
    if let Some(books) = sections.iter().find(|section| section.key.as_str().starts_with("book-")) {
        let listed = server.section_items(books.key, 0, 50, None).await.unwrap();
        if let Some(book) = listed.items.first() {
            let book = server.item(book.rating_key).await.unwrap();
            let chapters = server.children(book.rating_key).await.unwrap();
            let chapter = server.item(chapters[0].rating_key).await.unwrap();
            println!("  {} by {:?}: {} chapters, first {:?} ({:?} ms)", book.title, book.parent_title,
                chapters.len(), chapter.title, chapter.duration);
            let queue = server.create_play_queue(&book, Some(&chapters[1]), false).await.unwrap();
            let index = queue.selected_index().unwrap();
            assert_eq!(queue.items[index].rating_key, chapters[1].rating_key);
            let master = reqwest::get(server.stream_url(&chapter, true, false).unwrap()).await.unwrap();
            assert!(master.status().is_success());
        }
    }
    // A podcast, when the server has one with episodes it fetched.
    if let Some(podcasts) = sections.iter().find(|section| section.key.as_str().starts_with("podcast-")) {
        let listed = server.section_items(podcasts.key, 0, 50, None).await.unwrap();
        if let Some(podcast) = listed.items.first() {
            let podcast = server.item(podcast.rating_key).await.unwrap();
            let episodes = server.children(podcast.rating_key).await.unwrap();
            println!("  {}: {} episodes, first {:?}", podcast.title, episodes.len(),
                episodes.first().map(|episode| &episode.title));
            if let Some(first) = episodes.first() {
                assert_eq!(Some(episodes.len() as u32), podcast.leaf_count);
                let episode = server.item(first.rating_key).await.unwrap();
                assert_eq!(episode.kind, ItemKind::Track);
                let queue = server.create_play_queue(&podcast, Some(first), false).await.unwrap();
                let index = queue.selected_index().unwrap();
                assert_eq!(queue.items[index].rating_key, first.rating_key);
                let master = reqwest::get(server.stream_url(&episode, true, false).unwrap()).await.unwrap();
                assert!(master.status().is_success(), "{}", master.status());
            }
        }
    }
    println!("recently added: {}", server.recently_added().await.unwrap().len());
    println!("on deck: {}", server.on_deck().await.unwrap().len());
    println!("playlists: {}", server.playlists().await.unwrap().len());
    for kind in [ItemKind::Movie, ItemKind::Show, ItemKind::Album, ItemKind::Track] {
        println!("search {kind:?}: {}", server.search("a", kind, 10).await.unwrap().len());
    }
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; changes what was watched"]
async fn play_and_mark_on_a_real_server() {
    let Some(server) = connect().await else {
        return;
    };
    let sections = server.sections().await.unwrap();
    let movies = sections.iter().find(|section| section.kind == ItemKind::Movie).unwrap();
    let movie = server.section_items(movies.key, 0, 5, None).await.unwrap().items.remove(0);

    let queue = server.create_play_queue(&movie, None, false).await.unwrap();
    let playing = &queue.items[queue.selected_index().unwrap_or(0)];
    assert_eq!(playing.rating_key, movie.rating_key);
    let loaded = server.item(movie.rating_key).await.unwrap();
    let url = server.stream_url(&loaded, true, false).unwrap();
    let master = reqwest::get(&url).await.unwrap();
    assert!(master.status().is_success(), "{}", master.status());
    assert!(master.text().await.unwrap().starts_with("#EXTM3U"));

    server.mark_watched(movie.rating_key).await.unwrap();
    assert!(server.item(movie.rating_key).await.unwrap().is_watched());
    server.mark_unwatched(movie.rating_key).await.unwrap();
    let cleared = server.item(movie.rating_key).await.unwrap();
    assert!(!cleared.is_watched());
    assert_eq!(cleared.view_offset, 0);

    server.rate(movie.rating_key, 8.0).await.unwrap();
    assert_eq!(server.item(movie.rating_key).await.unwrap().user_rating, Some(8.0));
    server.rate(movie.rating_key, 0.0).await.unwrap();
    assert_eq!(server.item(movie.rating_key).await.unwrap().user_rating, None);

    // A show plays from the chosen episode on, and can be reshuffled.
    let shows = sections.iter().find(|section| section.kind == ItemKind::Show).unwrap();
    let show = server.section_items(shows.key, 0, 5, None).await.unwrap().items.remove(0);
    let episodes = server.all_leaves(show.rating_key).await.unwrap();
    let queue = server.create_play_queue(&episodes[3], None, false).await.unwrap();
    let index = queue.selected_index().unwrap();
    assert_eq!(queue.items[index].rating_key, episodes[3].rating_key);
    assert_eq!(queue.items[index + 1].rating_key, episodes[4].rating_key);
    let again = server.refresh_play_queue(queue.id).await.unwrap();
    assert_eq!(again.items.len(), queue.items.len());
    let shuffled = server.shuffle_play_queue(queue.id, true).await.unwrap();
    assert!(shuffled.shuffled);

    // A whole show is marked episode by episode.
    server.mark_watched(show.rating_key).await.unwrap();
    let watched = server.item(show.rating_key).await.unwrap();
    assert_eq!(watched.viewed_leaf_count, watched.leaf_count);
    assert!(watched.is_watched());
    server.mark_unwatched(show.rating_key).await.unwrap();
    assert_eq!(server.item(show.rating_key).await.unwrap().viewed_leaf_count, Some(0));

    // The server keeps a position from a minute in until a minute before
    // the end, which only the episodes of the test data are long enough for.
    let playing = &queue.items[index];
    server.update_timeline(playing, 70_000, PlaybackState::Playing, None, &Default::default()).await.unwrap();
    server.update_timeline(playing, 75_000, PlaybackState::Stopped, None, &Default::default()).await.unwrap();
    let resumed = server.item(playing.rating_key).await.unwrap();
    assert_eq!(resumed.view_offset, 75_000);
    assert!(server.on_deck().await.unwrap().iter().any(|item| item.rating_key == playing.rating_key));
    server.mark_unwatched(playing.rating_key).await.unwrap();
    assert_eq!(server.item(playing.rating_key).await.unwrap().view_offset, 0);
}

async fn told<T: serde::de::DeserializeOwned>(
    subscription: &mut girens_ister::live::Subscription<T>,
) -> girens_ister::live::Update<T> {
    tokio::time::timeout(std::time::Duration::from_secs(15), subscription.next())
        .await
        .expect("the server tells in time")
        .expect("the subscription is not refused")
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; registers a device and plays"]
async fn devices_commands_and_playing_along_on_a_real_server() {
    use girens_ister::live::Update;
    use girens_ister::remote::{CommandKind, Control, DeviceCommandKind, Followed, Repeat, Report};

    // A device of its own: the server remembers for a minute that a device
    // has no name, which the other tests, that play without registering
    // theirs, would have it do.
    let Some(server) = connect_as("6f1c2a0e-0000-4000-8000-00000000abce").await else {
        return;
    };
    let own = server.device_id().unwrap().to_owned();
    // What an earlier run that broke off left behind.
    server.remove_device(&own).await.unwrap();
    let device = server.register_device("Girens test").await.unwrap();
    assert_eq!((device.id.as_str(), device.name.as_str()), (own.as_str(), "Girens test"));
    assert!(server.ping_device().await.unwrap());
    server.rename_device(&own, "Girens renamed").await.unwrap();
    // Registering again keeps the name the user gave.
    assert_eq!(server.register_device("Girens test").await.unwrap().name, "Girens renamed");
    let devices = server.devices().await.unwrap();
    let listed = devices.iter().find(|device| device.id == own).unwrap();
    assert!(listed.online);
    assert_eq!(listed.name, "Girens renamed");

    assert!(server.sync_clock().await);
    let server_time = server.server_time(std::time::Duration::ZERO).unwrap();
    assert!(server_time > 1.7e12);

    // Something plays, and says how loud and where it is.
    let sections = server.sections().await.unwrap();
    let shows = sections.iter().find(|section| section.kind == ItemKind::Show).unwrap();
    let show = server.section_items(shows.key, 0, 5, None).await.unwrap().items.remove(0);
    let episodes = server.all_leaves(show.rating_key).await.unwrap();
    let queue = server.create_play_queue(&episodes[1], None, false).await.unwrap();
    let playing = &queue.items[queue.selected_index().unwrap()];

    let mut sessions = server.watch_sessions().await;
    assert_eq!(told(&mut sessions).await, Update::Resumed);
    let report = Report {
        volume: Some(40),
        repeat: Some(Repeat::One),
        sampled: Some(std::time::Instant::now()),
        ..Default::default()
    };
    server.update_timeline(playing, 70_000, PlaybackState::Playing, None, &report).await.unwrap();
    let session = loop {
        let Update::Item(list) = told(&mut sessions).await else {
            continue;
        };
        if let Some(session) = list.into_iter().find(|session| session.queue == queue.id.as_str()) {
            break session;
        }
    };
    assert_eq!(session.entry_id(), playing.play_queue_item_id);
    assert_eq!(session.device_id.as_deref(), Some(own.as_str()));
    assert_eq!(session.device_name.as_deref(), Some("Girens renamed"));
    let knows_volume = server.knows_volume().await;
    println!("the server knows of the volume: {knows_volume}");
    assert_eq!(session.volume, knows_volume.then_some(40));
    assert_eq!(server.send_command(queue.id, &Control::Volume(30)).await.unwrap(), knows_volume);
    assert_eq!(session.repeat_mode, Some(Repeat::One));
    assert_eq!(session.anchor_position_ms, Some(70_000));
    assert!((session.anchor_server_time_ms.unwrap() - server_time).abs() < 60_000.0);
    assert!(session.controllable);
    assert_eq!(server.session_item(&session), Some(playing.rating_key));
    assert!(server.sessions().await.unwrap().iter().any(|other| other.queue == session.queue));

    // A command reaches whoever listens for the queue.
    let mut commands = server.watch_commands(queue.id).await;
    assert_eq!(told(&mut commands).await, Update::Resumed);
    // The server needs a moment to take the subscription.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(server.send_command(queue.id, &Control::Seek(90_000)).await.unwrap());
    let Update::Item(command) = told(&mut commands).await else {
        panic!("a command was expected");
    };
    assert_eq!((command.kind, command.position), (CommandKind::Seek, Some(90_000)));
    let next = queue.items[queue.selected_index().unwrap() + 1].play_queue_item_id.unwrap();
    assert!(server.send_command(queue.id, &Control::SkipTo(next)).await.unwrap());
    let Update::Item(command) = told(&mut commands).await else {
        panic!("a command was expected");
    };
    assert_eq!(command.kind, CommandKind::SkipToItem);
    assert_eq!(command.entry.as_deref(), next.as_str().split_once(':').map(|(_, entry)| entry));

    // Playing along, and being sent away.
    assert_eq!(server.follow(queue.id, true).await.unwrap(), Followed::Ok);
    let followers = server.followers(queue.id).await.unwrap();
    assert_eq!(followers.len(), 1);
    assert_eq!(followers[0].device_id, own);
    server.remove_follower(queue.id, &followers[0]).await.unwrap();
    let Update::Item(command) = told(&mut commands).await else {
        panic!("a command was expected");
    };
    assert_eq!(command.kind, CommandKind::StopFollow);
    assert_eq!(command.target_device_id.as_deref(), Some(own.as_str()));

    // A command for the device itself.
    let mut orders = server.watch_device().unwrap();
    assert_eq!(told(&mut orders).await, Update::Resumed);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(server.play_on(&own, &episodes[2], None).await.unwrap());
    let Update::Item(order) = told(&mut orders).await else {
        panic!("a command was expected");
    };
    assert_eq!(order.kind, DeviceCommandKind::PlayMedia);
    let started = server
        .play_queue_for(
            order.media_type.as_deref().unwrap(),
            order.media_id.as_deref().unwrap(),
            order.start_id.as_deref(),
        )
        .await
        .unwrap();
    let first = &started.items[started.selected_index().unwrap()];
    assert_eq!(first.rating_key, episodes[2].rating_key);
    assert!(server.take_over_on(&own, queue.id, 80_000).await.unwrap());
    let Update::Item(order) = told(&mut orders).await else {
        panic!("a command was expected");
    };
    assert_eq!(order.kind, DeviceCommandKind::TakeoverQueue);
    assert_eq!(order.queue.as_deref(), Some(queue.id.as_str()));
    assert_eq!(order.position, Some(80_000.0));

    // Who may see and control is read and written back as it was.
    let (sharing, _users) = server.sharing().await.unwrap();
    server.set_sharing(&sharing).await.unwrap();
    server.set_session_sharing(queue.id, Some("PRIVATE"), &[]).await.unwrap();
    server.set_session_sharing(queue.id, None, &[]).await.unwrap();

    assert!(server.send_command(queue.id, &Control::Stop).await.unwrap());
    server.update_timeline(playing, 75_000, PlaybackState::Stopped, None, &Default::default()).await.unwrap();
    server.mark_unwatched(playing.rating_key).await.unwrap();
    server.remove_device(&own).await.unwrap();
    assert!(!server.devices().await.unwrap().iter().any(|device| device.id == own));
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; writes down where a book is read"]
async fn read_books_and_comics_on_a_real_server() {
    use girens_ister::books::{Book, Format};

    let Some(server) = connect().await else {
        return;
    };

    async fn look_at(server: &IsterServer, book: &Book) {
        println!(
            "  {} (series {:?} #{:?}): listens {}, at {:?} ({:?}), finished {}, rtl {}",
            book.item.title,
            book.series.as_ref().map(|series| &series.1),
            book.series_index,
            book.listens,
            book.location,
            book.fraction,
            book.finished,
            book.right_to_left,
        );
        for file in &book.files {
            match file.format {
                Format::Epub => {
                    let (package, contents) = server.epub_package(&file.node_url, &file.id).await.unwrap();
                    println!(
                        "    epub {:?}: {} chapters, {} lines of contents, read aloud {}",
                        package.title,
                        package.chapters.len(),
                        contents.len(),
                        file.read_aloud
                    );
                    for chapter in package.chapters.iter().filter(|chapter| chapter.read_aloud.is_some()) {
                        let path = chapter.read_aloud.as_deref().unwrap();
                        let spoken = server.epub_read_aloud(&file.node_url, &file.id, path).await.unwrap();
                        println!(
                            "      {} is read aloud in {} pieces, the first {:?}",
                            chapter.id,
                            spoken.len(),
                            spoken.first().map(|one| (&one.fragment, &one.audio, one.begin_ms, one.end_ms))
                        );
                        assert!(!spoken.is_empty());
                    }
                    let first = package.chapters.first().expect("a book has a chapter");
                    let text = server.epub_resource(&file.node_url, &file.id, &first.path).await.unwrap();
                    assert!(!text.is_empty());
                    for entry in contents.iter().take(3) {
                        assert!(package.chapters.iter().any(|chapter| chapter.path == entry.path));
                        println!("      {}{} -> {}", "  ".repeat(entry.depth as usize), entry.title, entry.path);
                    }
                }
                Format::Cbz | Format::Pdf => {
                    let manifest = server.comic_manifest(&file.node_url, &file.id).await.unwrap();
                    println!("    comic {}: {} pages ({:?} known)", manifest.format, manifest.pages(), file.pages);
                    assert!(manifest.pages() > 0);
                    let small = server.comic_page_url(&file.node_url, &file.id, 0, Some(320));
                    let page = girens_model::net::download(&small).await.unwrap();
                    let whole = server.comic_page_url(&file.node_url, &file.id, 0, None);
                    let whole = girens_model::net::download(&whole).await.unwrap();
                    println!("      page 1: {} bytes small, {} bytes whole", page.len(), whole.len());
                    assert!(!page.is_empty() && !whole.is_empty());
                }
                Format::Other => println!("    a file that cannot be read"),
            }
        }
    }

    girens_ister::books::show_books_to_read(true);
    let mut read = 0;
    for section in server.sections().await.unwrap() {
        if !section.key.as_str().starts_with("book-") {
            continue;
        }
        let authors = server.section_items(section.key, 0, 50, None).await.unwrap();
        println!("{}: {} books", section.title, authors.items.len());
        {
            for album in authors.items {
                let book = server.book_to_read(album.rating_key).await.unwrap();
                look_at(&server, &book).await;
                if book.files.iter().any(|file| file.format == Format::Epub) && read == 0 {
                    let location = "ister:v1;spine=test;block=3;pct=0.250000";
                    server.set_reading_progress(album.rating_key, location, 0.25).await.unwrap();
                    let again = server.book_to_read(album.rating_key).await.unwrap();
                    assert_eq!(again.location.as_deref(), Some(location));
                    assert_eq!(again.fraction, Some(0.25));
                    read += 1;
                }
            }
        }
    }
    println!("{read} book read");

    for (library, name) in server.comic_libraries().await.unwrap() {
        let (series, total) = server.comic_series(&library, 0, 50).await.unwrap();
        println!("{name}: {} of {total} series", series.len());
        for brief in &series {
            let whole = server.series(&brief.id).await.unwrap();
            println!(
                " {} ({:?}): {} volumes, cover {}, rtl {}",
                whole.name,
                whole.year,
                whole.books.len(),
                whole.cover.is_some(),
                whole.right_to_left
            );
            for book in &whole.books {
                look_at(&server, book).await;
            }
        }
        if let Some(first) = series.first() {
            server.set_series_direction(&first.id, Some(true)).await.unwrap();
            assert!(server.series(&first.id).await.unwrap().right_to_left);
            server.set_series_direction(&first.id, None).await.unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD of an admin; has the server scan"]
async fn run_a_real_server() {
    let Some(server) = connect().await else {
        return;
    };
    let admin = server.is_admin().await.unwrap();
    println!("admin: {admin}");
    let info = server.server_info().await.unwrap();
    println!("{} at {}: {} nodes", info.name, info.url, info.nodes.len());
    for node in &info.nodes {
        println!("  {} ({}) {}", node.name, node.version, node.url);
    }
    if !admin {
        return;
    }
    let libraries = server.admin_libraries().await.unwrap();
    for library in &libraries {
        println!("  {} ({}): for all {}", library.name, library.kind, library.visible_to_all);
    }
    let users = server.users().await.unwrap();
    for user in &users {
        println!("  {:?} admin {}: let into {}", user.name, user.is_admin, user.granted_libraries.len());
    }
    // Closed for everybody but one user, and open again.
    let library = libraries.last().unwrap();
    let user = users.iter().find(|user| !user.is_admin).or(users.first()).unwrap();
    server.set_library_visible_to_all(&library.id, false).await.unwrap();
    server.set_user_library_access(&user.id, &library.id, true).await.unwrap();
    let closed = server.admin_libraries().await.unwrap();
    assert!(!closed.iter().find(|one| one.id == library.id).unwrap().visible_to_all);
    let let_in = server.users().await.unwrap();
    let let_in = let_in.iter().find(|one| one.id == user.id).unwrap();
    assert!(let_in.granted_libraries.iter().any(|one| one.id == library.id));
    server.set_user_library_access(&user.id, &library.id, false).await.unwrap();
    server.set_library_visible_to_all(&library.id, true).await.unwrap();
    assert!(server.admin_libraries().await.unwrap().iter().all(|one| one.visible_to_all));

    server.scan_libraries(Some(&library.id)).await.unwrap();
    server.fetch_missing_metadata(Some(&library.id)).await.unwrap();
    server.rebuild_search_index().await.unwrap();
    let activity = server.activity().await.unwrap();
    println!(
        "{} nodes busy with {}, {} queues, {} failures, {} transcodes",
        activity.nodes.len(),
        activity.nodes.iter().map(|node| node.processing.as_ref().map_or(0, Vec::len)).sum::<usize>(),
        activity.queue_stats.len(),
        activity.recent_failures.len(),
        activity.transcodes.len()
    );
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER, ISTER_PASSWORD and in ISTER_PHOTO a picture; adds it to the photos"]
async fn send_a_photo_to_a_real_server() {
    use girens_ister::upload::Uploaded;
    let Some(server) = connect().await else {
        return;
    };
    let Ok(path) = std::env::var("ISTER_PHOTO") else {
        println!("no ISTER_PHOTO");
        return;
    };
    let path = std::path::Path::new(&path);
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let first = server.upload_photo(path, &name, Some(1_700_000_000_000), None).await.unwrap();
    println!("first time: {first:?}");
    // What the server has it does not take again.
    let again = server.upload_photo(path, &name, None, None).await.unwrap();
    println!("second time: {again:?}");
    assert_eq!(again, Uploaded::Duplicate);
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; marks a track played and takes that back"]
async fn see_and_take_back_plays_on_a_real_server() {
    let Some(server) = connect().await else {
        return;
    };
    let sections = server.sections().await.unwrap();
    let Some(music) = sections.iter().find(|section| section.key.as_str().starts_with("artist-")) else {
        println!("no music");
        return;
    };
    let albums = server.section_newest(music.key, 1).await.unwrap();
    let Some(album) = albums.first() else {
        println!("no album");
        return;
    };
    let tracks = server.children(album.rating_key).await.unwrap();
    let track = tracks.first().expect("an album has tracks");
    let before = server.playback_history(track.rating_key).await.unwrap().len();
    server.mark_watched(track.rating_key).await.unwrap();
    let plays = server.playback_history(track.rating_key).await.unwrap();
    println!("{} was played {} times, last {:?}", track.title, plays.len(), plays.first());
    assert_eq!(plays.len(), before + 1);
    // The album tells which of its tracks it was.
    let of_album = server.playback_history(album.rating_key).await.unwrap();
    println!("the album: {:?}", of_album.first());
    assert_eq!(of_album.first().and_then(|play| play.track.clone()), Some(track.title.clone()));
    server.delete_play(&plays[0].id).await.unwrap();
    assert_eq!(server.playback_history(track.rating_key).await.unwrap().len(), before);
}

/// Plays an album as a player of its own for a while, so that another
/// player has a session to look at, add to and steer. Prints what it is
/// told and what its queue holds at the end.
#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; holds a session for ISTER_HOLD seconds"]
async fn hold_a_session_on_a_real_server() {
    use girens_ister::remote::Report;

    let Some(server) = connect().await else {
        return;
    };
    let seconds: u64 = std::env::var("ISTER_HOLD").ok().and_then(|text| text.parse().ok()).unwrap_or(60);
    server.register_device("Girens test").await.unwrap();
    let sections = server.sections().await.unwrap();
    let music = sections.iter().find(|section| section.key.as_str().starts_with("artist-")).unwrap();
    let album = server.section_newest(music.key, 1).await.unwrap().remove(0);
    let tracks = server.children(album.rating_key).await.unwrap();
    let queue = server.create_play_queue(&tracks[0], None, false).await.unwrap();
    let playing = queue.items[queue.selected_index().unwrap()].clone();
    println!("holding {} of {} items as {}", playing.title, queue.items.len(), queue.id);
    let mut commands = server.watch_commands(queue.id).await;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let mut at = 0;
    while std::time::Instant::now() < end {
        let report = Report {
            volume: Some(50),
            repeat: None,
            sampled: Some(std::time::Instant::now()),
            ..Default::default()
        };
        let _ = server.update_timeline(&playing, at, PlaybackState::Playing, None, &report).await;
        at += 3000;
        let wait = tokio::time::timeout(std::time::Duration::from_secs(3), commands.next()).await;
        if let Ok(update) = wait {
            println!("told: {update:?}");
        }
    }
    let after = server.refresh_play_queue(queue.id).await.unwrap();
    println!("the queue at the end: {:?}", after.items.iter().map(|item| item.title.as_str()).collect::<Vec<_>>());
    let _ = server.update_timeline(&playing, at, PlaybackState::Stopped, None, &Report::default()).await;
}

/// A file with sound a player may not be able to decode (DTS): asked for
/// with `convertAudio`, the server gives the video as it is and the sound as
/// AAC. `ISTER_DTS_MOVIE` names the film to try it with.
#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER, ISTER_PASSWORD and ISTER_DTS_MOVIE"]
async fn the_sound_alone_is_converted_on_a_real_server() {
    let Some(server) = connect().await else {
        return;
    };
    let Ok(title) = std::env::var("ISTER_DTS_MOVIE") else {
        return;
    };
    let found = server.search(&title, ItemKind::Movie, 5).await.unwrap();
    let movie = server.item(found.first().expect("the film is on the server").rating_key).await.unwrap();
    let part = movie.parts().next().unwrap();
    for stream in &part.streams {
        println!("in the file: type {} codec {:?}", stream.stream_type, stream.codec);
    }
    let address = format!("{}&convertAudio=true", server.stream_url(&movie, true, false).unwrap());
    let master = reqwest::get(&address).await.unwrap().text().await.unwrap();
    assert!(master.contains("stream_video_copy.m3u8"), "{master}");
    assert!(master.contains("audio-192k"), "{master}");
    assert!(!master.contains("audio-copy"), "{master}");
    // What a player gets out of it.
    let probed = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,codec_name,width,height", "-of", "csv=p=0"])
        .arg(&address)
        .output()
        .unwrap();
    let streams = String::from_utf8_lossy(&probed.stdout).into_owned();
    println!("from the stream:\n{streams}");
    assert!(streams.contains("aac"), "{streams}");
    assert!(!streams.contains("dts"), "{streams}");
}

/// A player that stops tells the server so, and its session is gone at
/// once instead of a minute after its last report.
#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; changes what was watched"]
async fn a_stop_ends_the_session_on_a_real_server() {
    let Some(server) = connect().await else {
        return;
    };
    let movies = server.search("a", ItemKind::Movie, 1).await.unwrap();
    let movie = server.item(movies.first().expect("a film").rating_key).await.unwrap();
    let queue = server.create_play_queue(&movie, None, false).await.unwrap();
    let playing = &queue.items[queue.selected_index().unwrap()];
    let report = girens_ister::remote::Report { sampled: Some(std::time::Instant::now()), ..Default::default() };
    server.update_timeline(playing, 5_000, PlaybackState::Playing, None, &report).await.unwrap();
    let mine = |sessions: &[girens_ister::remote::Session]| sessions.iter().any(|session| session.queue == queue.id.as_str());
    assert!(mine(&server.sessions().await.unwrap()), "the session shows while it plays");
    let last = girens_ister::remote::Report { ended: true, ..Default::default() };
    server.update_timeline(playing, 6_000, PlaybackState::Stopped, None, &last).await.unwrap();
    assert!(!mine(&server.sessions().await.unwrap()), "the session is gone after the stop");
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD; makes a playlist and deletes it"]
async fn make_a_playlist_by_rules_on_a_real_server() {
    use girens_model::model::{ItemKind, SmartPlaylist, SmartRule};

    let Some(server) = connect().await else {
        return;
    };
    let sections = server.sections().await.unwrap();
    let music = sections
        .iter()
        .find(|section| section.key.as_str().starts_with("artist-"))
        .expect("a music library");
    let wanted = SmartPlaylist {
        name: "Girens test by rules".to_owned(),
        section: music.key,
        any: false,
        rules: vec![SmartRule {
            field: "TITLE".to_owned(),
            operator: "CONTAINS".to_owned(),
            value: Some("a".to_owned()),
        }],
        limit: Some(3),
        sort: Some("addedAt:desc".to_owned()),
    };
    let playlist = server.create_smart_playlist(&wanted).await.unwrap();
    let listed = server.playlists().await.unwrap();
    let found = listed.iter().find(|item| item.rating_key == playlist);
    let items = server.playlist_items(playlist).await;
    // Its rules come back as given, and can be changed; another name
    // leaves them be.
    let read = server.smart_playlist(playlist).await;
    let mut other = wanted.clone();
    other.limit = Some(1);
    let changed = server.update_smart_playlist(playlist, &other).await;
    let renamed = server.rename_playlist(playlist, "Girens test renamed").await;
    let after = server.smart_playlist(playlist).await;
    server.delete_playlist(playlist).await.unwrap();

    assert_eq!(read.unwrap(), Some(wanted.clone()));
    changed.unwrap();
    renamed.unwrap();
    other.name = "Girens test renamed".to_owned();
    assert_eq!(after.unwrap(), Some(other));
    assert!(found.is_some_and(|item| item.smart), "the playlist is listed as one by rules");
    let items = items.unwrap();
    assert!(!items.is_empty() && items.len() <= 3, "{} items", items.len());
    assert!(items.iter().all(|item| item.kind == ItemKind::Track));
    assert!(items
        .iter()
        .all(|item| item.title.to_lowercase().contains('a')));
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD of an admin of a server from 6.6 on"]
async fn diagnose_a_real_server() {
    use girens_ister::diagnostics::{ConsistencyCheck, DeadLetterFilter, Diagnose};

    let Some(server) = connect().await else {
        return;
    };
    assert!(server.knows_diagnostics().await, "the server is older than 6.6");

    let letters = server.dead_letters(50).await.unwrap();
    println!("{} dead letters", letters.len());
    for letter in letters.iter().take(3) {
        println!("  {} {:?} on {:?}: {:?}", letter.id, letter.event_type, letter.queue, letter.error_message);
    }
    // Nothing has this id: neither call does anything.
    let nothing = DeadLetterFilter {
        ids: Some(vec!["no-such-letter".into()]),
        ..Default::default()
    };
    assert_eq!(server.replay_dead_letters(&nothing).await.unwrap(), 0);
    assert_eq!(server.discard_dead_letters(&nothing).await.unwrap(), 0);

    for check in ConsistencyCheck::ALL {
        let report = server.consistency_report(check, None, 5).await.unwrap();
        println!("{check:?}: {} in all", report.total);
        for item in &report.items {
            println!("  {} {} {:?} {:?}", item.kind, item.id, item.title, item.detail);
        }
        assert!(report.items.len() <= 5);
    }

    let maintenance = server.maintenance().await.unwrap();
    for run in &maintenance.maintenance_runs {
        println!(
            "  {} of {} on {} at {}: {} affected, {} kept, {:?}",
            run.job, run.directory_name, run.node_name, run.ran_at, run.affected, run.kept, run.error
        );
    }
    for job in &maintenance.scheduled_job_runs {
        println!("  {} last ran {}", job.name, job.last_run_at);
    }

    let config = server.node_config(None).await.unwrap();
    println!("{} ({:?}): {} settings", config.node_name, config.version, config.properties.len());
    assert!(!config.properties.is_empty());

    let activity = server.activity().await.unwrap();
    for node in &activity.nodes {
        println!("  {}: {:?}", node.node_name, node.node_info);
    }
    for capacity in &activity.transcode_capacity {
        println!("  {}: {} of {} files", capacity.node_name, capacity.file_slots_in_use, capacity.file_slots);
    }
    println!("  {} conversions ended", activity.ended_transcodes.len());
    let mut watch = server.watch_activity().await;
    let first = tokio::time::timeout(std::time::Duration::from_secs(20), watch.next())
        .await
        .expect("the server tells what it is busy with")
        .unwrap()
        .unwrap();
    assert_eq!(first.nodes.len(), activity.nodes.len());

    let movies = server.search("a", ItemKind::Movie, 1).await.unwrap();
    let Some(movie) = movies.first() else {
        return;
    };
    let files = server.media_files(movie.rating_key).await.unwrap();
    println!("{}: {files:?}", movie.title);
    let file = files.first().expect("a film has a file");
    let state = server.transcode_state(&file.id).await.unwrap();
    println!(
        "  on {}: {} renditions, {} running, {} ended, {} viewers",
        state.node_name,
        state.renditions.len(),
        state.running.len(),
        state.ended.len(),
        state.viewers
    );
    for about in [Diagnose::MediaFile(file.id.clone()), Diagnose::Path(file.path.clone())] {
        let diagnosis = server.diagnose_path(&about).await.unwrap();
        println!("  {:?}: {:?}, {:?}", diagnosis.path, diagnosis.file, diagnosis.scan);
        assert!(diagnosis.storage_checked);
        assert_eq!(diagnosis.scan.as_ref().unwrap().outcome, "PICKED_UP");
        assert_eq!(diagnosis.rows.unwrap().media_file.unwrap().id, file.id);
        assert_eq!(diagnosis.item.unwrap().kind, "MOVIE");
    }
    let republished = server
        .republish("MEDIA_FILE_FOUND", &[file.id.clone(), "00000000-0000-4000-8000-000000000000".into()])
        .await
        .unwrap();
    println!("  {republished:?}");
    assert_eq!(republished.published, 1);
    assert_eq!(republished.not_found.len(), 1);
}

#[tokio::test]
#[ignore = "needs ISTER_URL, ISTER_USER and ISTER_PASSWORD of an admin; keeps a view for a moment and starts an upload it stops again"]
async fn manage_a_real_server() {
    use girens_ister::admin::RootOwner;
    use girens_ister::library_upload::{Entry, Plan};
    use girens_ister::views::View;
    use girens_model::model::SmartRule;

    let Some(server) = connect().await else {
        return;
    };
    let sections = server.sections().await.unwrap();
    let movies = sections.iter().find(|section| section.kind == ItemKind::Movie).expect("a library of films");
    let music = sections.iter().find(|section| section.kind == ItemKind::Artist);

    // The order of a library is kept by the server, and put back here.
    let before = server.library_sort(&movies.uuid).await.unwrap();
    server.set_library_sort(&movies.uuid, "addedAt:desc").await.unwrap();
    assert_eq!(server.library_sort(&movies.uuid).await.unwrap().as_deref(), Some("addedAt:desc"));
    server.set_library_sort(&movies.uuid, before.as_deref().unwrap_or("titleSort:asc")).await.unwrap();

    // A view is kept, changed, looked at and thrown away.
    let wanted = View {
        id: String::new(),
        name: "Girens live test".into(),
        holds: ItemKind::Movie,
        section: Some(movies.key),
        any: false,
        rules: vec![SmartRule {
            field: "TITLE".into(),
            operator: "CONTAINS".into(),
            value: Some("a".into()),
        }],
        limit: Some(5),
        sort: Some("titleSort:asc".into()),
        plain: true,
    };
    let previewed = server.view_preview(&wanted).await.unwrap();
    let kept = server.create_view(&wanted).await.unwrap();
    assert_eq!(kept.rules, wanted.rules);
    assert!(server.views(Some(movies.key)).await.unwrap().iter().any(|view| view.id == kept.id));
    let items = server.view_items(&kept.id).await.unwrap();
    assert_eq!(items.len(), previewed.len());
    assert!(items.len() <= 5 && items.iter().all(|item| item.title.to_lowercase().contains('a')));
    let renamed = server
        .update_view(&View {
            name: "Girens live test 2".into(),
            ..kept.clone()
        })
        .await
        .unwrap();
    assert_eq!(renamed.name, "Girens live test 2");
    server.delete_view(&kept.id).await.unwrap();
    assert!(!server.views(None).await.unwrap().iter().any(|view| view.id == kept.id));
    if let Some(music) = music {
        let albums = View {
            holds: ItemKind::Album,
            section: Some(music.key),
            rules: Vec::new(),
            ..wanted.clone()
        };
        let found = server.view_preview(&albums).await.unwrap();
        println!("{} albums in a view without rules", found.len());
        assert!(found.iter().all(|item| item.kind == ItemKind::Album));
    }

    println!("{} pieces of work the server gave up on", server.dead_letter_count().await.unwrap());

    let roots = server.photo_roots().await.unwrap();
    for root in &roots {
        println!(
            "  photos in {:?} of {}: {:?}, for all {}, {} photos",
            root.name, root.directory.name, root.owner, root.visible_to_all, root.photo_count
        );
    }
    // Giving a folder to who has it changes nothing.
    if let Some(root) = roots.iter().find(|root| root.album_name.is_none()) {
        let owner = match (&root.owner, root.visible_to_all) {
            (_, true) => RootOwner::Everybody,
            (Some(owner), _) => RootOwner::User(owner.id.clone()),
            _ => RootOwner::Nobody,
        };
        let same = server.set_photo_root_owner(&root.id, &owner).await.unwrap();
        assert_eq!(same.visible_to_all, root.visible_to_all);
    }

    let directories = server.upload_directories(None).await.unwrap();
    for directory in &directories {
        println!(
            "  {} of {} ({}) on {:?}: {:?} free, writable {}",
            directory.name,
            directory.library_name,
            directory.library_type,
            directory.node_name,
            directory.free_bytes,
            directory.writable
        );
    }
    let target = directories
        .iter()
        .filter(|directory| directory.library_type == "MOVIE")
        .max_by_key(|directory| directory.writable)
        .expect("a directory for films");
    let plan = Plan {
        directory_id: target.id.clone(),
        target_parent: None,
        root_name: Some("Girens Live Test (2020)".into()),
        overwrite: false,
        entries: vec![
            Entry {
                relative_path: "Girens Live Test (2020).mkv".into(),
                size: 12,
            },
            Entry {
                relative_path: "notes.xyz".into(),
                size: 3,
            },
        ],
    };
    let node = target.node_url.as_deref();
    // An upload a run of this test that failed left behind is in the way.
    if let Ok(left) = std::env::var("ISTER_ABORT_UPLOAD") {
        println!("stopped {left}: {:?}", server.abort_upload(node, &left).await.map(|session| session.status));
    }
    let preview = server.upload_preview(node, &plan).await.unwrap();
    for entry in &preview.entries {
        println!("  {} -> {:?}: {} {:?} {:?}", entry.relative_path, entry.target_path, entry.status, entry.ignore_reason, entry.recognition);
    }
    assert_eq!(preview.entries[0].status, "RECOGNISED");
    assert_eq!(preview.entries[1].status, "IGNORED");
    assert_eq!(preview.upload_files, 1);
    if target.writable {
        let session = server.start_upload(node, &plan).await.unwrap();
        assert_eq!(session.status, "ACTIVE");
        let file = &session.files[0];
        let received = server
            .upload_piece(node, &session.session_id, &file.file_id, 0, b"girens".to_vec())
            .await
            .unwrap();
        assert_eq!(received.received_bytes, 6);
        // The server says where it is when a piece does not follow on.
        let refused = server.upload_piece(node, &session.session_id, &file.file_id, 9, b"end".to_vec()).await;
        assert!(matches!(refused, Err(girens_ister::library_upload::Refused::ContinueAt(6))), "{refused:?}");
        let again = server.upload_session(node, &session.session_id).await.unwrap();
        assert_eq!(again.files[0].received_bytes, 6);
        let stopped = server.abort_upload(node, &session.session_id).await.unwrap();
        assert_eq!(stopped.status, "ABORTED");
    } else {
        println!("the directory cannot be written to: nothing was sent");
    }
}
