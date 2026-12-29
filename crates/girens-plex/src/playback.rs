//! Transcoding and progress reporting.

use girens_model::http::Method;
use url::Url;

use girens_model::plays::{format_name, Plays, Step};

use crate::model::{Item, Part, Stream};
use crate::server::LIBRARY_IDENTIFIER;
use crate::{PlexServer, Result};

/// The client profile the transcoder uses for streams played by Girens.
#[cfg(not(target_vendor = "apple"))]
const TRANSCODE_PLATFORM: &str = "Chrome";
/// The player of iOS and macOS plays what Safari plays.
#[cfg(target_vendor = "apple")]
const TRANSCODE_PLATFORM: &str = "Safari";

/// How the transcoder hands over what it makes: as a list of short files,
/// which is DASH for mpv and a browser. The player of iOS and macOS only knows HLS.
#[cfg(not(target_vendor = "apple"))]
const TRANSCODE_PROTOCOL: &str = "dash";
#[cfg(target_vendor = "apple")]
const TRANSCODE_PROTOCOL: &str = "hls";

/// The name of the list in that protocol.
#[cfg(not(target_vendor = "apple"))]
const TRANSCODE_LIST: &str = "start.mpd";
#[cfg(target_vendor = "apple")]
const TRANSCODE_LIST: &str = "start.m3u8";

/// A client profile with nothing in it. The one of [`TRANSCODE_PLATFORM`]
/// turns all sound into stereo AAC whatever is asked on top of it; this one
/// only knows [`SURROUND_TARGET`].
const SURROUND_PLATFORM: &str = "Generic";

/// What the transcoder may make with [`SURROUND_PLATFORM`]: the same DASH
/// stream, with Dolby and DTS sound left as it is in the file. Other sound
/// becomes AAC, with its channels kept.
#[cfg(not(target_vendor = "apple"))]
const SURROUND_TARGET: &str = "add-transcode-target(type=videoProfile&context=streaming\
&protocol=dash&container=mp4&videoCodec=h264&audioCodec=eac3,ac3,dca,truehd,aac)";

/// The same as an HLS stream, with the Dolby sound the player of iOS hands
/// on; it does not know DTS.
#[cfg(target_vendor = "apple")]
const SURROUND_TARGET: &str = "add-transcode-target(type=videoProfile&context=streaming\
&protocol=hls&container=mpegts&videoCodec=h264&audioCodec=eac3,ac3,aac)";

/// What holds video and sound for a player that tells what it plays.
#[cfg(not(target_vendor = "apple"))]
const TOLD_HOLDER: &str = "mp4";
#[cfg(target_vendor = "apple")]
const TOLD_HOLDER: &str = "mpegts";

/// What to ask the transcoder for.
#[derive(Debug, Clone, Default)]
pub struct TranscodeRequest {
    /// Identifies the transcode session; a fresh UUID per playback.
    pub session: String,
    /// `1920x1080`, `1280x720`, … Anything else is ignored.
    pub video_resolution: Option<String>,
    /// Start position in seconds.
    pub offset: u64,
    /// Leave Dolby and DTS sound as it is in the file, for a receiver to
    /// decode, where the transcoder would otherwise make stereo of it.
    pub keep_surround: bool,
    /// What a player says it plays: of the file that is kept, and only the
    /// rest converted.
    pub plays: Option<Plays>,
    /// What is converted in any case, as the player failed at less.
    pub at_least: Step,
}

/// The sound the transcoder keeps as it is for a player that plays it.
const KEPT_SOUND: [&str; 6] = ["eac3", "ac3", "dts", "truehd", "flac", "opus"];

/// The profile for a player that says what it plays, of this file. H.264 is
/// first: that is what the transcoder makes of other video. Other formats
/// are only named for a file that holds them and plays, so that nothing is
/// ever converted to them.
fn told_profile(plays: &Plays, at_least: Step, part: Option<&Part>) -> String {
    let codec = |stream: Option<&Stream>| stream.and_then(|one| one.codec.as_deref()).map(format_name);
    let mut video = "h264".to_owned();
    let mut holder = TOLD_HOLDER;
    let seen = codec(part.and_then(Part::video)).filter(|codec| {
        ["hevc", "av1"].contains(&codec.as_str())
            && !at_least.converts_video()
            && part.is_some_and(|part| plays.video_misses(part).is_none())
    });
    if let Some(codec) = seen {
        video = format!("{video},{codec}");
        holder = "mp4";
    }
    // The name Plex has for DTS.
    let named = |codec: &str| if codec == "dts" { "dca".to_owned() } else { codec.to_owned() };
    let mut sound: Vec<String> = Vec::new();
    if !at_least.converts_sound() {
        let heard = part.and_then(Part::chosen_sound).filter(|stream| plays.sound_misses(stream).is_none());
        sound.extend(codec(heard).filter(|codec| KEPT_SOUND.contains(&codec.as_str())).map(|codec| named(&codec)));
        // Dolby Digital keeps the channels of what does not play.
        if sound.is_empty() && plays.hears("ac3") {
            sound.push("ac3".into());
        }
    }
    sound.push("aac".into());
    let mut profile = format!(
        "add-transcode-target(type=videoProfile&context=streaming&protocol={TRANSCODE_PROTOCOL}\
         &container={holder}&videoCodec={video}&audioCodec={})",
        sound.join(",")
    );
    let mut limit = |scope: &str, codec: &str, name: &str, most: u32| {
        profile.push_str(&format!("+add-limitation(scope={scope}&scopeName={codec}&type=upperBound&name={name}&value={most})"));
    };
    for codec in video.split(',') {
        let Some(format) = plays.video(codec) else {
            continue;
        };
        if let Some(depth) = format.depth {
            limit("videoCodec", codec, "video.bitDepth", depth);
        }
        if let Some((width, height)) = format.size {
            limit("videoCodec", codec, "video.width", width);
            limit("videoCodec", codec, "video.height", height);
        }
    }
    for codec in &sound {
        if let Some(channels) = plays.sound(&format_name(codec)).and_then(|format| format.channels) {
            limit("videoAudioCodec", codec, "audio.channels", channels);
        }
    }
    profile
}

impl TranscodeRequest {
    /// What the player says it plays, for an item with video.
    fn told(&self, item: &Item) -> Option<&Plays> {
        self.plays.as_ref().filter(|plays| plays.tells_video() && !item.kind.is_audio())
    }

    /// The client profile to ask the transcoder with.
    fn platform(&self, item: &Item) -> &'static str {
        if self.told(item).is_some() || (self.keep_surround && !item.kind.is_audio()) {
            SURROUND_PLATFORM
        } else {
            TRANSCODE_PLATFORM
        }
    }

    /// The parameters that select that profile. mpv opens the stream
    /// without our headers, so the decision and the stream both carry them.
    fn profile<'a>(&self, item: &Item, extra: &'a str) -> Vec<(&'static str, &'a str)> {
        let platform = self.platform(item);
        let mut params = vec![("X-Plex-Platform", platform)];
        if platform == SURROUND_PLATFORM {
            params.push(("X-Plex-Client-Profile-Name", platform));
            params.push(("X-Plex-Client-Profile-Extra", extra));
        }
        params
    }

    /// What such a profile holds.
    fn extra(&self, item: &Item) -> String {
        match self.told(item) {
            Some(plays) => told_profile(plays, self.at_least, item.parts().next()),
            None => SURROUND_TARGET.to_owned(),
        }
    }
}

pub use girens_model::PlaybackState;

fn state_name(state: PlaybackState) -> &'static str {
    match state {
        PlaybackState::Playing => "playing",
        PlaybackState::Paused => "paused",
        PlaybackState::Stopped => "stopped",
    }
}

fn stream_type(item: &Item) -> &'static str {
    if item.kind.is_audio() {
        "audio"
    } else {
        "video"
    }
}

fn valid_resolution(resolution: Option<&str>) -> Option<&str> {
    resolution.filter(|value| {
        matches!(value.split_once('x'), Some((width, height))
            if !width.is_empty() && !height.is_empty()
                && width.bytes().all(|b| b.is_ascii_digit())
                && height.bytes().all(|b| b.is_ascii_digit()))
    })
}

impl PlexServer {
    /// Asks the server to decide how it will transcode `item`. Has to be
    /// called before the stream of the same session is opened.
    pub async fn transcode_decision(&self, item: &Item, request: &TranscodeRequest) -> Result<()> {
        let extra = request.extra(item);
        let copied = |converted: bool| if converted { "0" } else { "1" };
        let mut params = vec![
            ("hasMDE", "1"),
            ("path", item.key.as_str()),
            ("session", request.session.as_str()),
            ("protocol", TRANSCODE_PROTOCOL),
            ("directPlay", "0"),
            ("directStream", copied(request.at_least.converts_video())),
            ("fastSeek", "1"),
            ("mediaIndex", "0"),
            ("partIndex", "0"),
            ("location", "lan"),
            ("autoAdjustQuality", "0"),
            ("directStreamAudio", copied(request.at_least.converts_sound())),
            ("subtitles", "burn"),
            ("subtitleSize", "100"),
            ("copyts", "1"),
            ("audioBoost", "100"),
        ];
        params.extend(request.profile(item, &extra));
        if let Some(resolution) = valid_resolution(request.video_resolution.as_deref()) {
            params.push(("videoResolution", resolution));
        }
        let path = format!("/{}/:/transcode/universal/decision", stream_type(item));
        // The transcoder picks its client profile from the platform. mpv opens
        // the stream without our headers, so only the `X-Plex-Platform` query
        // parameter counts there; the decision has to be made for the same
        // platform. With the default "Linux" header the server answers 400,
        // which the Python version silently ignored.
        self.request_as_platform::<serde::de::IgnoredAny>(request.platform(item), &path, &params)
            .await
            .map(drop)
    }

    /// The list the player plays for a transcoded item: a DASH manifest,
    /// or an HLS list on iOS.
    pub fn transcode_url(&self, item: &Item, request: &TranscodeRequest) -> Url {
        let offset = request.offset.to_string();
        let extra = request.extra(item);
        let mut params = vec![
            ("path", item.key.as_str()),
            ("mediaIndex", "0"),
            ("partIndex", "0"),
            ("protocol", TRANSCODE_PROTOCOL),
            ("fastSeek", "1"),
            ("copyts", "1"),
            ("offset", offset.as_str()),
            ("session", request.session.as_str()),
        ];
        params.extend(request.profile(item, &extra));
        if let Some(resolution) = valid_resolution(request.video_resolution.as_deref()) {
            params.push(("videoResolution", resolution));
        }
        let path = format!("/{}/:/transcode/universal/{TRANSCODE_LIST}", stream_type(item));
        self.url(&path, &params, true)
    }

    /// A transcoded version of `item` as one Matroska stream, to download
    /// for offline use. End the session with [`Self::stop_transcode_session`].
    pub fn transcode_download_url(&self, item: &Item, request: &TranscodeRequest) -> Url {
        let mut params = vec![
            ("path", item.key.as_str()),
            ("mediaIndex", "0"),
            ("partIndex", "0"),
            ("protocol", "http"),
            ("directPlay", "0"),
            ("directStream", "1"),
            ("X-Plex-Platform", TRANSCODE_PLATFORM),
            ("session", request.session.as_str()),
        ];
        if let Some(resolution) = valid_resolution(request.video_resolution.as_deref()) {
            params.push(("videoResolution", resolution));
        }
        let path = format!("/{}/:/transcode/universal/start", stream_type(item));
        self.url(&path, &params, true)
    }

    pub async fn stop_transcode_session(&self, item: &Item, session: &str) -> Result<()> {
        let path = format!("/{}/:/transcode/universal/stop", stream_type(item));
        self.request::<serde::de::IgnoredAny>(Method::GET, &path, &[("session", session)])
            .await
            .map(drop)
    }

    /// Keeps a transcode session alive; call every 30 seconds.
    pub async fn ping_transcode_session(&self, item: &Item, session: &str) -> Result<()> {
        let path = format!("/{}/:/transcode/universal/ping", stream_type(item));
        self.request::<serde::de::IgnoredAny>(Method::GET, &path, &[("session", session)])
            .await
            .map(drop)
    }

    /// Reports the playback position (milliseconds) so the server can track
    /// resume points, watched state and "now playing".
    pub async fn update_timeline(
        &self,
        item: &Item,
        position: u64,
        state: PlaybackState,
        session: Option<&str>,
    ) -> Result<()> {
        let rating_key = item.rating_key.to_string();
        let position = position.to_string();
        let duration = item.duration.unwrap_or(0).to_string();
        let play_queue_item = item.play_queue_item_id.map(|id| id.to_string());
        let mut params = vec![
            ("ratingKey", rating_key.as_str()),
            ("key", item.key.as_str()),
            ("identifier", LIBRARY_IDENTIFIER),
            ("time", position.as_str()),
            ("state", state_name(state)),
            ("duration", duration.as_str()),
        ];
        if let Some(id) = &play_queue_item {
            params.push(("playQueueItemID", id));
        }
        if let Some(session) = session {
            params.push(("X-Plex-Provider-Version", "5.1"));
            params.push(("X-Plex-Session-Identifier", session));
        }
        self.request::<serde::de::IgnoredAny>(Method::GET, "/:/timeline", &params)
            .await
            .map(drop)
    }
}
