//! Speaks to a Chromecast, or anything else that receives Google Cast, as a
//! sender: the protocol itself (CASTV2), without the SDK of Google, which
//! is not free and needs the services of Google Play.
//!
//! A receiver is found on the network (`discover`) and connected to over
//! TLS on port 8009. On it an application is started, here the default
//! media receiver of Google, which is told what to play: an address the
//! receiver fetches itself. So whatever is played has to be reachable from
//! the receiver, carry what it needs to be let in inside the address, and
//! be in a form the receiver plays.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

#[cfg(feature = "discover")]
pub mod discover;
mod tls;
pub mod wire;

use wire::Message;

/// The media receiver of Google that every receiver has: no registration
/// is needed to use it.
pub const DEFAULT_MEDIA_RECEIVER: &str = "CC1AD845";
/// The port a receiver listens on, when it does not say another.
pub const PORT: u16 = 8009;

const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";

const SENDER: &str = "sender-0";
const PLATFORM: &str = "receiver-0";

/// How long a receiver gets to connect, and to answer a request.
const PATIENCE: Duration = Duration::from_secs(10);
/// Loading takes as long as the receiver needs to fetch the start of the media.
const LOAD_PATIENCE: Duration = Duration::from_secs(40);
/// A receiver closes a connection it hears nothing on for a while.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the connection failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("the secure connection failed: {0}")]
    Tls(String),
    #[error("the receiver sent what is not a message")]
    Malformed,
    #[error("the connection is closed")]
    Closed,
    #[error("the receiver did not answer in time")]
    Timeout,
    /// The receiver answered that it will not, with its own words for why.
    #[error("the receiver refused: {0}")]
    Refused(String),
    #[error("finding receivers failed: {0}")]
    Discovery(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Volume {
    /// From 0 to 1.
    pub level: Option<f64>,
    pub muted: Option<bool>,
}

/// An application that runs on the receiver.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Application {
    pub app_id: String,
    #[serde(default)]
    pub display_name: String,
    pub session_id: String,
    /// Where messages for the application go.
    pub transport_id: String,
    #[serde(default)]
    pub status_text: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReceiverStatus {
    #[serde(default)]
    pub applications: Vec<Application>,
    pub volume: Option<Volume>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PlayerState {
    Idle,
    Playing,
    Paused,
    Buffering,
    #[serde(other)]
    Other,
}

/// A track of sound or text, as the receiver knows it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownTrack {
    pub track_id: i64,
    /// `TEXT`, `AUDIO` or `VIDEO`.
    #[serde(rename = "type")]
    pub kind: String,
    pub name: Option<String>,
    pub language: Option<String>,
    pub subtype: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInformation {
    #[serde(default)]
    pub content_id: String,
    /// In seconds.
    pub duration: Option<f64>,
    #[serde(default)]
    pub tracks: Vec<KnownTrack>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStatus {
    pub media_session_id: i64,
    pub player_state: PlayerState,
    /// Why nothing plays: `FINISHED`, `CANCELLED`, `INTERRUPTED` or `ERROR`.
    pub idle_reason: Option<String>,
    /// In seconds.
    #[serde(default)]
    pub current_time: f64,
    #[serde(default)]
    pub active_track_ids: Vec<i64>,
    /// Only in the first status of what plays, and when it changes.
    pub media: Option<MediaInformation>,
    pub volume: Option<Volume>,
}

/// What the receiver tells without being asked.
#[derive(Debug, Clone)]
pub enum Event {
    Receiver(ReceiverStatus),
    Media(Vec<MediaStatus>),
    /// An application ended the conversation: it was stopped, or another took its place.
    ApplicationClosed(String),
    /// The connection is gone.
    Closed,
}

/// A track of text to show with a video, which the receiver fetches itself.
#[derive(Debug, Clone)]
pub struct TextTrack {
    pub id: i64,
    pub url: String,
    /// `text/vtt`, or `application/ttml+xml`.
    pub content_type: String,
    pub name: String,
    pub language: Option<String>,
}

/// What to play.
#[derive(Debug, Clone, Default)]
pub struct Load {
    pub url: String,
    /// `application/x-mpegURL` for HLS, `video/mp4`, `audio/mpeg`, …
    pub content_type: String,
    /// A stream without an end.
    pub live: bool,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub image: Option<String>,
    /// In seconds, when the stream itself does not tell.
    pub duration: Option<f64>,
    /// Where to start, in seconds.
    pub start: f64,
    pub paused: bool,
    pub text_tracks: Vec<TextTrack>,
    pub active_tracks: Vec<i64>,
    /// The form of the segments of an HLS stream, when not MPEG-TS: `FMP4`.
    pub hls_segments: Option<String>,
}

impl Load {
    fn payload(&self, session: &str) -> Value {
        let mut metadata = json!({ "metadataType": 0 });
        if let Some(title) = &self.title {
            metadata["title"] = json!(title);
        }
        if let Some(subtitle) = &self.subtitle {
            metadata["subtitle"] = json!(subtitle);
        }
        if let Some(image) = &self.image {
            metadata["images"] = json!([{ "url": image }]);
        }
        let mut media = json!({
            "contentId": self.url,
            "contentUrl": self.url,
            "contentType": self.content_type,
            "streamType": if self.live { "LIVE" } else { "BUFFERED" },
            "metadata": metadata,
        });
        if let Some(duration) = self.duration {
            media["duration"] = json!(duration);
        }
        if let Some(form) = &self.hls_segments {
            media["hlsSegmentFormat"] = json!(form);
            media["hlsVideoSegmentFormat"] = json!(form);
        }
        if !self.text_tracks.is_empty() {
            media["tracks"] = self
                .text_tracks
                .iter()
                .map(|track| {
                    json!({
                        "trackId": track.id,
                        "type": "TEXT",
                        "subtype": "SUBTITLES",
                        "trackContentId": track.url,
                        "trackContentType": track.content_type,
                        "name": track.name,
                        "language": track.language,
                    })
                })
                .collect();
        }
        json!({
            "type": "LOAD",
            "sessionId": session,
            "media": media,
            "autoplay": !self.paused,
            "currentTime": self.start,
            "activeTrackIds": self.active_tracks,
        })
    }
}

type Answer = oneshot::Sender<Value>;

struct Shared {
    writer: tokio::sync::Mutex<Box<dyn AsyncWrite + Send + Unpin>>,
    waiting: Mutex<HashMap<u64, Answer>>,
    next: AtomicU64,
}

impl Shared {
    async fn send(&self, namespace: &str, destination: &str, payload: &Value) -> Result<(), Error> {
        let message = Message {
            source: SENDER.into(),
            destination: destination.into(),
            namespace: namespace.into(),
            payload: payload.to_string(),
        };
        log::trace!("cast > {destination} {}", message.payload);
        message.write(&mut *self.writer.lock().await).await
    }

    /// Sends a request and gives the message that answers it.
    async fn ask(&self, namespace: &str, destination: &str, mut payload: Value, patience: Duration) -> Result<Value, Error> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        payload["requestId"] = json!(id);
        let (answer, answered) = oneshot::channel();
        self.waiting.lock().unwrap().insert(id, answer);
        let sent = self.send(namespace, destination, &payload).await;
        let outcome = match sent {
            Err(error) => Err(error),
            Ok(()) => match tokio::time::timeout(patience, answered).await {
                Ok(Ok(value)) => Ok(value),
                Ok(Err(_)) => Err(Error::Closed),
                Err(_) => Err(Error::Timeout),
            },
        };
        self.waiting.lock().unwrap().remove(&id);
        outcome
    }
}

/// An application started on a receiver, which media messages go to.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub app_id: String,
    pub id: String,
    transport: String,
}

/// A connection to a receiver.
pub struct Receiver {
    shared: Arc<Shared>,
    tasks: Vec<JoinHandle<()>>,
}

impl Drop for Receiver {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn kind(payload: &Value) -> &str {
    payload["type"].as_str().unwrap_or_default()
}

fn refusal(payload: &Value) -> Error {
    let mut words = kind(payload).to_string();
    for key in ["reason", "detailedErrorCode", "itemId"] {
        if let Some(value) = payload.get(key).filter(|value| !value.is_null()) {
            words.push_str(&format!(" {key}={value}"));
        }
    }
    Error::Refused(words)
}

fn media_statuses(payload: &Value) -> Vec<MediaStatus> {
    payload["status"]
        .as_array()
        .map(|all| all.iter().filter_map(|one| serde_json::from_value(one.clone()).ok()).collect())
        .unwrap_or_default()
}

fn receiver_status(payload: &Value) -> Option<ReceiverStatus> {
    serde_json::from_value(payload["status"].clone()).ok()
}

impl Receiver {
    /// Connects to the receiver at this address. A receiver proves who it
    /// is with a certificate of its own, which no authority a system knows
    /// has signed: it is not checked, as on a local network it cannot be.
    pub async fn connect(address: SocketAddr) -> Result<(Self, mpsc::UnboundedReceiver<Event>), Error> {
        let stream = tokio::time::timeout(PATIENCE, tls::connect(address)).await.map_err(|_| Error::Timeout)??;
        Self::over(stream).await
    }

    /// The same over a line that is there already.
    pub async fn over(
        stream: impl AsyncRead + AsyncWrite + Send + Unpin + 'static,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Event>), Error> {
        let (mut reader, writer) = tokio::io::split(stream);
        let shared = Arc::new(Shared {
            writer: tokio::sync::Mutex::new(Box::new(writer)),
            waiting: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        });
        shared.send(CONNECTION, PLATFORM, &json!({ "type": "CONNECT" })).await?;
        let (events, heard) = mpsc::unbounded_channel();

        let reading = {
            let shared = shared.clone();
            tokio::spawn(async move {
                loop {
                    let message = match Message::read(&mut reader).await {
                        Ok(message) => message,
                        Err(error) => {
                            log::debug!("cast: the connection ended: {error}");
                            break;
                        }
                    };
                    let Ok(payload) = serde_json::from_str::<Value>(&message.payload) else {
                        continue;
                    };
                    if message.namespace != HEARTBEAT {
                        log::trace!("cast < {} {}", message.source, message.payload);
                    }
                    match (message.namespace.as_str(), kind(&payload)) {
                        (HEARTBEAT, "PING") => {
                            if shared.send(HEARTBEAT, &message.source, &json!({ "type": "PONG" })).await.is_err() {
                                break;
                            }
                        }
                        (CONNECTION, "CLOSE") => {
                            if message.source == PLATFORM {
                                break;
                            }
                            let _ = events.send(Event::ApplicationClosed(message.source.clone()));
                        }
                        (RECEIVER, "RECEIVER_STATUS") => {
                            if let Some(status) = receiver_status(&payload) {
                                let _ = events.send(Event::Receiver(status));
                            }
                        }
                        (MEDIA, "MEDIA_STATUS") => {
                            let _ = events.send(Event::Media(media_statuses(&payload)));
                        }
                        _ => {}
                    }
                    let asked = payload["requestId"].as_u64().filter(|id| *id != 0);
                    if let Some(answer) = asked.and_then(|id| shared.waiting.lock().unwrap().remove(&id)) {
                        let _ = answer.send(payload);
                    }
                }
                // Whoever still waits for an answer hears that none comes.
                shared.waiting.lock().unwrap().clear();
                let _ = events.send(Event::Closed);
            })
        };
        let beating = {
            let shared = shared.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(HEARTBEAT_INTERVAL).await;
                    if shared.send(HEARTBEAT, PLATFORM, &json!({ "type": "PING" })).await.is_err() {
                        break;
                    }
                }
            })
        };
        Ok((Receiver { shared, tasks: vec![reading, beating] }, heard))
    }

    /// What runs on the receiver, and how loud it is.
    pub async fn status(&self) -> Result<ReceiverStatus, Error> {
        let answer = self.shared.ask(RECEIVER, PLATFORM, json!({ "type": "GET_STATUS" }), PATIENCE).await?;
        receiver_status(&answer).ok_or(Error::Malformed)
    }

    /// Starts an application, or joins it when it runs already.
    pub async fn launch(&self, app_id: &str) -> Result<Session, Error> {
        let answer = self.shared.ask(RECEIVER, PLATFORM, json!({ "type": "LAUNCH", "appId": app_id }), PATIENCE).await?;
        if kind(&answer) != "RECEIVER_STATUS" {
            return Err(refusal(&answer));
        }
        let status = receiver_status(&answer).ok_or(Error::Malformed)?;
        let application = status
            .applications
            .into_iter()
            .find(|application| application.app_id == app_id)
            .ok_or_else(|| Error::Refused("the application did not start".into()))?;
        self.join(&application).await
    }

    /// Speaks to an application that runs already.
    pub async fn join(&self, application: &Application) -> Result<Session, Error> {
        self.shared.send(CONNECTION, &application.transport_id, &json!({ "type": "CONNECT" })).await?;
        Ok(Session {
            app_id: application.app_id.clone(),
            id: application.session_id.clone(),
            transport: application.transport_id.clone(),
        })
    }

    /// Stops the application, which leaves the receiver with its own screen.
    pub async fn quit(&self, session: &Session) -> Result<(), Error> {
        self.shared.ask(RECEIVER, PLATFORM, json!({ "type": "STOP", "sessionId": session.id }), PATIENCE).await?;
        Ok(())
    }

    /// Sets how loud the receiver is, from 0 to 1.
    pub async fn set_volume(&self, level: f64) -> Result<(), Error> {
        let payload = json!({ "type": "SET_VOLUME", "volume": { "level": level.clamp(0.0, 1.0) } });
        self.shared.ask(RECEIVER, PLATFORM, payload, PATIENCE).await?;
        Ok(())
    }

    pub async fn set_muted(&self, muted: bool) -> Result<(), Error> {
        let payload = json!({ "type": "SET_VOLUME", "volume": { "muted": muted } });
        self.shared.ask(RECEIVER, PLATFORM, payload, PATIENCE).await?;
        Ok(())
    }

    async fn media(&self, session: &Session, payload: Value, patience: Duration) -> Result<Vec<MediaStatus>, Error> {
        let answer = self.shared.ask(MEDIA, &session.transport, payload, patience).await?;
        if kind(&answer) != "MEDIA_STATUS" {
            return Err(refusal(&answer));
        }
        Ok(media_statuses(&answer))
    }

    /// Has the receiver fetch and play something.
    pub async fn load(&self, session: &Session, load: &Load) -> Result<MediaStatus, Error> {
        let statuses = self.media(session, load.payload(&session.id), LOAD_PATIENCE).await?;
        statuses.into_iter().next().ok_or(Error::Malformed)
    }

    /// What plays in the application; nothing when nothing was loaded.
    pub async fn media_status(&self, session: &Session) -> Result<Option<MediaStatus>, Error> {
        Ok(self.media(session, json!({ "type": "GET_STATUS" }), PATIENCE).await?.into_iter().next())
    }

    async fn command(&self, session: &Session, media: i64, mut payload: Value) -> Result<(), Error> {
        payload["mediaSessionId"] = json!(media);
        self.media(session, payload, PATIENCE).await?;
        Ok(())
    }

    pub async fn play(&self, session: &Session, media: i64) -> Result<(), Error> {
        self.command(session, media, json!({ "type": "PLAY" })).await
    }

    pub async fn pause(&self, session: &Session, media: i64) -> Result<(), Error> {
        self.command(session, media, json!({ "type": "PAUSE" })).await
    }

    /// Ends what plays; the application stays.
    pub async fn stop(&self, session: &Session, media: i64) -> Result<(), Error> {
        self.command(session, media, json!({ "type": "STOP" })).await
    }

    /// Goes to a place in what plays, in seconds.
    pub async fn seek(&self, session: &Session, media: i64, seconds: f64) -> Result<(), Error> {
        self.command(session, media, json!({ "type": "SEEK", "currentTime": seconds })).await
    }

    /// Chooses the tracks of sound and text that are on; none of a kind
    /// switches that kind off.
    pub async fn choose_tracks(&self, session: &Session, media: i64, tracks: &[i64]) -> Result<(), Error> {
        self.command(session, media, json!({ "type": "EDIT_TRACKS_INFO", "activeTrackIds": tracks })).await
    }
}

#[cfg(test)]
mod tests;
