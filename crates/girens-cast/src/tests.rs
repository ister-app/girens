//! The sender against a receiver that is played here: it answers as a
//! real one does, over a line in memory.

use serde_json::{json, Value};
use tokio::io::DuplexStream;

use super::*;

/// What the played receiver heard.
type Heard = mpsc::UnboundedReceiver<(String, Value)>;

async fn played_receiver(mut line: DuplexStream, heard: mpsc::UnboundedSender<(String, Value)>) {
    let reply = |to: &Message, namespace: &str, payload: Value| Message {
        source: to.destination.clone(),
        destination: to.source.clone(),
        namespace: namespace.into(),
        payload: payload.to_string(),
    };
    while let Ok(message) = Message::read(&mut line).await {
        let payload: Value = serde_json::from_str(&message.payload).unwrap();
        let id = payload["requestId"].clone();
        let answer = match payload["type"].as_str().unwrap() {
            "LAUNCH" if payload["appId"] == "NOPE" => {
                Some(reply(&message, RECEIVER, json!({ "type": "LAUNCH_ERROR", "requestId": id, "reason": "NOT_FOUND" })))
            }
            "LAUNCH" | "GET_STATUS" if message.namespace == RECEIVER => Some(reply(
                &message,
                RECEIVER,
                json!({ "type": "RECEIVER_STATUS", "requestId": id, "status": {
                    "applications": [{
                        "appId": "CC1AD845", "displayName": "Default Media Receiver",
                        "sessionId": "session-1", "transportId": "transport-1", "statusText": "",
                    }],
                    "volume": { "level": 0.5, "muted": false },
                }}),
            )),
            "LOAD" if payload["media"]["contentId"] == "http://nas/broken.mp4" => {
                Some(reply(&message, MEDIA, json!({ "type": "LOAD_FAILED", "requestId": id, "detailedErrorCode": 104 })))
            }
            "LOAD" | "PAUSE" | "SEEK" | "EDIT_TRACKS_INFO" => Some(reply(
                &message,
                MEDIA,
                json!({ "type": "MEDIA_STATUS", "requestId": id, "status": [{
                    "mediaSessionId": 7,
                    "playerState": if payload["type"] == "PAUSE" { "PAUSED" } else { "PLAYING" },
                    "currentTime": payload["currentTime"].as_f64().unwrap_or(0.0),
                    "activeTrackIds": payload["activeTrackIds"],
                    "media": { "contentId": "x", "duration": 60.0,
                        "tracks": [{ "trackId": 1, "type": "TEXT", "name": "Nederlands", "language": "nl" }] },
                }]}),
            )),
            _ => None,
        };
        let _ = heard.send((message.destination.clone(), payload));
        if let Some(answer) = answer {
            answer.write(&mut line).await.unwrap();
        }
    }
}

async fn connected() -> (Receiver, mpsc::UnboundedReceiver<Event>, Heard) {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (heard, hears) = mpsc::unbounded_channel();
    tokio::spawn(played_receiver(far, heard));
    let (receiver, events) = Receiver::over(near).await.unwrap();
    (receiver, events, hears)
}

#[tokio::test]
async fn it_starts_the_application_and_plays() {
    let (receiver, mut events, mut heard) = connected().await;
    let session = receiver.launch(DEFAULT_MEDIA_RECEIVER).await.unwrap();
    assert_eq!(session.id, "session-1");

    let load = Load {
        url: "http://nas/film/master.m3u8?token=t".into(),
        content_type: "application/x-mpegURL".into(),
        title: Some("A film".into()),
        start: 12.0,
        text_tracks: vec![TextTrack {
            id: 1,
            url: "http://nas/film/nl.vtt?token=t".into(),
            content_type: "text/vtt".into(),
            name: "Nederlands".into(),
            language: Some("nl".into()),
        }],
        active_tracks: vec![1],
        ..Load::default()
    };
    let status = receiver.load(&session, &load).await.unwrap();
    assert_eq!(status.media_session_id, 7);
    assert_eq!(status.player_state, PlayerState::Playing);
    assert_eq!(status.current_time, 12.0);
    assert_eq!(status.active_track_ids, vec![1]);
    assert_eq!(status.media.unwrap().tracks[0].name.as_deref(), Some("Nederlands"));

    // Greeting the receiver, starting, greeting the application, loading.
    let kinds: Vec<(String, String)> = std::iter::from_fn(|| heard.try_recv().ok())
        .map(|(to, payload)| (to, payload["type"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(
        kinds,
        [("receiver-0", "CONNECT"), ("receiver-0", "LAUNCH"), ("transport-1", "CONNECT"), ("transport-1", "LOAD")]
            .map(|(to, kind)| (to.to_string(), kind.to_string()))
    );

    // What was answered is told as an event too, for whoever keeps the state.
    assert!(matches!(events.recv().await, Some(Event::Receiver(_))));
    assert!(matches!(events.recv().await, Some(Event::Media(statuses)) if statuses.len() == 1));
}

#[tokio::test]
async fn the_load_says_what_the_receiver_needs() {
    let (receiver, _events, mut heard) = connected().await;
    let session = receiver.launch(DEFAULT_MEDIA_RECEIVER).await.unwrap();
    let load = Load { url: "http://nas/a.mp4".into(), content_type: "video/mp4".into(), paused: true, ..Load::default() };
    receiver.load(&session, &load).await.unwrap();
    let sent = std::iter::from_fn(|| heard.try_recv().ok()).last().unwrap().1;
    assert_eq!(sent["sessionId"], "session-1");
    assert_eq!(sent["autoplay"], false);
    assert_eq!(sent["media"]["streamType"], "BUFFERED");
    assert_eq!(sent["media"]["contentType"], "video/mp4");
    assert!(sent["media"].get("tracks").is_none());
    assert!(sent["requestId"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn commands_name_what_plays() {
    let (receiver, _events, mut heard) = connected().await;
    let session = receiver.launch(DEFAULT_MEDIA_RECEIVER).await.unwrap();
    receiver.pause(&session, 7).await.unwrap();
    receiver.seek(&session, 7, 30.5).await.unwrap();
    receiver.choose_tracks(&session, 7, &[]).await.unwrap();
    let sent: Vec<Value> = std::iter::from_fn(|| heard.try_recv().ok()).map(|(_, payload)| payload).collect();
    let seek = sent.iter().find(|payload| payload["type"] == "SEEK").unwrap();
    assert_eq!(seek["mediaSessionId"], 7);
    assert_eq!(seek["currentTime"], 30.5);
    let tracks = sent.iter().find(|payload| payload["type"] == "EDIT_TRACKS_INFO").unwrap();
    assert_eq!(tracks["activeTrackIds"], json!([]));
}

#[tokio::test]
async fn a_refusal_is_told_with_its_reason() {
    let (receiver, _events, _heard) = connected().await;
    let error = receiver.launch("NOPE").await.unwrap_err();
    assert!(matches!(&error, Error::Refused(words) if words.contains("NOT_FOUND")), "{error}");

    let session = receiver.launch(DEFAULT_MEDIA_RECEIVER).await.unwrap();
    let load = Load { url: "http://nas/broken.mp4".into(), content_type: "video/mp4".into(), ..Load::default() };
    let error = receiver.load(&session, &load).await.unwrap_err();
    assert!(matches!(&error, Error::Refused(words) if words.contains("LOAD_FAILED") && words.contains("104")), "{error}");
}

#[tokio::test]
async fn a_lost_connection_ends_what_waits() {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (receiver, mut events) = Receiver::over(near).await.unwrap();
    let asking = tokio::spawn(async move { receiver.status().await });
    tokio::task::yield_now().await;
    drop(far);
    assert!(matches!(asking.await.unwrap(), Err(Error::Closed | Error::Io(_))));
    assert!(matches!(events.recv().await, Some(Event::Closed)));
}

#[tokio::test]
async fn a_ping_is_answered() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let (_receiver, _events) = Receiver::over(near).await.unwrap();
    // The greeting comes first.
    assert!(Message::read(&mut far).await.unwrap().payload.contains("CONNECT"));
    let ping = Message {
        source: "receiver-0".into(),
        destination: "sender-0".into(),
        namespace: HEARTBEAT.into(),
        payload: r#"{"type":"PING"}"#.into(),
    };
    ping.write(&mut far).await.unwrap();
    let pong = Message::read(&mut far).await.unwrap();
    assert_eq!((pong.destination.as_str(), pong.payload.as_str()), ("receiver-0", r#"{"type":"PONG"}"#));
}
