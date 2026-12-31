//! The client against a stand-in server that answers with what a real one
//! said (`fixtures/`, renewed with `ISTER_RECORD`; see `live.rs`).

use std::sync::{Arc, Mutex};

use girens_ister::auth::{self, Login, Provider};
use girens_ister::IsterServer;
use girens_model::plays::{Plays, Step};
use girens_model::model::{ItemKind, StreamKind};
use girens_model::{Error, PlaybackState};
use serde_json::{json, Value};
use wiremock::matchers::{body_partial_json, body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The operation a GraphQL request is for: the second word of its document.
fn operation(request: &Request) -> String {
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    body["query"]
        .as_str()
        .unwrap()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .nth(1)
        .unwrap()
        .to_owned()
}

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"))
}

/// A provider and a server in one. `expires_in` is how long the access
/// tokens it hands out last.
async fn serve(expires_in: u64) -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/.well-known/ister"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            "Test server\n{0}/openid\n{0}/api\n",
            mock.uri()
        )))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/openid"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "authorization_endpoint": format!("{}/auth", mock.uri()),
            "token_endpoint": format!("{}/token", mock.uri()),
            "revocation_endpoint": format!("{}/revoke", mock.uri()),
        })))
        .mount(&mock)
        .await;
    // Every use of a refresh token gives the next one.
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(move |request: &Request| {
            let form = String::from_utf8_lossy(&request.body).into_owned();
            let number = form
                .split('&')
                .find_map(|pair| pair.strip_prefix("refresh_token=refresh-"))
                .and_then(|number| number.parse::<u32>().ok());
            let next = match number {
                Some(number) => format!("refresh-{}", number + 1),
                None if form.contains("code=the-code") => "refresh-from-code".to_owned(),
                None => {
                    return ResponseTemplate::new(400)
                        .set_body_json(json!({"error": "invalid_grant"}))
                }
            };
            ResponseTemplate::new(200).set_body_json(json!({
                "access_token": format!("access-for-{next}"),
                "refresh_token": next,
                "expires_in": expires_in,
            }))
        })
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .respond_with(|request: &Request| {
            ResponseTemplate::new(200)
                .set_body_raw(fixture(&operation(request)), "application/json")
        })
        // After the answers a test sets up for itself.
        .with_priority(10)
        .mount(&mock)
        .await;
    mock
}

type Kept = Arc<Mutex<Vec<String>>>;

async fn connect(mock: &MockServer) -> (IsterServer, Kept) {
    let http = girens_model::http::Client::new();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    let tokens = auth::refresh(&http, &provider, "refresh-0").await.unwrap();
    let kept = Kept::default();
    let keeper = {
        let kept = kept.clone();
        Arc::new(move |token: &str| kept.lock().unwrap().push(token.to_owned()))
    };
    let server = IsterServer::connect(
        http,
        well_known,
        provider,
        tokens,
        girens_ister::Player {
            languages: vec!["nld".into()],
            labels: girens_ister::Labels::default(),
            device: "6f1c2a0e-0000-4000-8000-00000000abcd".into(),
        },
        keeper,
    )
    .await
    .unwrap();
    (server, kept)
}

#[tokio::test]
async fn connecting_tells_who_and_where() {
    let mock = serve(300).await;
    let (server, kept) = connect(&mock).await;
    assert_eq!(server.user().name, "Ister Admin");
    assert_eq!(server.friendly_name(), Some("Test server"));
    assert!(server.machine_identifier().starts_with("ister_127.0.0.1_"));
    assert!(server.machine_identifier().ends_with("_api"));
    assert_eq!(server.api_url(), format!("{}/api", mock.uri()));
    // The token was fresh: nothing new to keep.
    assert!(kept.lock().unwrap().is_empty());
    assert_eq!(server.refresh_token().await, "refresh-1");
}

#[tokio::test]
async fn a_token_the_server_refuses_before_its_time_is_renewed_once() {
    let mock = serve(300).await;
    let (server, kept) = connect(&mock).await;
    // The server no longer takes the token, though it is not old yet.
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(header("authorization", "Bearer access-for-refresh-1"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&mock)
        .await;
    assert!(!server.sections().await.unwrap().is_empty());
    assert_eq!(*kept.lock().unwrap(), ["refresh-2"]);

    // One that refuses the new token too has ended the session.
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&mock)
        .await;
    assert!(matches!(server.sections().await, Err(Error::Unauthorized)));
    // Asked for one more token, not for one after another.
    assert_eq!(*kept.lock().unwrap(), ["refresh-2", "refresh-3"]);
}

#[tokio::test]
async fn an_address_that_is_no_ister_server_is_refused() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/.well-known/ister"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>hello</html>"))
        .mount(&mock)
        .await;
    let http = girens_model::http::Client::new();
    assert!(matches!(
        auth::discover(&http, &mock.uri()).await,
        Err(Error::Server(_))
    ));
}

#[tokio::test]
async fn an_expired_token_is_renewed_and_the_new_one_kept() {
    let mock = serve(0).await;
    let (server, kept) = connect(&mock).await;
    server.sections().await.unwrap();
    // Each request found the token expired and traded the refresh token
    // for the next, which was handed over to be kept.
    let kept = kept.lock().unwrap().clone();
    assert_eq!(kept.first().map(String::as_str), Some("refresh-2"));
    assert_eq!(kept.last(), Some(&server.refresh_token().await));
    assert!(kept.len() >= 4);
}

#[tokio::test]
async fn a_refresh_token_that_ran_out_means_signing_in_again() {
    let mock = serve(300).await;
    let http = girens_model::http::Client::new();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    assert!(matches!(
        auth::refresh(&http, &provider, "long gone").await,
        Err(Error::Unauthorized)
    ));
}

#[tokio::test]
async fn the_browser_brings_the_sign_in_back() {
    let mock = serve(300).await;
    let http = girens_model::http::Client::new();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    let login = Login::start(provider, true, Default::default()).await.unwrap();

    let page = url::Url::parse(&login.url).unwrap();
    let asked: std::collections::HashMap<String, String> = page.query_pairs().into_owned().collect();
    assert_eq!(asked["client_id"], "ister");
    assert_eq!(asked["code_challenge_method"], "S256");
    assert_eq!(asked["prompt"], "login");
    let redirect = asked["redirect_uri"].clone();
    assert!(redirect.starts_with("http://localhost:"));

    // What the browser does after the user signed in: first something
    // else, then an answer to another question, then the real one.
    let browser = {
        let (http, state) = (http.clone(), asked["state"].clone());
        let redirect = redirect.replace("localhost", "127.0.0.1");
        async move {
            let icon = http.get(format!("{redirect}/favicon.ico")).send().await.unwrap();
            assert_eq!(icon.status(), 404);
            let answer = http
                .get(format!("{redirect}/?code=the-code&state={state}"))
                .send()
                .await
                .unwrap();
            assert!(answer.text().await.unwrap().contains("signed in"));
        }
    };
    let (tokens, ()) = tokio::join!(login.finish(&http), browser);
    let tokens = tokens.unwrap();
    assert_eq!(tokens.refresh, "refresh-from-code");
    assert!(tokens.is_fresh());

    // The provider was given what proves this program asked.
    let exchange = mock
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| String::from_utf8_lossy(&request.body).contains("authorization_code"))
        .unwrap();
    let form = String::from_utf8_lossy(&exchange.body).into_owned();
    assert!(form.contains("code_verifier="));
    assert!(form.contains("client_id=ister"));
}

#[tokio::test]
async fn a_device_without_a_browser_signs_in_with_a_code() {
    let mock = serve(300).await;
    let http = girens_model::http::Client::new();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let mut provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    // A provider that does not offer it says so before anything is asked.
    assert!(matches!(
        auth::DeviceLogin::start(&http, provider.clone()).await,
        Err(Error::Server(_))
    ));

    provider.device_authorization_endpoint = Some(format!("{}/device", mock.uri()));
    // This one does not grant a session that lasts: it is asked without.
    Mock::given(method("POST"))
        .and(path("/device"))
        .and(body_string_contains("offline_access"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_scope"})))
        .with_priority(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/device"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "the-device",
            "user_code": "ABCD-EFGH",
            "verification_uri": "https://provider.example/device",
            "verification_uri_complete": "https://provider.example/device?user_code=ABCD-EFGH",
            "expires_in": 600,
            "interval": 1,
        })))
        .mount(&mock)
        .await;
    // The user takes a moment to type the code on the other device.
    let asked = Arc::new(Mutex::new(0));
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("device_code=the-device"))
        .respond_with(move |_: &Request| {
            let mut asked = asked.lock().unwrap();
            *asked += 1;
            if *asked == 1 {
                return ResponseTemplate::new(400)
                    .set_body_json(json!({"error": "authorization_pending"}));
            }
            ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "access-from-device",
                "refresh_token": "refresh-from-device",
                "expires_in": 300,
            }))
        })
        .with_priority(1)
        .mount(&mock)
        .await;

    let login = auth::DeviceLogin::start(&http, provider).await.unwrap();
    assert_eq!(login.code, "ABCD-EFGH");
    assert_eq!(login.page, "https://provider.example/device");
    assert_eq!(login.url, "https://provider.example/device?user_code=ABCD-EFGH");
    let tokens = login.finish(&http).await.unwrap();
    assert_eq!(tokens.refresh, "refresh-from-device");

    let exchange = mock
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| String::from_utf8_lossy(&request.body).contains("device_code="))
        .unwrap();
    let form = String::from_utf8_lossy(&exchange.body).into_owned();
    assert!(form.contains("client_id=ister"));
    assert!(form.contains("grant-type%3Adevice_code"));
    // A provider may demand proof that the one who trades the code asked for it.
    assert!(form.contains("code_verifier="));
    let asked = mock
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/device")
        .unwrap();
    assert!(String::from_utf8_lossy(&asked.body).contains("code_challenge_method=S256"));
}

#[tokio::test]
async fn an_answer_to_another_question_is_refused() {
    let mock = serve(300).await;
    let http = girens_model::http::Client::new();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    let login = Login::start(provider, false, Default::default()).await.unwrap();
    assert!(!login.url.contains("prompt="));
    let redirect = url::Url::parse(&login.url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .unwrap()
        .1
        .replace("localhost", "127.0.0.1");
    let browser = async {
        let _ = http
            .get(format!("{redirect}/?code=the-code&state=someone-else"))
            .send()
            .await;
    };
    let (tokens, ()) = tokio::join!(login.finish(&http), browser);
    assert!(matches!(tokens, Err(Error::Unauthorized)));
}

#[tokio::test]
async fn only_the_libraries_girens_shows_are_listed() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let sections = server.sections().await.unwrap();
    // Movies and shows as what they are; music, books to listen to and
    // podcasts all as music. The key tells which it is.
    for section in &sections {
        let (prefix, _) = section.key.as_str().split_once('-').unwrap();
        let expected = match prefix {
            "movie" => ItemKind::Movie,
            "show" => ItemKind::Show,
            "artist" | "book" | "podcast" => ItemKind::Artist,
            other => panic!("a library of {other}"),
        };
        assert_eq!(section.kind, expected, "{}", section.title);
    }
    assert!(sections.iter().any(|section| section.key.as_str().starts_with("book-")));
    assert!(sections[0].key.as_str().starts_with("show-"));
    assert_eq!(sections[0].key.as_str(), format!("show-{}", sections[0].uuid));
}

#[tokio::test]
async fn a_library_can_be_browsed_by_what_its_items_hold() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let sections = server.sections().await.unwrap();
    let music = sections.iter().find(|one| one.kind == ItemKind::Artist).unwrap();
    assert_eq!(music.browse_kinds(), [ItemKind::Artist, ItemKind::Album, ItemKind::Track]);
    let shows = sections.iter().find(|one| one.kind == ItemKind::Show).unwrap();
    assert_eq!(shows.browse_kinds(), [ItemKind::Show, ItemKind::Episode]);
    for (section, kind) in [(music, ItemKind::Album), (music, ItemKind::Track)] {
        let page = server
            .section_items_of(section.key, Some(kind), 0, 50, None)
            .await
            .unwrap();
        assert!(!page.items.is_empty());
        assert!(page.items.iter().all(|item| item.kind == kind));
    }

    // Episodes come newest first, as long as the user wants no other order.
    let episode: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/Episode.json")).unwrap();
    let answer = json!({"data": {"episodes": {
        "totalElements": 1, "content": [episode["data"]["episodeById"]],
    }}});
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_partial_json(json!({"variables": {
            "library": shows.uuid, "sorting": "DATE_CREATED", "order": "DESCENDING",
        }})))
        .and(body_string_contains("query Episodes("))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .expect(1)
        .with_priority(1)
        .mount(&mock)
        .await;
    let page = server
        .section_items_of(shows.key, Some(ItemKind::Episode), 0, 50, None)
        .await
        .unwrap();
    assert_eq!(page.items[0].kind, ItemKind::Episode);
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn a_library_is_asked_for_by_page_and_order() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let section = server.sections().await.unwrap().remove(1);
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_partial_json(json!({"variables": {
            "library": section.uuid, "page": 2, "size": 50,
            "sorting": "DATE_CREATED", "order": "DESCENDING",
        }})))
        .respond_with(ResponseTemplate::new(200).set_body_raw(fixture("Movies"), "application/json"))
        .expect(1)
        .mount(&mock)
        .await;
    let page = server
        .section_items(section.key, 100, 50, Some("addedAt:desc"))
        .await
        .unwrap();
    assert_eq!(page.offset, 100);
    assert!(page.total >= page.items.len() as u32);
    let movie = &page.items[0];
    assert_eq!(movie.kind, ItemKind::Movie);
    assert!(movie.rating_key.as_str().starts_with("movie-"));
    assert!(movie.duration.is_some());
    // A list tells how long an item plays, not what its file holds; that
    // comes with the item itself.
    assert_eq!(movie.parts().count(), 0);
    let movie = server.item(movie.rating_key).await.unwrap();
    let part = movie.parts().next().unwrap();
    assert!(part.key.contains("/hls/"));
    assert!(movie.streams(StreamKind::Audio).next().is_some());
    // The first audio stream plays when no language says otherwise.
    assert!(movie.selected_stream(StreamKind::Audio).is_some());
}

#[tokio::test]
async fn a_show_has_seasons_and_they_have_episodes() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let show = server.item("show-any".into()).await.unwrap();
    assert_eq!(show.kind, ItemKind::Show);
    assert_eq!(show.child_count, Some(5));
    assert_eq!(show.leaf_count, Some(35));

    let seasons = server.children(show.rating_key).await.unwrap();
    assert_eq!(seasons.len(), 5);
    assert_eq!(seasons[0].kind, ItemKind::Season);
    assert_eq!(seasons[0].title, "Season 1");
    assert_eq!(seasons[0].parent_rating_key, Some(show.rating_key));
    assert_eq!(seasons[0].leaf_count, Some(7));

    let episodes = server.children(seasons[0].rating_key).await.unwrap();
    let numbers: Vec<Option<u32>> = episodes.iter().map(|episode| episode.index).collect();
    assert_eq!(numbers, (1..=7).map(Some).collect::<Vec<_>>());
    let episode = &episodes[0];
    assert_eq!(episode.season_episode().as_deref(), Some("s01e01"));
    assert_eq!(episode.grandparent_title.as_deref(), Some(show.title.as_str()));
    assert_eq!(episode.grandparent_rating_key, Some(show.rating_key));
    // An episode shows the poster of its show on a tile.
    assert_eq!(episode.cover(), show.thumb.as_deref());
}

#[tokio::test]
async fn music_runs_from_artist_to_album_to_track() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let artist = server.item("artist-any".into()).await.unwrap();
    assert_eq!(artist.kind, ItemKind::Artist);
    let albums = server.children(artist.rating_key).await.unwrap();
    assert_eq!(albums[0].kind, ItemKind::Album);
    assert_eq!(albums[0].parent_title.as_deref(), Some(artist.title.as_str()));
    let tracks = server.children(albums[0].rating_key).await.unwrap();
    assert_eq!(tracks[0].kind, ItemKind::Track);
    assert_eq!(tracks[0].index, Some(1));
    assert_eq!(tracks[0].parent_rating_key, Some(albums[0].rating_key));
    assert_eq!(tracks[0].grandparent_title.as_deref(), Some(artist.title.as_str()));
    // A track with several files plays the first.
    let track = server.item(tracks[0].rating_key).await.unwrap();
    assert_eq!(track.parts().count(), 1);
}

#[tokio::test]
async fn an_artist_has_lists_of_tracks_besides_the_albums() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let discover = server.artist_discover("artist-any".into(), 10).await.unwrap();
    assert!(!discover.most_played.is_empty());
    assert!(discover.most_played.windows(2).all(|pair| pair[0].view_count >= pair[1].view_count));
    assert_eq!(discover.recently_added.len(), 10);
    for track in discover.most_played.iter().chain(&discover.recently_played).chain(&discover.recently_added) {
        assert_eq!(track.kind, ItemKind::Track);
        assert!(track.parent_title.is_some() && track.parts().count() == 1);
    }
    // The series the artist is in, once however many credits there are.
    assert_eq!(discover.credits.len(), 1);
    assert_eq!(discover.credits[0].item.kind, ItemKind::Show);
    // The role in the series, and each episode counted once.
    assert_eq!(discover.credits[0].role.as_deref(), Some("Herself"));
    assert_eq!(discover.credits[0].episodes, 2);
    // What the artist wrote.
    assert!(!discover.books.is_empty());
    // Only an artist has them, and the server is not asked for anything else.
    assert!(server.artist_discover("album-any".into(), 10).await.unwrap().is_empty());
}

#[tokio::test]
async fn images_and_files_carry_the_token_for_media() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let thumb = "http://node.example/images/1/download";
    assert_eq!(
        server.image_url(thumb, 200, 300),
        format!("{thumb}?width=240&token=stream-token")
    );
    assert_eq!(server.image_url(thumb, 2000, 3000), format!("{thumb}?token=stream-token"));
    assert_eq!(
        server.download_url("http://node.example/hls/2/sub_3.srt"),
        "http://node.example/hls/2/sub_3.srt?token=stream-token"
    );
}

#[tokio::test]
async fn a_file_that_is_gone_is_told_apart() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    for (file, answer) in [
        ("there", ResponseTemplate::new(200)),
        ("gone", ResponseTemplate::new(404)),
        // A server that has no such question, or one that is busy.
        ("unknown", ResponseTemplate::new(404).set_body_raw("{}", "application/problem+json")),
        ("busy", ResponseTemplate::new(503)),
    ] {
        Mock::given(method("HEAD"))
            .and(path(format!("/mediaFile/{file}/download")))
            .respond_with(answer)
            .mount(&mock)
            .await;
    }
    for (file, gone) in [("there", false), ("gone", true), ("unknown", false), ("busy", false)] {
        let part = girens_model::model::Part { key: format!("{}/hls/{file}", mock.uri()), ..Default::default() };
        assert_eq!(server.file_is_gone(&part).await.unwrap(), gone, "{file}");
    }
}

#[tokio::test]
async fn a_queue_is_made_played_and_reported() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let episode = server.item("episode-any".into()).await.unwrap();
    let show = episode.grandparent_rating_key.unwrap();
    let show = show.as_str().strip_prefix("show-").unwrap();
    let uuid = episode.rating_key.as_str().strip_prefix("episode-").unwrap();

    // An episode plays within its show, so that the next ones follow.
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("CreatePlayQueue"))
        .and(body_partial_json(json!({"variables": {"input": {
            "sourceType": "SHOW", "sourceId": show, "startId": uuid, "shuffle": false,
        }}})))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(fixture("CreatePlayQueue"), "application/json"),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let queue = server.create_play_queue(&episode, None, false).await.unwrap();
    let index = queue.selected_index().expect("the queue says where to start");
    let playing = &queue.items[index];
    let (queue_id, entry) = playing
        .play_queue_item_id
        .unwrap()
        .as_str()
        .split_once(':')
        .unwrap();
    assert_eq!(queue_id, queue.id.as_str());

    let loaded = server.item(playing.rating_key).await.unwrap();
    // Video the stream cannot carry as it is (VP9 here) is converted, also
    // when asked to play it as it is.
    let fits = !loaded
        .streams(StreamKind::Video)
        .any(|stream| stream.codec.as_deref() == Some("vp9"));
    let url = server.stream_url(&loaded, true, false).unwrap();
    assert!(url.contains(&format!(
        "/master.m3u8?direct={fits}&transcode={}&subtitleFormat=SRT&token=stream-token",
        !fits
    )));
    // A movie in HEVC plays as it is, or converted when asked.
    let movie = server.item("movie-any".into()).await.unwrap();
    assert!(server.stream_url(&movie, true, false).unwrap().contains("direct=true&transcode=false"));
    assert!(server.stream_url(&movie, false, false).unwrap().contains("direct=false&transcode=true"));
    // Sound for a receiver stays as it is in the file, also when the video
    // is converted; the stream of the file as it is needs no asking.
    assert!(server
        .stream_url(&movie, false, true)
        .unwrap()
        .contains("direct=false&transcode=true&subtitleFormat=SRT&copyAudio=true&token="));
    assert!(!server.stream_url(&movie, true, true).unwrap().contains("copyAudio"));
    // So does older video, and a cover kept in the file does not count.
    let with_codecs = |codecs: &[&str]| {
        let mut movie = movie.clone();
        let streams = &mut movie.media[0].parts[0].streams;
        let video = streams.iter().find(|stream| stream.stream_type == 1).unwrap().clone();
        streams.retain(|stream| stream.stream_type != 1);
        streams.extend(codecs.iter().map(|codec| girens_model::model::Stream {
            codec: Some((*codec).to_owned()),
            ..video.clone()
        }));
        server.stream_url(&movie, true, false).unwrap()
    };
    assert!(with_codecs(&["mpeg2video"]).contains("direct=true"));
    assert!(with_codecs(&["mpeg4"]).contains("direct=false"));
    assert!(with_codecs(&["mjpeg", "h264"]).contains("direct=true"));
    assert!(with_codecs(&["h264", "png"]).contains("direct=true"));
    assert!(with_codecs(&["mjpeg", "av1"]).contains("direct=false"));
    // A player that tells which video it plays, as the page on a
    // television does, gets the file as it is in fragmented MP4, and gets
    // it converted when it does not play what is in it.
    let sound: Vec<String> = movie.media[0].parts[0]
        .streams
        .iter()
        .filter(|stream| stream.stream_type == 2)
        .filter_map(|stream| stream.codec.as_deref().map(str::to_ascii_lowercase))
        .collect();
    let told = |video: &str, sound: &str| {
        let mut plays = Plays::told(Some(video), Some(sound), None);
        plays.fed = true;
        plays
    };
    let sound = sound.join(",");
    let plays_it = server
        .stream_url_to_play(&movie, true, false, &told("h264,hevc", &sound), Step::File)
        .await
        .unwrap()
        .0;
    let track = |movie: &girens_model::model::Item| {
        let part = &movie.media[0].parts[0];
        let mut sound = part.streams.iter().filter(|stream| stream.stream_type == 2);
        sound.clone().find(|stream| stream.selected).or_else(|| sound.next()).unwrap().id.as_str()
    };
    // It is told which track to start with, whatever form it gets.
    let start = format!("&defaultAudio={}", track(&movie));
    assert!(plays_it.contains(&format!("direct=true&transcode=false&subtitleFormat=SRT&fmp4=true{start}&token=")), "{plays_it}");
    let plays_it_not = server
        .stream_url_to_play(&movie, true, false, &told("h264", &sound), Step::File)
        .await
        .unwrap()
        .0;
    assert!(plays_it_not.contains(&format!("direct=false&transcode=true&subtitleFormat=SRT&maxHeight=1080{start}&token=")), "{plays_it_not}");
    // H.264 it reads out of the stream as that always was.
    let mut older = movie.clone();
    for stream in older.media[0].parts[0].streams.iter_mut().filter(|stream| stream.stream_type == 1) {
        stream.codec = Some("h264".to_owned());
    }
    let as_ever = server
        .stream_url_to_play(&older, true, false, &told("h264,hevc", &sound), Step::File)
        .await
        .unwrap()
        .0;
    assert!(as_ever.contains(&format!("direct=true&transcode=false&subtitleFormat=SRT{start}&token=")), "{as_ever}");
    // Dolby Vision with no picture under it goes only to who shows it.
    let mut dolby = movie.clone();
    for stream in dolby.media[0].parts[0].streams.iter_mut().filter(|stream| stream.stream_type == 1) {
        stream.dolby_only = true;
    }
    let wrong_colours = server
        .stream_url_to_play(&dolby, true, false, &told("h264,hevc,hdr10", &sound), Step::File)
        .await
        .unwrap()
        .0;
    assert!(wrong_colours.contains("direct=false&transcode=true"), "{wrong_colours}");
    let shown = server
        .stream_url_to_play(&dolby, true, false, &told("h264,hevc,dovi", &sound), Step::File)
        .await
        .unwrap()
        .0;
    assert!(shown.contains("direct=true&transcode=false"), "{shown}");
    // Sound that is not played as it is.
    let with_sound = |codec: &str, file: &str| {
        let mut movie = older.clone();
        movie.media[0].parts[0].key = format!("{}/api/hls/{file}", mock.uri());
        for stream in movie.media[0].parts[0].streams.iter_mut().filter(|stream| stream.stream_type == 2) {
            stream.codec = Some(codec.to_owned());
        }
        movie
    };
    let index = older.media[0].parts[0].streams.iter().filter(|stream| stream.stream_type == 2);
    let index = index.clone().find(|stream| stream.selected).or_else(|| index.clone().next()).unwrap().index.unwrap();
    let plays = told("h264,hevc", "aac,ac3,eac3");
    let ask = |codec: &str, file: &str| {
        let (movie, server) = (with_sound(codec, file), &server);
        let plays = &plays;
        async move { server.stream_url_to_play(&movie, true, false, plays, Step::File).await.unwrap().0 }
    };
    // A server that knows of it makes surround sound of DTS, and gives
    // Dolby Digital Plus as it is in fragmented MP4.
    Mock::given(method("GET"))
        .and(path("/api/hls/knows/master.m3u8"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio-ac3\",URI=\"stream_audio_{index}_fmp4.m3u8\"\n#EXT-X-STREAM-INF:AUDIO=\"audio-ac3\"\n"
        )))
        .mount(&mock)
        .await;
    let dts = ask("dts", "knows").await;
    assert!(dts.contains(&format!("direct=true&transcode=false&subtitleFormat=SRT&convertAudio=true&convertAudioTo=ac3{start}&token=")), "{dts}");
    let atmos = ask("eac3", "knows").await;
    assert!(atmos.contains(&format!("direct=true&transcode=false&subtitleFormat=SRT{start}&fmp4Audio=true&token=")), "{atmos}");
    // A file with a track that is not played beside the chosen one that is:
    // asked the same, so that the other can be changed to.
    let mut mixed = with_sound("ac3", "knows");
    let other = mixed.media[0].parts[0].streams.iter().find(|stream| stream.stream_type == 2).cloned().unwrap();
    mixed.media[0].parts[0].streams.push(girens_model::model::Stream {
        id: girens_model::ItemId::new("another-track"),
        codec: Some("truehd".to_owned()),
        selected: false,
        ..other
    });
    let both = server.stream_url_to_play(&mixed, true, false, &plays, Step::File).await.unwrap().0;
    assert!(both.contains("direct=true&transcode=false&subtitleFormat=SRT&convertAudio=true&convertAudioTo=ac3"), "{both}");
    // One from before it leaves Dolby Digital Plus where a page cannot
    // read it: that is then converted.
    Mock::given(method("GET"))
        .and(path("/api/hls/older/master.m3u8"))
        .respond_with(move |request: &Request| {
            let converted = request.url.query().unwrap_or_default().contains("convertAudio=true");
            let group = if converted { "audio-192k" } else { "audio-copy" };
            ResponseTemplate::new(200).set_body_string(format!("#EXTM3U\n#EXT-X-STREAM-INF:AUDIO=\"{group}\"\n"))
        })
        .mount(&mock)
        .await;
    let atmos = ask("eac3", "older").await;
    assert!(atmos.contains("direct=true&transcode=false&subtitleFormat=SRT&convertAudio=true"), "{atmos}");
    // After a failure the sound is converted whatever the player says, and
    // then the video as well.
    let movie_known = with_sound("ac3", "knows");
    let (again, step) = server.stream_url_to_play(&movie_known, true, false, &plays, Step::Sound).await.unwrap();
    assert_eq!(step, Step::Sound);
    assert!(again.contains("direct=true") && again.contains("convertAudio=true&") && !again.contains("ac3"), "{again}");
    let (again, step) = server.stream_url_to_play(&movie_known, true, false, &plays, Step::All).await.unwrap();
    assert_eq!(step, Step::All);
    assert!(again.contains("direct=false&transcode=true") && !again.contains("convertAudio"), "{again}");
    // Of a file whose video does not play the sound is kept where it
    // does, and the picture is asked for as large as the file has it.
    let mut deep = with_sound("ac3", "knows");
    for stream in deep.media[0].parts[0].streams.iter_mut().filter(|stream| stream.stream_type == 1) {
        (stream.bit_depth, stream.width, stream.height) = (Some(10), Some(1920), Some(1080));
    }
    let eight = told("h264:8,hevc:10", "aac,ac3");
    let (address, step) = server.stream_url_to_play(&deep, true, false, &eight, Step::File).await.unwrap();
    assert_eq!(step, Step::Video);
    assert!(address.contains(&format!("direct=false&transcode=true&subtitleFormat=SRT&maxHeight=1080&convertAudio=true&convertAudioTo=ac3{start}&token=")), "{address}");
    // One that asks for everything converted gets no more than it did.
    let (address, _) = server.stream_url_to_play(&deep, false, false, &eight, Step::File).await.unwrap();
    assert!(!address.contains("maxHeight") && !address.contains("convertAudio"), "{address}");
    // AV1 and VP9 come in fragmented MP4, to every player that plays them,
    // of a server that gives them that way; otherwise they are converted.
    Mock::given(method("GET"))
        .and(path("/api/hls/wraps/master.m3u8"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            "#EXTM3U\n#EXT-X-STREAM-INF:AUDIO=\"audio-copy\"\nstream_video_fmp4.m3u8\n",
        ))
        .mount(&mock)
        .await;
    let modern = |codec: &str, file: &str| {
        let mut movie = with_sound("ac3", file);
        for stream in movie.media[0].parts[0].streams.iter_mut().filter(|stream| stream.stream_type == 1) {
            stream.codec = Some(codec.to_owned());
        }
        movie
    };
    let page = told("h264,av1:10,vp9", "aac,ac3");
    let mut silent_page = Plays::default();
    silent_page.fed = true;
    for codec in ["av1", "vp9"] {
        for plays in [&page, &Plays::default()] {
            let (address, step) =
                server.stream_url_to_play(&modern(codec, "wraps"), true, false, plays, Step::File).await.unwrap();
            assert_eq!(step, Step::Repack);
            assert!(address.contains("direct=true&transcode=false&subtitleFormat=SRT&fmp4=true"), "{address}");
            let (address, step) =
                server.stream_url_to_play(&modern(codec, "older"), true, false, plays, Step::File).await.unwrap();
            assert!(step.converts_video());
            assert!(address.contains("direct=false&transcode=true") && !address.contains("fmp4"), "{address}");
        }
        for plays in [&told("h264", "aac,ac3"), &silent_page] {
            let (address, _) =
                server.stream_url_to_play(&modern(codec, "wraps"), true, false, plays, Step::File).await.unwrap();
            assert!(address.contains("direct=false&transcode=true"), "{address}");
        }
        // What failed is converted, and so is what was asked converted.
        for (direct, at_least) in [(true, Step::All), (false, Step::File)] {
            let (address, _) =
                server.stream_url_to_play(&modern(codec, "wraps"), direct, false, &page, at_least).await.unwrap();
            assert!(address.contains("direct=false&transcode=true"), "{address}");
        }
    }
    // One that tells nothing is given what it was given before.
    let tells_nothing = server.stream_url_to_play(&movie, true, false, &Plays::default(), Step::File).await.unwrap().0;
    assert_eq!(tells_nothing, server.stream_url(&movie, true, false).unwrap());

    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(header("authorization", "Bearer access-for-refresh-1"))
        .and(body_string_contains("UpdatePlayQueue"))
        .and(body_partial_json(json!({"variables": {
            "id": queue_id, "item": entry, "progress": 61000, "state": "PLAYING",
            "device": "6f1c2a0e-0000-4000-8000-00000000abcd",
            "settings": {"direct": fits, "transcode": !fits, "subtitleFormat": "SRT"},
        }})))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(fixture("UpdatePlayQueue"), "application/json"),
        )
        .expect(1)
        .mount(&mock)
        .await;
    server
        .update_timeline(playing, 61_000, PlaybackState::Playing, None, &Default::default())
        .await
        .unwrap();

}

#[tokio::test]
async fn a_search_is_asked_once_for_all_kinds() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let mut found = 0;
    for kind in [ItemKind::Movie, ItemKind::Show, ItemKind::Episode, ItemKind::Album] {
        let items = server.search("a", kind, 10).await.unwrap();
        assert!(items.iter().all(|item| item.kind == kind));
        found += items.len();
    }
    assert!(found > 0);
    let searches = mock
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == "/api/graphql" && operation(request) == "Search")
        .count();
    assert_eq!(searches, 1);
}

#[tokio::test]
async fn what_the_server_refuses_is_told_apart() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let answer = |message: &str| {
        ResponseTemplate::new(200)
            .set_body_json(json!({"data": null, "errors": [{"message": message}]}))
    };
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("query Playlists"))
        .respond_with(answer("Unauthorized"))
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("query Search"))
        .respond_with(answer("Search is not available"))
        .mount(&mock)
        .await;
    assert!(matches!(server.playlists().await, Err(Error::Unauthorized)));
    assert!(matches!(
        server.search("a", ItemKind::Movie, 5).await,
        Err(Error::Server(message)) if message == "Search is not available"
    ));
    // An id that is not one of this server is not asked for at all.
    assert!(matches!(server.item("42".into()).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn subtitles_that_are_pictures_come_with_their_sheets() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    Mock::given(method("GET"))
        .and(path("/hls/file/bsub_stream.json"))
        .and(wiremock::matchers::query_param("token", "stream-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "version": 1, "width": 720, "height": 576,
            "sheets": ["bsub_stream_00.png", "bsub_stream_01.png"],
            "cues": [
                {"s": 7560, "e": 10438, "x": 132, "y": 85, "w": 457, "h": 28, "sheet": 1, "sx": 0, "sy": 67, "forced": false},
                {"s": 3440, "e": 7399, "x": 135, "y": 430, "w": 450, "h": 65, "sheet": 0, "sx": 0, "sy": 0, "forced": false},
            ],
        })))
        .mount(&mock)
        .await;
    let key = format!("{}/hls/file/bsub_stream.json", mock.uri());
    let subtitles = server.picture_subtitles(&key).await.unwrap();
    assert_eq!((subtitles.width, subtitles.height), (720.0, 576.0));
    // The sheets are beside the list, to fetch like any file of the server.
    assert_eq!(subtitles.sheets[1], format!("{}/hls/file/bsub_stream_01.png", mock.uri()));
    let first = subtitles.active_at(4_000);
    assert_eq!(first.len(), 1);
    assert_eq!((first[0].y, first[0].sheet), (430.0, 0));
    assert!(subtitles.active_at(7_450).is_empty());
    let second = subtitles.active_at(8_000);
    assert_eq!((second[0].sheet, second[0].sheet_y), (1, 67.0));

    // A stream the server has no pictures for.
    let missing = format!("{}/hls/file/bsub_other.json", mock.uri());
    assert!(matches!(
        server.picture_subtitles(&missing).await,
        Err(Error::Status { .. })
    ));
}

#[tokio::test]
async fn a_provider_that_gives_no_lasting_session_is_asked_without() {
    let mock = serve(300).await;
    let http = girens_model::http::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    let pages = auth::Pages {
        signed_in: "Je bent <aangemeld>".into(),
        failed: "Mislukt".into(),
    };
    let login = Login::start(provider, false, pages).await.unwrap();
    let page = url::Url::parse(&login.url).unwrap();
    let asked: std::collections::HashMap<String, String> = page.query_pairs().into_owned().collect();
    // First with the wish to stay signed in.
    assert_eq!(asked["scope"], "openid offline_access");
    let redirect = asked["redirect_uri"].replace("localhost", "127.0.0.1");
    let state = asked["state"].clone();

    let browser = async {
        // The provider refuses the wish; the browser is sent to ask again.
        let refused = http
            .get(format!("{redirect}/?error=invalid_scope&state={state}"))
            .send()
            .await
            .unwrap();
        assert_eq!(refused.status(), 302);
        let again = url::Url::parse(refused.headers()["location"].to_str().unwrap()).unwrap();
        let asked: std::collections::HashMap<String, String> =
            again.query_pairs().into_owned().collect();
        assert_eq!(asked["scope"], "openid");
        assert_eq!(asked["state"], state);
        // That works, and the page says so in the words it was given.
        let done = http
            .get(format!("{redirect}/?code=the-code&state={state}"))
            .send()
            .await
            .unwrap();
        assert!(done.text().await.unwrap().contains("Je bent &lt;aangemeld&gt;"));
    };
    let (tokens, ()) = tokio::join!(login.finish(&http), browser);
    assert_eq!(tokens.unwrap().refresh, "refresh-from-code");
}

#[tokio::test]
async fn a_provider_that_refuses_twice_has_another_reason() {
    let mock = serve(300).await;
    let http = girens_model::http::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let well_known = auth::discover(&http, &mock.uri()).await.unwrap();
    let provider = Provider::fetch(&http, &well_known.openid_url).await.unwrap();
    let login = Login::start(provider, false, Default::default()).await.unwrap();
    let redirect = url::Url::parse(&login.url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .unwrap()
        .1
        .replace("localhost", "127.0.0.1");
    let browser = async {
        for _ in 0..2 {
            let _ = http
                .get(format!("{redirect}/?error=invalid_scope&error_description=no"))
                .send()
                .await;
        }
    };
    let (tokens, ()) = tokio::join!(login.finish(&http), browser);
    assert!(matches!(tokens, Err(Error::Server(reason)) if reason == "no"));
}

#[tokio::test]
async fn a_book_to_listen_to_is_an_album_of_chapters() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let library = server
        .sections()
        .await
        .unwrap()
        .into_iter()
        .find(|section| section.key.as_str().starts_with("book-"))
        .unwrap();
    // Books without sound are left out.
    let books = server.section_items(library.key, 0, 50, None).await.unwrap();
    assert!(!books.items.is_empty());
    assert!(books.items.iter().all(|book| {
        book.kind == ItemKind::Album
            && book.rating_key.as_str().starts_with("book-")
            && book.leaf_count.unwrap_or(0) > 0
    }));

    let book = server.item("book-any".into()).await.unwrap();
    // Who wrote it has a page to go to, as who made an album has.
    assert!(book.parent_title.is_some());
    assert!(book.parent_rating_key.is_some_and(|author| author.as_str().starts_with("artist-")));
    let chapters = server.children(book.rating_key).await.unwrap();
    assert_eq!(Some(chapters.len() as u32), book.leaf_count);
    let chapter = &chapters[0];
    assert_eq!(chapter.kind, ItemKind::Track);
    assert!(chapter.rating_key.as_str().starts_with("chapter-"));
    assert_eq!(chapter.index, Some(1));
    assert_eq!(chapter.parent_rating_key, Some(book.rating_key));
    assert_eq!(chapter.parent_title.as_deref(), Some(book.title.as_str()));

    // A chapter plays within its book, from there on.
    let uuid = |id: girens_model::ItemId| id.as_str().split_once('-').unwrap().1.to_owned();
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("CreatePlayQueue"))
        .and(body_partial_json(json!({"variables": {"input": {
            "sourceType": "BOOK", "sourceId": uuid(book.rating_key), "startId": uuid(chapter.rating_key),
        }}})))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(fixture("CreatePlayQueue"), "application/json"),
        )
        .expect(1)
        .mount(&mock)
        .await;
    server.create_play_queue(&book, Some(chapter), false).await.unwrap();
}

#[tokio::test]
async fn a_server_without_diagnostics_is_asked_what_it_knows() {
    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("query KnowsDiagnostics"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": null,
            "errors": [{"message": "Validation error (FieldUndefined@[scheduledJobRuns]) : Field 'scheduledJobRuns' in type 'Query' is undefined"}],
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("query ServerActivity"))
        .respond_with(|request: &Request| {
            let asked = String::from_utf8_lossy(&request.body).into_owned();
            assert!(!asked.contains("transcodeCapacity") && !asked.contains("nodeInfo"));
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "serverActivitySnapshot": {
                "nodes": [{ "nodeName": "one", "processedCount": 3, "failedCount": 0, "processing": [] }],
                "queueStats": [], "recentFailures": [],
                "transcodes": [{ "nodeName": "one", "title": "a.mkv", "quality": "video_720p", "background": false, "context": null }],
            } } }))
        })
        .mount(&mock)
        .await;
    assert!(!server.knows_diagnostics().await);
    let activity = server.activity().await.unwrap();
    assert_eq!(activity.transcodes[0].quality, "video_720p");
    assert!(activity.nodes[0].node_info.is_none());
    // Asked once: the answer does not change while the app is connected.
    assert!(!server.knows_diagnostics().await);
}

#[tokio::test]
async fn a_path_is_asked_about_at_the_node_that_holds_it() {
    use girens_ister::diagnostics::{DeadLetterFilter, Diagnose};
    use wiremock::matchers::query_param;

    let mock = serve(300).await;
    let (server, _) = connect(&mock).await;
    let node = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/admin/diagnostics/path"))
        .and(query_param("path", "/films/A & B (2021).mkv"))
        .and(header("authorization", "Bearer access-for-refresh-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "path": "/films/A & B (2021).mkv", "answeredBy": "one", "servingNode": "two",
            "servingNodeUrl": node.uri(), "storageChecked": false,
            "rows": { "mediaFile": { "id": "f1", "size": 12, "durationInMilliseconds": 0, "streams": 0 } },
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/admin/diagnostics/path"))
        .and(query_param("path", "/films/A & B (2021).mkv"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "path": "/films/A & B (2021).mkv", "answeredBy": "two", "servingNode": "two",
            "servingNodeUrl": node.uri(), "storageChecked": true,
            "file": { "exists": false, "directory": false },
            "scan": { "outcome": "FOLDER_NOT_SCANNED", "prunedAt": "films" },
        })))
        .mount(&node)
        .await;
    let diagnosis = server
        .diagnose_path(&Diagnose::Path("/films/A & B (2021).mkv".into()))
        .await
        .unwrap();
    assert_eq!(diagnosis.answered_by.as_deref(), Some("two"));
    assert!(!diagnosis.file.unwrap().exists);
    assert_eq!(diagnosis.scan.unwrap().pruned_at.as_deref(), Some("films"));

    // What a node refuses is told in its own words.
    Mock::given(method("POST"))
        .and(path("/admin/diagnostics/missing-files"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({ "detail": "This node does not hold the directory" })))
        .mount(&node)
        .await;
    assert!(matches!(
        server.check_missing_files(Some(&node.uri()), "d1").await,
        Err(Error::Server(said)) if said == "This node does not hold the directory"
    ));

    // Only the conditions that are set are sent.
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_partial_json(json!({ "variables": { "filter": { "eventType": "MovieFoundData" } } })))
        .respond_with(|request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            assert_eq!(body["variables"]["filter"].as_object().unwrap().len(), 1);
            ResponseTemplate::new(200).set_body_json(json!({ "data": { "discardDeadLetters": 4 } }))
        })
        .mount(&mock)
        .await;
    let filter = DeadLetterFilter {
        event_type: Some("MovieFoundData".into()),
        ..Default::default()
    };
    assert_eq!(server.discard_dead_letters(&filter).await.unwrap(), 4);
}

/// How often the operation `name` was asked for.
async fn asked(mock: &MockServer, name: &str) -> usize {
    let requests = mock.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|request| request.url.path() == "/api/graphql" && operation(request) == name)
        .count()
}

#[tokio::test]
async fn the_last_page_of_a_playlist_does_not_fetch_it_again() {
    let mock = serve(3600).await;
    // A playlist of 1030 films, each as the recorded one but for its id.
    let movies: Value = serde_json::from_str(&fixture("Movies")).unwrap();
    let movie = movies["data"]["movies"]["content"][0].clone();
    let items: Vec<Value> = (0..1030)
        .map(|index| {
            let mut movie = movie.clone();
            movie["id"] = json!(format!("00000000-0000-4000-8000-{index:012}"));
            json!({ "id": format!("entry-{index}"), "type": "MOVIE", "movie": movie })
        })
        .collect();
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("query Playlist("))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": { "playlistById": {
            "id": "11111111-0000-4000-8000-000000000000", "name": "Long", "type": "MANUAL",
            "libraryType": "MOVIE", "itemCount": 1030, "coverImages": [], "items": items,
        } } })))
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_string_contains("mutation RemovePlaylistItem("))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": {} })))
        .mount(&mock)
        .await;
    let (server, _) = connect(&mock).await;
    let id = girens_model::ItemId::new("playlist-11111111-0000-4000-8000-000000000000");

    let first = server.playlist_page(id, 0, 100).await.unwrap();
    assert_eq!((first.items.len(), first.total), (100, 1030));
    // To the end at once, with two pages asked for together.
    let (last, before) = tokio::join!(server.playlist_page(id, 1000, 100), server.playlist_page(id, 900, 100));
    let (last, before) = (last.unwrap(), before.unwrap());
    assert_eq!((last.items.len(), last.offset, last.total), (30, 1000, 1030));
    assert_eq!(before.items.len(), 100);
    assert_eq!(last.items[29].playlist_item_id.unwrap().as_str(), "entry-1029");
    assert_eq!(asked(&mock, "Playlist").await, 1);

    // After a change, and for the first page, the server is asked again.
    server
        .remove_from_playlist(id, girens_model::ItemId::new("entry-3"))
        .await
        .unwrap();
    server.playlist_page(id, 1000, 100).await.unwrap();
    assert_eq!(asked(&mock, "Playlist").await, 2);
    server.playlist_page(id, 0, 100).await.unwrap();
    assert_eq!(asked(&mock, "Playlist").await, 3);
}

#[tokio::test]
async fn the_episodes_of_a_podcast_come_a_page_at_a_time() {
    let mock = serve(3600).await;
    let recorded: Value = serde_json::from_str(&fixture("PodcastEpisodes")).unwrap();
    let mut episode = recorded["data"]["podcastEpisodes"]["content"][0].clone();
    // Without a number of its own it has the one of its place.
    episode["episodeNumber"] = Value::Null;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .and(body_partial_json(json!({ "variables": { "page": 5, "size": 60 } })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": { "podcastEpisodes": {
            "totalElements": 302, "content": [episode, episode],
        } } })))
        .mount(&mock)
        .await;
    let (server, _) = connect(&mock).await;
    let id = girens_model::ItemId::new("podcast-11111111-0000-4000-8000-000000000000");
    let last = server.children_page(id, 300, 60).await.unwrap();
    assert_eq!((last.offset, last.total), (300, 302));
    assert_eq!(last.items.iter().map(|item| item.index).collect::<Vec<_>>(), [Some(301), Some(302)]);
    assert_eq!(asked(&mock, "PodcastEpisodes").await, 1);
}
