//! A Chromecast as what plays: it stands in for mpv as the player of an
//! interface does (see [`super::engine`]), taking the same words and
//! passing them on to the receiver, which fetches and plays by itself.
//!
//! The receiver tells where playback is only when something changes, so
//! in between the place is counted on from the last it told.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

use girens_cast::{Event, Load, MediaStatus, PlayerState, Receiver, Session};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::engine::{self, Page, Told, Value};
use crate::{runtime, task};

/// How often the place in what plays is told.
const TICK: Duration = Duration::from_secs(1);

/// How long the receiver gets to do a pause or play that was asked for,
/// before what it tells counts again.
const SETTLE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq)]
struct Track {
    id: i64,
    /// As mpv names it: `audio`, `sub` or `video`.
    kind: &'static str,
    title: Option<String>,
    language: Option<String>,
}

struct Known {
    loaded: bool,
    /// What plays, by the number the receiver gave it.
    media: Option<i64>,
    paused: bool,
    /// Whether the receiver plays on by itself now.
    running: bool,
    time: f64,
    told: Instant,
    duration: Option<f64>,
    /// As mpv has it: 100 is all of it.
    volume: f64,
    muted: bool,
    tracks: Vec<Track>,
    audio: Option<i64>,
    text: Option<i64>,
    /// Where what is loaded next starts, in seconds.
    start: f64,
    /// A load or a seek was asked for, and the receiver has yet to go on.
    restarting: bool,
    /// When pause or play was last asked for here: what the receiver tells
    /// right after may still be of before it.
    asked: Option<Instant>,
    /// What the receiver told while a load was not answered yet: which of
    /// it is about what was loaded shows once the answer names it.
    early: Vec<MediaStatus>,
    /// What the interface shows with what plays.
    title: Option<String>,
    subtitle: Option<String>,
    image: Option<String>,
}

struct Inner {
    /// What it is, as it tells who looks for it: `Chromecast Ultra`.
    model: RefCell<String>,
    receiver: Arc<Receiver>,
    session: Session,
    known: RefCell<Known>,
    tasks: RefCell<Vec<task::JoinHandle>>,
    /// What is sent to the receiver, one after the other: a play that was
    /// asked for after a pause arrives after it.
    sends: UnboundedSender<Job>,
    /// Called once when the receiver is gone, or stopped the application.
    gone: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// Something to send, and what to call it when it fails.
type Job = (&'static str, std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), girens_cast::Error>> + Send>>);

/// The receiver as a player. Cloning gives another hold on the same one.
#[derive(Clone)]
pub struct CastPage(Rc<Inner>);

fn content_type(url: &str) -> &'static str {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    match path.rsplit('.').next().unwrap_or_default() {
        "m3u8" => "application/x-mpegURL",
        "mpd" => "application/dash+xml",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" | "m4b" | "aac" => "audio/mp4",
        "webm" => "video/webm",
        _ => "video/mp4",
    }
}

/// The video a receiver plays, by its model: only of those for a 4K screen
/// is it known that they play more than H.264. Another gets what every
/// receiver plays.
fn played_video(model: &str) -> &'static str {
    match model {
        "Chromecast Ultra" | "Chromecast with Google TV" | "Google TV Streamer" => {
            "h264:8:3840x2160,hevc:10:3840x2160,vp9:10:3840x2160,hdr10,hlg"
        }
        _ => "h264:8:1920x1080",
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Double(number) => Some(*number),
        Value::Int(number) => Some(*number as f64),
        Value::Text(text) => text.parse().ok(),
        Value::Flag(_) => None,
    }
}

impl CastPage {
    /// Connects to the receiver at `address` and starts its media receiver.
    pub async fn connect(address: std::net::SocketAddr) -> Result<Self, girens_cast::Error> {
        let (receiver, events, session, volume) = runtime::run(async move {
            let (receiver, mut events) = Receiver::connect(address).await?;
            let session = receiver.launch(girens_cast::DEFAULT_MEDIA_RECEIVER).await?;
            let volume = receiver.status().await.ok().and_then(|status| status.volume);
            // While the application starts the receiver tells what ran
            // before it: heard later, that would read as the application
            // being gone, and the receiver would be let go of at once.
            while events.try_recv().is_ok() {}
            Ok::<_, girens_cast::Error>((receiver, events, session, volume))
        })
        .await?;
        let page = Self::over(receiver, events, session);
        if let Some(volume) = volume {
            page.heard_volume(volume);
        }
        Ok(page)
    }

    /// Tells what the receiver is, by which it is known what it plays.
    pub fn set_model(&self, model: &str) {
        self.0.model.replace(model.to_owned());
    }

    /// The same for a receiver that is connected to already.
    pub fn over(receiver: Receiver, mut events: UnboundedReceiver<Event>, session: Session) -> Self {
        let (sends, mut jobs) = tokio::sync::mpsc::unbounded_channel::<Job>();
        // Ends by itself when the last hold on the receiver is let go of.
        task::spawn_local(async move {
            runtime::run(async move {
                while let Some((what, job)) = jobs.recv().await {
                    if let Err(error) = job.await {
                        log::warn!("The receiver did not {what}: {error}");
                    }
                }
            })
            .await;
        });
        let page = CastPage(Rc::new(Inner {
            model: RefCell::default(),
            sends,
            receiver: Arc::new(receiver),
            session,
            known: RefCell::new(Known {
                loaded: false,
                media: None,
                paused: true,
                running: false,
                time: 0.0,
                told: Instant::now(),
                duration: None,
                volume: 100.0,
                muted: false,
                tracks: Vec::new(),
                audio: None,
                text: None,
                start: 0.0,
                restarting: false,
                asked: None,
                early: Vec::new(),
                title: None,
                subtitle: None,
                image: None,
            }),
            tasks: RefCell::default(),
            gone: RefCell::new(None),
        }));
        let weak = Rc::downgrade(&page.0);
        let hearing = task::spawn_local(async move {
            while let Some(event) = events.recv().await {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                CastPage(inner).heard(event);
            }
        });
        let weak = Rc::downgrade(&page.0);
        let ticking = task::spawn_local(async move {
            loop {
                task::sleep(TICK).await;
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                let known = inner.known.borrow();
                if known.loaded && known.running {
                    let now = CastPage::place(&known);
                    drop(known);
                    engine::tell(Told::Property { name: "time-pos".into(), value: Value::Double(now) });
                }
            }
        });
        page.0.tasks.borrow_mut().extend([hearing, ticking]);
        page
    }

    /// Has `gone` called, once, when the receiver leaves or its application
    /// is stopped from elsewhere.
    pub fn on_gone(&self, gone: impl FnOnce() + 'static) {
        self.0.gone.replace(Some(Box::new(gone)));
    }

    /// What the receiver shows with what is loaded next.
    pub fn show(&self, title: Option<String>, subtitle: Option<String>, image: Option<String>) {
        let mut known = self.0.known.borrow_mut();
        known.title = title;
        known.subtitle = subtitle;
        known.image = image;
    }

    /// Stops the application on the receiver and lets go of it.
    pub fn leave(&self) {
        for task in self.0.tasks.borrow_mut().drain(..) {
            task.abort();
        }
        self.0.gone.take();
        // After what was sent before it, the stop of what played among it.
        self.send("close", |receiver, session| async move { receiver.quit(&session).await });
    }

    /// Lets go of the receiver and leaves it playing: nothing is heard of
    /// it or sent to it any more, and its application is not stopped. What
    /// is stopped here after this ends here alone.
    pub fn forget(&self) {
        for task in self.0.tasks.borrow_mut().drain(..) {
            task.abort();
        }
        self.0.gone.take();
        // Without a number for what plays, nothing reaches the receiver.
        self.0.known.borrow_mut().media = None;
    }

    fn place(known: &Known) -> f64 {
        let on = if known.running { known.told.elapsed().as_secs_f64() } else { 0.0 };
        let now = known.time + on;
        known.duration.map_or(now, |duration| now.min(duration))
    }

    /// Sends something to the receiver; what it answers comes as an event.
    fn send<F, Fut>(&self, what: &'static str, work: F)
    where
        F: FnOnce(Arc<Receiver>, Session) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<(), girens_cast::Error>> + Send + 'static,
    {
        let _ = self.0.sends.send((what, Box::pin(work(self.0.receiver.clone(), self.0.session.clone()))));
    }

    fn heard_volume(&self, volume: girens_cast::Volume) {
        let mut known = self.0.known.borrow_mut();
        if let Some(level) = volume.level {
            known.volume = level * 100.0;
        }
        if let Some(muted) = volume.muted {
            known.muted = muted;
        }
    }

    fn left(&self) {
        let was_loaded = std::mem::replace(&mut self.0.known.borrow_mut().loaded, false);
        // First, so that whoever hears of the end knows why it ended.
        if let Some(gone) = self.0.gone.take() {
            gone();
        }
        if was_loaded {
            engine::tell(Told::EndFile);
        }
    }

    fn heard(&self, event: Event) {
        match event {
            Event::Media(statuses) => {
                if let Some(status) = statuses.into_iter().next_back() {
                    self.heard_media(status);
                }
            }
            Event::Receiver(status) => {
                if let Some(volume) = status.volume {
                    self.heard_volume(volume);
                }
                let runs = status.applications.iter().any(|application| application.session_id == self.0.session.id);
                if !runs {
                    self.left();
                }
            }
            Event::ApplicationClosed(_) | Event::Closed => self.left(),
        }
    }

    fn heard_media(&self, status: MediaStatus) {
        let mut tell: Vec<Told> = Vec::new();
        {
            let mut known = self.0.known.borrow_mut();
            if !known.loaded {
                return;
            }
            // What was loaded before still tells that it made way: that is
            // not about what plays now. Which one plays now is known once
            // the load is answered.
            match known.media {
                None => {
                    known.early.push(status);
                    return;
                }
                Some(media) if media != status.media_session_id => return,
                Some(_) => {}
            }
            known.time = status.current_time;
            known.told = Instant::now();
            if let Some(media) = &status.media {
                if media.duration.is_some() {
                    known.duration = media.duration;
                }
                let tracks: Vec<Track> = media
                    .tracks
                    .iter()
                    .map(|track| Track {
                        id: track.track_id,
                        kind: match track.kind.as_str() {
                            "TEXT" => "sub",
                            "AUDIO" => "audio",
                            _ => "video",
                        },
                        title: track.name.clone(),
                        language: track.language.clone(),
                    })
                    .collect();
                if tracks != known.tracks {
                    tell.push(Told::Property { name: "track-list/count".into(), value: Value::Int(tracks.len() as i64) });
                    known.tracks = tracks;
                }
            }
            let of = |kind: &str| {
                status.active_track_ids.iter().copied().find(|id| known.tracks.iter().any(|track| track.id == *id && track.kind == kind))
            };
            (known.audio, known.text) = (of("audio"), of("sub"));

            let state = status.player_state;
            known.running = state == PlayerState::Playing;
            match state {
                PlayerState::Playing | PlayerState::Paused => {
                    let paused = state == PlayerState::Paused;
                    if std::mem::take(&mut known.restarting) {
                        tell.push(Told::PlaybackRestart);
                    }
                    // What was just asked for here stands until the receiver
                    // had the time to do it; a remote control of the
                    // television is heard after that.
                    let settling = known.asked.is_some_and(|asked| asked.elapsed() < SETTLE);
                    if settling && paused != known.paused {
                        known.running = false;
                    } else {
                        known.asked = None;
                        if std::mem::replace(&mut known.paused, paused) != paused {
                            tell.push(Told::Property { name: "pause".into(), value: Value::Flag(paused) });
                        }
                    }
                    tell.push(Told::Property { name: "time-pos".into(), value: Value::Double(status.current_time) });
                }
                PlayerState::Idle => match status.idle_reason.as_deref() {
                    Some("FINISHED") => {
                        tell.push(Told::Property { name: "eof-reached".into(), value: Value::Flag(true) });
                    }
                    Some("ERROR") => {
                        known.loaded = false;
                        tell.push(Told::Failed("the receiver could not play it".into()));
                    }
                    // Stopped from elsewhere, or made way for something else.
                    Some(_) => {
                        known.loaded = false;
                        tell.push(Told::EndFile);
                    }
                    None => {}
                },
                PlayerState::Buffering | PlayerState::Other => {}
            }
        }
        for told in tell {
            engine::tell(told);
        }
    }

    fn load(&self, url: &str) {
        let load = {
            let mut known = self.0.known.borrow_mut();
            known.loaded = true;
            known.media = None;
            known.running = false;
            known.time = known.start;
            known.told = Instant::now();
            known.duration = None;
            known.tracks.clear();
            (known.audio, known.text) = (None, None);
            known.restarting = true;
            known.early.clear();
            Load {
                url: url.to_owned(),
                content_type: content_type(url).into(),
                title: known.title.clone(),
                subtitle: known.subtitle.clone(),
                image: known.image.clone(),
                start: known.start,
                paused: known.paused,
                ..Load::default()
            }
        };
        let (receiver, session) = (self.0.receiver.clone(), self.0.session.clone());
        let weak: Weak<Inner> = Rc::downgrade(&self.0);
        let url = url.to_owned();
        task::spawn_local(async move {
            let loaded = runtime::run(async move { receiver.load(&session, &load).await }).await;
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let error = match loaded {
                Ok(status) => {
                    // From here on it is known what the receiver tells about.
                    let early = {
                        let mut known = inner.known.borrow_mut();
                        if !known.loaded || known.media.is_some() {
                            return;
                        }
                        known.media = Some(status.media_session_id);
                        std::mem::take(&mut known.early)
                    };
                    let page = CastPage(inner);
                    let media = status.media_session_id;
                    // What was asked for while it loaded could not be sent.
                    let wanted = page.0.known.borrow().paused;
                    page.0.known.borrow_mut().asked = None;
                    page.heard_media(status);
                    for status in early.into_iter().filter(|status| status.media_session_id == media) {
                        page.heard_media(status);
                    }
                    let now = page.0.known.borrow().paused;
                    if now != wanted {
                        page.set("pause", Value::Flag(wanted));
                    }
                    return;
                }
                Err(error) => error,
            };
            log::warn!("The receiver did not load {}: {error}", url.split('?').next().unwrap_or_default());
            let mut known = inner.known.borrow_mut();
            if known.loaded && known.media.is_none() {
                known.loaded = false;
                drop(known);
                engine::tell(Told::Failed(error.to_string()));
            }
        });
    }

    fn seek(&self, seconds: f64) {
        let media = {
            let mut known = self.0.known.borrow_mut();
            let Some(media) = known.media.filter(|_| known.loaded) else {
                return;
            };
            known.time = seconds.max(0.0);
            known.told = Instant::now();
            known.restarting = true;
            media
        };
        let seconds = seconds.max(0.0);
        self.send("seek", move |receiver, session| async move { receiver.seek(&session, media, seconds).await });
    }

    fn choose_tracks(&self) {
        let (media, tracks) = {
            let known = self.0.known.borrow();
            let Some(media) = known.media.filter(|_| known.loaded) else {
                return;
            };
            (media, known.audio.into_iter().chain(known.text).collect::<Vec<_>>())
        };
        self.send("change tracks", move |receiver, session| async move {
            receiver.choose_tracks(&session, media, &tracks).await
        });
    }
}

impl Page for CastPage {
    fn set(&self, name: &str, value: Value) {
        match name {
            "start" => self.0.known.borrow_mut().start = number(&value).unwrap_or(0.0),
            "pause" => {
                let Value::Flag(paused) = value else {
                    return;
                };
                let media = {
                    let mut known = self.0.known.borrow_mut();
                    if std::mem::replace(&mut known.paused, paused) == paused {
                        return;
                    }
                    // Counted on from here, until the receiver tells.
                    known.time = Self::place(&known);
                    known.told = Instant::now();
                    known.running = false;
                    known.asked = Some(Instant::now());
                    known.media.filter(|_| known.loaded)
                };
                // As mpv tells of a property that was set: who shows the
                // button hears it at once.
                engine::tell(Told::Property { name: "pause".into(), value: Value::Flag(paused) });
                let Some(media) = media else {
                    return;
                };
                self.send("pause or play", move |receiver, session| async move {
                    if paused {
                        receiver.pause(&session, media).await
                    } else {
                        receiver.play(&session, media).await
                    }
                });
            }
            "playback-time" | "time-pos" => {
                if let Some(seconds) = number(&value) {
                    self.seek(seconds);
                }
            }
            "volume" => {
                let Some(volume) = number(&value) else {
                    return;
                };
                self.0.known.borrow_mut().volume = volume;
                engine::tell(Told::Property { name: "volume".into(), value: Value::Double(volume) });
                self.send("change the volume", move |receiver, _| async move { receiver.set_volume(volume / 100.0).await });
            }
            "mute" => {
                let Value::Flag(muted) = value else {
                    return;
                };
                self.0.known.borrow_mut().muted = muted;
                engine::tell(Told::Property { name: "mute".into(), value: Value::Flag(muted) });
                self.send("mute", move |receiver, _| async move { receiver.set_muted(muted).await });
            }
            "aid" | "sid" => {
                // A number is a track; anything else (`no`) is none.
                let track = number(&value).map(|id| id as i64);
                {
                    let mut known = self.0.known.borrow_mut();
                    if name == "aid" {
                        // Sound cannot be off on a receiver.
                        let Some(track) = track else {
                            return;
                        };
                        known.audio = Some(track);
                    } else {
                        known.text = track;
                    }
                }
                self.choose_tracks();
            }
            _ => {}
        }
    }

    fn get(&self, name: &str) -> Option<Value> {
        let known = self.0.known.borrow();
        match name {
            "pause" => Some(Value::Flag(known.paused)),
            "time-pos" | "playback-time" => known.loaded.then(|| Value::Double(Self::place(&known))),
            "duration" => known.duration.map(Value::Double),
            "volume" => Some(Value::Double(known.volume)),
            "mute" => Some(Value::Flag(known.muted)),
            "aid" => known.audio.map(Value::Int),
            "sid" => known.text.map(Value::Int),
            "track-list/count" => Some(Value::Int(known.tracks.len() as i64)),
            "played-video" => Some(Value::Text(played_video(&self.0.model.borrow()).into())),
            // What every receiver plays, of AAC only stereo in a video;
            // other sound the server converts.
            "played-sound" => Some(Value::Text("aac:2,mp3,opus,vorbis,flac".into())),
            "played-containers" => Some(Value::Text("mp4,webm,mp3,flac,ogg,wav".into())),
            _ => {
                let mut parts = name.strip_prefix("track-list/")?.split('/');
                let track = known.tracks.get(parts.next()?.parse::<usize>().ok()?)?;
                match parts.next()? {
                    "type" => Some(Value::Text(track.kind.into())),
                    "id" => Some(Value::Int(track.id)),
                    "title" => track.title.clone().map(Value::Text),
                    "lang" => track.language.clone().map(Value::Text),
                    "selected" => Some(Value::Flag(Some(track.id) == known.audio || Some(track.id) == known.text)),
                    _ => None,
                }
            }
        }
    }

    fn command(&self, name: &str, args: &[&str]) -> Result<(), String> {
        match name {
            "loadfile" => {
                let url = args.first().ok_or("no address to load")?;
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    return Err("a receiver only plays what it can fetch from a server".into());
                }
                self.load(url);
            }
            "stop" => {
                let media = {
                    let mut known = self.0.known.borrow_mut();
                    if !std::mem::replace(&mut known.loaded, false) {
                        return Ok(());
                    }
                    known.running = false;
                    known.media.take()
                };
                if let Some(media) = media {
                    self.send("stop", move |receiver, session| async move { receiver.stop(&session, media).await });
                }
                engine::tell(Told::EndFile);
            }
            "seek" => {
                let by: f64 = args.first().and_then(|by| by.parse().ok()).ok_or("no time to seek by")?;
                let absolute = args.get(1).is_some_and(|how| how.starts_with("absolute"));
                let from = if absolute { 0.0 } else { Self::place(&self.0.known.borrow()) };
                self.seek(from + by);
            }
            // Text that is not in the stream cannot be added once it plays.
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use girens_cast::wire::Message;
    use serde_json::{json, Value as Json};

    use super::*;

    /// A receiver that is played here: it answers as a real one does.
    async fn played_receiver(mut line: tokio::io::DuplexStream, heard: tokio::sync::mpsc::UnboundedSender<Json>) {
        let mut time = 0.0;
        while let Ok(message) = Message::read(&mut line).await {
            let payload: Json = serde_json::from_str(&message.payload).unwrap();
            let id = payload["requestId"].clone();
            let kind = payload["type"].as_str().unwrap().to_owned();
            let _ = heard.send(payload.clone());
            let answer = match kind.as_str() {
                "LAUNCH" | "GET_STATUS" if message.namespace.ends_with("receiver") => json!({
                    "type": "RECEIVER_STATUS", "requestId": id, "status": {
                        "applications": [{ "appId": "CC1AD845", "sessionId": "s", "transportId": "t" }],
                        "volume": { "level": 0.4, "muted": false },
                    },
                }),
                "LOAD" | "PLAY" | "PAUSE" | "SEEK" | "EDIT_TRACKS_INFO" | "STOP" => {
                    if kind == "LOAD" {
                        // As a real one does: what played before made way.
                        let before = json!({ "type": "MEDIA_STATUS", "requestId": 0, "status": [{
                            "mediaSessionId": 2, "playerState": "IDLE", "idleReason": "INTERRUPTED", "currentTime": 0.0,
                        }]});
                        let told = Message {
                            source: message.destination.clone(),
                            destination: "*".into(),
                            namespace: message.namespace.clone(),
                            payload: before.to_string(),
                        };
                        told.write(&mut line).await.unwrap();
                    }
                    if let Some(to) = payload["currentTime"].as_f64() {
                        time = to;
                    }
                    let state = match kind.as_str() {
                        "LOAD" if payload["autoplay"] == false => "PAUSED",
                        "PAUSE" => "PAUSED",
                        "STOP" => "IDLE",
                        _ => "PLAYING",
                    };
                    let mut status = json!({
                        "mediaSessionId": 3, "playerState": state, "currentTime": time,
                        "activeTrackIds": payload.get("activeTrackIds").cloned().unwrap_or(json!([1])),
                    });
                    if kind == "LOAD" {
                        status["media"] = json!({ "contentId": "x", "duration": 90.0, "tracks": [
                            { "trackId": 1, "type": "AUDIO", "name": "English", "language": "en" },
                            { "trackId": 2, "type": "TEXT", "name": "Nederlands", "language": "nl" },
                        ]});
                    }
                    if kind == "STOP" {
                        status["idleReason"] = json!("CANCELLED");
                    }
                    json!({ "type": "MEDIA_STATUS", "requestId": id, "status": [status] })
                }
                _ => continue,
            };
            let reply = Message {
                source: message.destination,
                destination: message.source,
                namespace: message.namespace,
                payload: answer.to_string(),
            };
            reply.write(&mut line).await.unwrap();
        }
    }

    async fn next(mpv: &engine::Mpv) -> Told {
        let started = Instant::now();
        loop {
            if let Some(told) = mpv.next_told() {
                return told;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "the receiver told nothing");
            task::sleep(Duration::from_millis(5)).await;
        }
    }

    async fn until(mpv: &engine::Mpv, wanted: Told) {
        while next(mpv).await != wanted {}
    }

    #[test]
    fn a_receiver_plays_in_the_words_of_mpv() {
        task::block_on(async {
            let (near, far) = tokio::io::duplex(1 << 16);
            let (heard, mut hears) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(played_receiver(far, heard));
            let (receiver, events) = Receiver::over(near).await.unwrap();
            let session = receiver.launch(girens_cast::DEFAULT_MEDIA_RECEIVER).await.unwrap();
            let page = CastPage::over(receiver, events, session);
            page.show(Some("A film".into()), None, None);
            engine::set_stand_in(Some(Rc::new(page.clone())));
            let mpv = engine::Mpv::new(|| {}).unwrap();

            // As the player loads: paused, from a place, until it is ready.
            mpv.set_property("pause", true).unwrap();
            mpv.set_property("start", 12.0).unwrap();
            mpv.command("loadfile", &["http://nas/film/master.m3u8?token=t", "replace"]).unwrap();
            until(&mpv, Told::PlaybackRestart).await;
            assert_eq!(mpv.get_property::<i64>("track-list/count").unwrap(), 2);
            assert_eq!(mpv.get_property::<String>("track-list/1/type").unwrap(), "sub");
            assert_eq!(mpv.get_property::<String>("track-list/1/lang").unwrap(), "nl");
            assert_eq!(mpv.get_property::<f64>("duration").unwrap(), 90.0);
            // As loud as the receiver said it is.
            assert_eq!(mpv.get_property::<f64>("volume").unwrap(), 40.0);
            assert!(mpv.get_property::<bool>("pause").unwrap());
            assert_eq!(mpv.get_property::<f64>("time-pos").unwrap(), 12.0);

            mpv.set_property("pause", false).unwrap();
            // Told at once, as mpv does: the button of the interface follows.
            until(&mpv, Told::Property { name: "pause".into(), value: Value::Flag(false) }).await;
            // The place counts on while it plays, and is told.
            loop {
                if let Told::Property { name, value: Value::Double(place) } = next(&mpv).await {
                    if name == "time-pos" && place > 12.5 {
                        break;
                    }
                }
            }

            mpv.set_property("sid", 2i64).unwrap();
            mpv.set_property("playback-time", 60.0).unwrap();
            until(&mpv, Told::PlaybackRestart).await;
            assert!(mpv.get_property::<f64>("time-pos").unwrap() >= 60.0);
            mpv.set_property("sid", "no").unwrap();
            mpv.command("stop", &[]).unwrap();
            until(&mpv, Told::EndFile).await;
            task::sleep(Duration::from_millis(50)).await;

            let sent: Vec<Json> = std::iter::from_fn(|| hears.try_recv().ok()).collect();
            let load = sent.iter().find(|payload| payload["type"] == "LOAD").unwrap();
            assert_eq!(load["media"]["contentType"], "application/x-mpegURL");
            assert_eq!(load["media"]["metadata"]["title"], "A film");
            assert_eq!(load["currentTime"], 12.0);
            assert_eq!(load["autoplay"], false);
            let tracks: Vec<&Json> =
                sent.iter().filter(|payload| payload["type"] == "EDIT_TRACKS_INFO").map(|payload| &payload["activeTrackIds"]).collect();
            assert_eq!(tracks, [&json!([1, 2]), &json!([1])]);
            let kinds: Vec<&str> = sent.iter().filter_map(|payload| payload["type"].as_str()).collect();
            assert!(kinds.ends_with(&["STOP"]), "{kinds:?}");
            assert!(kinds.contains(&"PLAY") && kinds.contains(&"SEEK"));

            engine::set_stand_in(None);
        });
    }

    #[test]
    fn a_receiver_that_leaves_ends_what_plays() {
        task::block_on(async {
            let (near, far) = tokio::io::duplex(1 << 16);
            let (heard, _hears) = tokio::sync::mpsc::unbounded_channel();
            let playing = tokio::spawn(played_receiver(far, heard));
            let (receiver, events) = Receiver::over(near).await.unwrap();
            let session = receiver.launch(girens_cast::DEFAULT_MEDIA_RECEIVER).await.unwrap();
            let page = CastPage::over(receiver, events, session);
            let gone = Rc::new(std::cell::Cell::new(false));
            page.on_gone({
                let gone = gone.clone();
                move || gone.set(true)
            });
            engine::set_stand_in(Some(Rc::new(page.clone())));
            let mpv = engine::Mpv::new(|| {}).unwrap();
            mpv.set_property("pause", false).unwrap();
            mpv.command("loadfile", &["http://nas/a.mp3"]).unwrap();
            until(&mpv, Told::PlaybackRestart).await;

            playing.abort();
            until(&mpv, Told::EndFile).await;
            assert!(gone.get());
            engine::set_stand_in(None);
        });
    }

    #[test]
    fn only_a_receiver_that_is_known_to_plays_more_than_every_one_does() {
        assert!(played_video("Google TV Streamer").contains("hevc:10"));
        assert_eq!(played_video("Chromecast"), "h264:8:1920x1080");
        assert_eq!(played_video(""), "h264:8:1920x1080");
    }

    #[test]
    fn what_a_receiver_cannot_fetch_is_refused() {
        assert_eq!(content_type("http://nas/a/b.FLAC?token=x.y"), "audio/flac");
        assert_eq!(content_type("http://nas/hls/1/master.m3u8?direct=true"), "application/x-mpegURL");
        assert_eq!(content_type("http://nas/file?token=t"), "video/mp4");
    }
}
