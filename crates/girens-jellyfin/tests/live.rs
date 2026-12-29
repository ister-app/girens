//! Against a real server: the one of `builddir-rust-meson/jellyfin-stack`.
//!
//! `JELLYFIN_URL=localhost:8096 JELLYFIN_USER=jellyfin JELLYFIN_PASSWORD=jellyfin
//! cargo test -p girens-jellyfin --test live -- --ignored --test-threads=1`

use girens_jellyfin::{auth, ClientInfo, JellyfinServer};
use girens_model::model::{Item, ItemKind, StreamKind};
use girens_model::PlaybackState;

fn client() -> ClientInfo {
    ClientInfo {
        identifier: "girens-live-test".into(),
        product: "Girens".into(),
        version: "test".into(),
        device_name: "Live test".into(),
    }
}

fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

async fn connect() -> JellyfinServer {
    let http = girens_model::http::Client::new();
    let url = setting("JELLYFIN_URL");
    let found = auth::discover(&http, &client(), &url).await.unwrap();
    let signed_in = auth::sign_in(
        &http,
        &client(),
        &found.url,
        &setting("JELLYFIN_USER"),
        &setting("JELLYFIN_PASSWORD"),
    )
    .await
    .unwrap();
    JellyfinServer::connect(http, client(), &found.url, &signed_in.token)
        .await
        .unwrap()
}

async fn named(server: &JellyfinServer, title: &str, kind: ItemKind) -> Item {
    server
        .search(title, kind, 10)
        .await
        .unwrap()
        .into_iter()
        .find(|item| item.title.starts_with(title))
        .unwrap_or_else(|| panic!("no {kind:?} called {title}"))
}

#[tokio::test]
#[ignore]
async fn refuses_a_wrong_password() {
    let http = girens_model::http::Client::new();
    let url = setting("JELLYFIN_URL");
    let refused = auth::sign_in(&http, &client(), &url, &setting("JELLYFIN_USER"), "wrong").await;
    assert!(matches!(refused, Err(girens_model::Error::Unauthorized)), "{refused:?}");
    let nothing = auth::discover(&http, &client(), "localhost:9").await;
    assert!(nothing.is_err());
}

#[tokio::test]
#[ignore]
async fn signs_in_with_a_code() {
    let http = girens_model::http::Client::new();
    let url = setting("JELLYFIN_URL");
    assert!(auth::quick_connect_enabled(&http, &client(), &url).await);
    let pending = auth::QuickConnect::start(&http, &client(), &url).await.unwrap();
    assert_eq!(pending.code.len(), 6, "{}", pending.code);
    assert!(pending.check(&http, &client()).await.unwrap().is_none());

    // Someone who is signed in approves the code.
    let server = connect().await;
    let approve = format!(
        "{}/QuickConnect/Authorize?code={}&userId={}",
        server.base_url(),
        pending.code,
        server.user().id
    );
    let approved = http
        .post(approve)
        .header(
            "Authorization",
            format!("MediaBrowser Client=\"t\", Device=\"t\", DeviceId=\"t\", Version=\"1\", Token=\"{}\"", server.token()),
        )
        .send()
        .await
        .unwrap();
    assert!(approved.status().is_success(), "{}", approved.status());
    let signed_in = pending.check(&http, &client()).await.unwrap().unwrap();
    assert_eq!(signed_in.user_name, setting("JELLYFIN_USER"));
    let with_code = JellyfinServer::connect(http, client(), &url, &signed_in.token)
        .await
        .unwrap();
    assert_eq!(with_code.user().id, server.user().id);
    with_code.sign_out().await.unwrap();
    assert!(with_code.sections().await.is_err());
}

#[tokio::test]
#[ignore]
async fn browses() {
    let server = connect().await;
    println!("server {:?} {}", server.friendly_name(), server.machine_identifier());
    let sections = server.sections().await.unwrap();
    let kinds: Vec<_> = sections.iter().map(|section| (section.title.as_str(), section.kind)).collect();
    println!("sections {kinds:?}");
    let of = |kind| sections.iter().find(|section| section.kind == kind).unwrap();
    let (movies, shows, music) = (of(ItemKind::Movie), of(ItemKind::Show), of(ItemKind::Artist));

    let page = server.section_items(movies.key, 0, 3, None).await.unwrap();
    assert_eq!(page.items.len(), 3);
    assert!(page.total >= 6, "{}", page.total);
    assert!(page.items.iter().all(|item| item.kind == ItemKind::Movie && item.thumb.is_some()));
    let later = server.section_items(movies.key, 3, 3, Some("titleSort:desc")).await.unwrap();
    assert_eq!(later.offset, 3);

    let series = server.section_items(shows.key, 0, 50, None).await.unwrap();
    println!("series {:?}", series.items.iter().map(|item| (&item.title, item.leaf_count, item.viewed_leaf_count)).collect::<Vec<_>>());
    let bees = series.items.iter().find(|item| item.title == "Bees").unwrap();
    assert_eq!(bees.leaf_count, Some(35));
    let episodes = server
        .section_items_of(shows.key, Some(ItemKind::Episode), 0, 5, None)
        .await
        .unwrap();
    assert!(episodes.items.iter().all(|item| item.kind == ItemKind::Episode));
    assert!(episodes.total > 50);

    let seasons = server.children(bees.rating_key).await.unwrap();
    assert_eq!(seasons.len(), 5);
    assert_eq!(seasons[0].kind, ItemKind::Season);
    assert_eq!(seasons[0].parent_rating_key, Some(bees.rating_key));
    let first = server.children(seasons[0].rating_key).await.unwrap();
    assert_eq!(first.len(), 7);
    let episode = &first[0];
    assert_eq!((episode.parent_index, episode.index), (Some(1), Some(1)));
    assert_eq!(episode.grandparent_title.as_deref(), Some("Bees"));
    assert_eq!(episode.grandparent_rating_key, Some(bees.rating_key));
    assert!(episode.grandparent_thumb.is_some());
    let page = server.children_page(seasons[0].rating_key, 2, 2).await.unwrap();
    assert_eq!((page.items.len(), page.offset, page.total), (2, 2, 7));
    assert_eq!(server.all_leaves(bees.rating_key).await.unwrap().len(), 35);

    let artists = server.section_items(music.key, 0, 10, None).await.unwrap();
    assert_eq!(artists.items[0].kind, ItemKind::Artist);
    let wolves = &artists.items[0];
    let albums = server.children(wolves.rating_key).await.unwrap();
    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].parent_title.as_deref(), Some("Wolves"));
    // The albums of an artist come oldest first; the files of the first
    // have no tags, those of the second do.
    assert_eq!(albums[1].title, "Running");
    let tracks = server.children(albums[1].rating_key).await.unwrap();
    assert!(tracks.len() > 5);
    // Some files of the album have no tags either.
    let track = tracks.iter().find(|track| track.title == "First Stride").unwrap();
    assert_eq!(track.kind, ItemKind::Track);
    assert_eq!(track.index, Some(1));
    assert!(track.thumb.is_some());
    assert_eq!(track.parent_rating_key, Some(albums[1].rating_key));
    assert_eq!(track.grandparent_title.as_deref(), Some("Wolves"));
    assert_eq!(server.all_leaves(wolves.rating_key).await.unwrap().len(), 28);
    assert_eq!(server.section_albums(music.key).await.unwrap().len(), 2);
    let discover = server.artist_discover(wolves.rating_key, 5).await.unwrap();
    println!(
        "wolves: most played {}, last played {}, favourite {}, added {:?}, appears on {}",
        discover.most_played.len(), discover.recently_played.len(), discover.highest_rated.len(),
        discover.recently_added.iter().map(|track| &track.title).collect::<Vec<_>>(), discover.appears_on.len(),
    );
    assert_eq!(discover.recently_added.len(), 5);
    assert!(discover.recently_added.iter().all(|track| track.kind == ItemKind::Track));
    assert!(discover.most_played.iter().all(|track| track.view_count > 0));
    assert!(server.artist_discover(albums[0].rating_key, 5).await.unwrap().is_empty());
    let by_album = server.section_items_of(music.key, Some(ItemKind::Album), 0, 10, None).await.unwrap();
    assert_eq!(by_album.total, 2);
    let by_track = server.section_items_of(music.key, Some(ItemKind::Track), 0, 10, None).await.unwrap();
    assert_eq!(by_track.total, 28);

    let recent = server.recently_added().await.unwrap();
    println!("recent {:?}", recent.iter().map(|item| (&item.title, item.kind)).collect::<Vec<_>>());
    assert!(!recent.is_empty());
    assert!(!server.section_newest(movies.key, 4).await.unwrap().is_empty());
    server.on_deck().await.unwrap();
    server.section_on_deck(shows.key).await.unwrap();
    server.section_on_deck(music.key).await.unwrap();
    for section in [movies, shows, music] {
        server.section_discover(section.key, 5).await.unwrap();
        assert_eq!(server.section_sorts(section.key, None).await.unwrap().len(), 3);
    }

    let found = server.search_all("Tiger", None, 20).await.unwrap();
    assert!(found.iter().any(|item| item.title == "Tiger" && item.kind == ItemKind::Movie));
    let found = server.search_all("Wolves", Some(music.key), 20).await.unwrap();
    println!("found {:?}", found.iter().map(|item| (&item.title, item.kind)).collect::<Vec<_>>());
    assert!(found.iter().any(|item| item.kind == ItemKind::Artist));
    assert!(server.search("Bees", ItemKind::Show, 5).await.unwrap().len() == 1);

    let tiger = named(&server, "Tiger", ItemKind::Movie).await;
    let tiger = server.item(tiger.rating_key).await.unwrap();
    assert_eq!(tiger.media.len(), 2);
    assert_eq!(tiger.year, Some(2011));
    assert!(tiger.summary.is_some() && tiger.art.is_some() && tiger.thumb_blur_hash.is_some());
    assert_eq!(tiger.duration, Some(180_023));
    println!("tiger media {:?}", tiger.media);
    assert!(tiger.selected_stream(StreamKind::Audio).is_some());
    server.cast(tiger.rating_key).await.unwrap();
    server.related(tiger.rating_key, 5).await.unwrap();
    let image = server.image_url(tiger.thumb.as_deref().unwrap(), 200, 300);
    let picture = reqwest::get(&image).await.unwrap();
    assert!(picture.status().is_success(), "{image}");
    assert!(picture.headers()["content-type"].to_str().unwrap().starts_with("image/"));
    assert!(matches!(
        server.item("0123456789abcdef0123456789abcdef".into()).await,
        Err(girens_model::Error::NotFound(_))
    ));
}

#[tokio::test]
#[ignore]
async fn marks_and_rates() {
    let server = connect().await;
    let aurora = named(&server, "Aurora", ItemKind::Movie).await;
    server.mark_watched(aurora.rating_key).await.unwrap();
    let watched = server.item(aurora.rating_key).await.unwrap();
    assert!(watched.is_watched());
    assert!(watched.last_viewed_at.is_some_and(|at| at > 1_700_000_000));
    server.mark_unwatched(aurora.rating_key).await.unwrap();
    assert!(!server.item(aurora.rating_key).await.unwrap().is_watched());

    server.rate(aurora.rating_key, 8.0).await.unwrap();
    assert_eq!(server.item(aurora.rating_key).await.unwrap().user_rating, Some(10.0));
    server.rate(aurora.rating_key, 0.0).await.unwrap();
    assert_eq!(server.item(aurora.rating_key).await.unwrap().user_rating, None);

    // A whole series, and the count of what was seen of it.
    let cicada = named(&server, "Cicada", ItemKind::Show).await;
    server.mark_watched(cicada.rating_key).await.unwrap();
    let seen = server.item(cicada.rating_key).await.unwrap();
    assert!(seen.is_watched(), "{:?} {:?}", seen.leaf_count, seen.viewed_leaf_count);
    server.mark_unwatched(cicada.rating_key).await.unwrap();
    let unseen = server.item(cicada.rating_key).await.unwrap();
    assert_eq!(unseen.viewed_leaf_count, Some(0));
}

#[tokio::test]
#[ignore]
async fn keeps_playlists() {
    let server = connect().await;
    let album = named(&server, "Howling", ItemKind::Album).await;
    let tracks = server.children(album.rating_key).await.unwrap();
    let id = server.create_playlist("Girens live test", &tracks[0]).await.unwrap();
    server.add_to_playlist(id, &tracks[1]).await.unwrap();
    server.add_to_playlist(id, &tracks[2]).await.unwrap();
    let listed = server.playlists().await.unwrap();
    let playlist = listed.iter().find(|playlist| playlist.rating_key == id).unwrap();
    assert_eq!(playlist.kind, ItemKind::Playlist);
    assert_eq!(playlist.playlist_type.as_deref(), Some("audio"));

    let keys = |items: &[Item]| items.iter().map(|item| item.rating_key).collect::<Vec<_>>();
    let entries = server.playlist_items(id).await.unwrap();
    assert_eq!(keys(&entries), keys(&tracks[..3]));
    let entry = |index: usize| entries[index].playlist_item_id.unwrap();
    // The last one first, then the first one after the second.
    server.move_in_playlist(id, entry(2), None).await.unwrap();
    let moved = server.playlist_items(id).await.unwrap();
    assert_eq!(keys(&moved), [tracks[2].rating_key, tracks[0].rating_key, tracks[1].rating_key]);
    server.move_in_playlist(id, entry(2), Some(entry(1))).await.unwrap();
    let moved = server.playlist_items(id).await.unwrap();
    assert_eq!(keys(&moved), keys(&tracks[..3]));
    server.move_in_playlist(id, entry(0), Some(entry(1))).await.unwrap();
    let moved = server.playlist_items(id).await.unwrap();
    assert_eq!(keys(&moved), [tracks[1].rating_key, tracks[0].rating_key, tracks[2].rating_key]);

    server.remove_from_playlist(id, entry(0)).await.unwrap();
    let page = server.playlist_page(id, 0, 10).await.unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(server.children(id).await.unwrap().len(), 2);
    server.rename_playlist(id, "Girens live test 2").await.unwrap();
    assert_eq!(server.item(id).await.unwrap().title, "Girens live test 2");

    // An album goes in as its tracks.
    server.add_to_playlist(id, &album).await.unwrap();
    assert_eq!(server.playlist_items(id).await.unwrap().len(), 2 + tracks.len());
    let queue = server.create_play_queue(&server.item(id).await.unwrap(), None, false).await.unwrap();
    assert_eq!(queue.items.len(), 2 + tracks.len());
    server.delete_playlist(id).await.unwrap();
    assert!(!keys(&server.playlists().await.unwrap()).contains(&id));
}

#[tokio::test]
#[ignore]
async fn queues() {
    let server = connect().await;
    let bees = named(&server, "Bees", ItemKind::Show).await;
    // A series goes on where the user was: at the start, with nothing seen.
    server.mark_unwatched(bees.rating_key).await.unwrap();
    let episodes = server.all_leaves(bees.rating_key).await.unwrap();
    let queue = server.create_play_queue(&episodes[9], None, false).await.unwrap();
    assert_eq!(queue.items.len(), 35);
    assert_eq!(queue.selected_index(), Some(9));
    let whole = server.create_play_queue(&bees, None, false).await.unwrap();
    assert_eq!(whole.selected_index(), Some(0));
    let seasons = server.children(bees.rating_key).await.unwrap();
    let second = server.create_play_queue(&seasons[1], None, false).await.unwrap();
    assert_eq!(second.selected_index(), Some(7));

    let tiger = named(&server, "Tiger", ItemKind::Movie).await;
    let alone = server.create_play_queue(&tiger, None, false).await.unwrap();
    assert_eq!(alone.items.len(), 1);
    let added = server.add_to_play_queue(alone.id, &seasons[0], None).await.unwrap();
    assert_eq!(added.items.len(), 8);
    assert_eq!(server.refresh_play_queue(alone.id).await.unwrap().items.len(), 8);

    let sections = server.sections().await.unwrap();
    let music = sections.iter().find(|section| section.kind == ItemKind::Artist).unwrap();
    let all = server.create_section_play_queue(music, None, None, true).await.unwrap();
    assert_eq!(all.items.len(), 28);
    assert!(all.shuffled);
}

#[tokio::test]
#[ignore]
async fn plays() {
    let server = connect().await;
    let http = girens_model::http::Client::new();
    let tiger = named(&server, "Tiger", ItemKind::Movie).await;
    server.mark_unwatched(tiger.rating_key).await.unwrap();
    let tiger = server.item(tiger.rating_key).await.unwrap();

    // The file as it is, and its other version.
    let (url, session, _) = server.open_stream(&tiger, true, None, false, &Default::default(), Default::default()).await.unwrap();
    assert!(session.is_none());
    let head = http.get(&url).header("Range", "bytes=0-99").send().await.unwrap();
    assert_eq!(head.status().as_u16(), 206, "{url}");
    assert_eq!(head.bytes().await.unwrap().len(), 100);
    let other = server.download_url(&tiger.media[1].parts[0].key);
    let length = |response: &girens_model::http::Response| {
        response.headers()["content-range"].to_str().unwrap().rsplit('/').next().unwrap().to_owned()
    };
    let other = http.get(&other).header("Range", "bytes=0-0").send().await.unwrap();
    assert_eq!(length(&other), tiger.media[1].parts[0].size.unwrap().to_string());

    // A smaller copy, converted into one file, and the end of that.
    let copy = server.converted_source(&tiger, "854x480", "copy-1").unwrap().unwrap();
    let copy = http.get(&copy).send().await.unwrap();
    assert_eq!(copy.status().as_u16(), 200);
    assert_eq!(copy.headers()["content-type"], "video/mp4");
    let bytes = copy.bytes().await.unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");
    assert!(bytes.len() > 100_000, "{} bytes", bytes.len());
    server.end_stream("copy-1").await.unwrap();
    assert!(server.converted_source(&tiger, "small", "copy-2").unwrap().is_none());

    // Reports: begun, on the way, and stopped halfway.
    let queue = server.create_play_queue(&tiger, None, false).await.unwrap();
    let mut playing = tiger.clone();
    playing.play_queue_item_id = queue.items[0].play_queue_item_id;
    server.update_timeline(&playing, 0, PlaybackState::Playing, None, Some(100)).await.unwrap();
    server.update_timeline(&playing, 30_000, PlaybackState::Playing, None, Some(100)).await.unwrap();
    server.update_timeline(&playing, 60_000, PlaybackState::Paused, None, None).await.unwrap();
    server.update_timeline(&playing, 90_000, PlaybackState::Stopped, None, None).await.unwrap();
    let begun = server.item(tiger.rating_key).await.unwrap();
    assert_eq!(begun.view_offset, 90_000);
    assert!(!begun.is_watched());
    assert!(server.on_deck().await.unwrap().iter().any(|item| item.rating_key == tiger.rating_key));
    // A report without anything opened, as for what was watched offline.
    server.update_timeline(&tiger, 100_000, PlaybackState::Stopped, None, None).await.unwrap();
    assert_eq!(server.item(tiger.rating_key).await.unwrap().view_offset, 100_000);
    server.mark_unwatched(tiger.rating_key).await.unwrap();
    assert_eq!(server.item(tiger.rating_key).await.unwrap().view_offset, 0);

    // Converted.
    let (url, session, _) = server.open_stream(&tiger, false, Some("640x360"), false, &Default::default(), Default::default()).await.unwrap();
    let session = session.unwrap();
    println!("{url}");
    let list = http.get(&url).send().await.unwrap();
    assert!(list.status().is_success(), "{}", list.status());
    let list = list.text().await.unwrap();
    assert!(list.starts_with("#EXTM3U"), "{list}");
    println!("{list}");
    server.keep_stream(&session).await.unwrap();
    server.end_stream(&session).await.unwrap();
}
