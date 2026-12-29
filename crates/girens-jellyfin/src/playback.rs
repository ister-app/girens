//! Having the server convert a file, and telling it what plays.

use serde_json::{json, Value};

use girens_model::model::{Item, StreamKind};
use girens_model::plays::{Plays, Step};
use girens_model::PlaybackState;

use crate::map::{self, TICKS_PER_MS};

/// A size to convert to, as the setting names it (`1280x720`), with the
/// bits a second that go with it.
pub(crate) struct Size {
    pub width: u32,
    pub height: u32,
    pub bitrate: u32,
}

/// Without a size the picture stays as large as it is.
const WHOLE: u32 = 120_000_000;

pub(crate) fn size(resolution: Option<&str>) -> Option<Size> {
    let (width, height) = resolution?.split_once('x')?;
    let (width, height): (u32, u32) = (width.parse().ok()?, height.parse().ok()?);
    if width == 0 || height == 0 {
        return None;
    }
    let bitrate = match height {
        0..=240 => 400_000,
        241..=360 => 800_000,
        361..=480 => 1_500_000,
        481..=576 => 2_500_000,
        577..=720 => 4_000_000,
        721..=1080 => 10_000_000,
        1081..=1440 => 20_000_000,
        _ => 40_000_000,
    };
    Some(Size {
        width,
        height,
        bitrate,
    })
}

/// What the server is told this player takes when it has to convert:
/// H.264 in short files, with the sound as AAC or, for a receiver that
/// decodes it, as it is in the file when that is Dolby.
fn profile(bitrate: u32, keep_surround: bool) -> Value {
    let (audio, channels) = if keep_surround {
        ("eac3,ac3,aac", "8")
    } else {
        ("aac", "2")
    };
    json!({
        "Name": "Girens",
        "MaxStreamingBitrate": bitrate,
        "MaxStaticBitrate": bitrate,
        "MusicStreamingTranscodingBitrate": 320_000,
        "DirectPlayProfiles": [],
        "TranscodingProfiles": [{
            "Container": "ts",
            "Type": "Video",
            "VideoCodec": "h264",
            "AudioCodec": audio,
            "Protocol": "hls",
            "Context": "Streaming",
            "MaxAudioChannels": channels,
            "MinSegments": 1,
            "BreakOnNonKeyFrames": true,
        }],
        "ContainerProfiles": [],
        "CodecProfiles": [],
        // None: subtitles of the file are drawn into the picture.
        "SubtitleProfiles": [],
    })
}

/// The sound a television decodes that the server can make, the best
/// first: what is in the file in another form becomes the first of these
/// the player says it plays.
const MADE_SOUND: [&str; 3] = ["eac3", "ac3", "aac"];

/// The video a player is given as it is in short files. The first it plays
/// is also what other video becomes, where the server may make that.
const FED_VIDEO: [&str; 3] = ["hevc", "h264", "av1"];

/// How far the player plays each format of video and sound: the server
/// converts what goes beyond it, and makes nothing that does.
fn limits(plays: &Plays) -> Vec<Value> {
    let most = |property: &str, value: u32| {
        json!({ "Condition": "LessThanEqual", "Property": property, "Value": value.to_string(), "IsRequired": false })
    };
    let mut limits = Vec::new();
    for codec in FED_VIDEO {
        let Some(format) = plays.video(codec) else {
            continue;
        };
        let mut conditions = Vec::new();
        conditions.extend(format.depth.map(|depth| most("VideoBitDepth", depth)));
        if let Some((width, height)) = format.size {
            conditions.extend([most("Width", width), most("Height", height)]);
        }
        if codec == "hevc" && !plays.shows_dolby_vision() {
            // The kind that has no other picture under it.
            conditions.push(json!({
                "Condition": "NotEquals", "Property": "VideoRangeType", "Value": "DOVI", "IsRequired": false,
            }));
        }
        if !conditions.is_empty() {
            limits.push(json!({ "Type": "Video", "Codec": codec, "Conditions": conditions }));
        }
    }
    for codec in MADE_SOUND {
        if let Some(channels) = plays.sound(codec).and_then(|format| format.channels) {
            limits.push(json!({
                "Type": "VideoAudio", "Codec": codec, "Conditions": [most("AudioChannels", channels)],
            }));
        }
    }
    limits
}

/// What the server is told a player takes that says what it plays: the
/// video as it is in the file where it plays that, in short files of MP4,
/// which is how HEVC keeps its HDR and Dolby Vision; and the sound as it is
/// where it plays that, else converted to the best it does. After it failed
/// at something it is given what every player takes.
fn told_profile(bitrate: u32, plays: &Plays, at_least: Step) -> Value {
    let video: Vec<&str> = FED_VIDEO.into_iter().filter(|codec| plays.video(codec).is_some()).collect();
    let sound: Vec<&str> = MADE_SOUND.into_iter().filter(|codec| plays.hears(codec)).collect();
    let video = if video.is_empty() || at_least.converts_video() { "h264".to_owned() } else { video.join(",") };
    let sound = if sound.is_empty() || at_least.converts_sound() { "aac".to_owned() } else { sound.join(",") };
    json!({
        "Name": "Girens",
        "MaxStreamingBitrate": bitrate,
        "MaxStaticBitrate": bitrate,
        "MusicStreamingTranscodingBitrate": 320_000,
        "DirectPlayProfiles": [],
        "TranscodingProfiles": [{
            "Container": "mp4",
            "Type": "Video",
            "VideoCodec": video,
            "AudioCodec": sound,
            "Protocol": "hls",
            "Context": "Streaming",
            "MaxAudioChannels": "6",
            "MinSegments": 1,
            "BreakOnNonKeyFrames": true,
        }],
        "ContainerProfiles": [],
        "CodecProfiles": limits(plays),
        "SubtitleProfiles": [],
    })
}

/// Whether a television plays the file in `container` when it is handed
/// over whole: not Matroska, which it only takes well in short files.
pub(crate) fn handed_whole(container: Option<&str>) -> bool {
    !container.is_some_and(|container| {
        let container = container.to_ascii_lowercase();
        container.contains("mkv") || container.contains("matroska")
    })
}

/// The place in its file of the stream of `kind` that is chosen for
/// `item`; `None` when there is none, or when it is in a file of its own.
pub(crate) fn chosen_index(item: &Item, kind: StreamKind) -> Option<i32> {
    item.media
        .first()?
        .parts
        .first()?
        .streams
        .iter()
        .find(|stream| stream.kind() == kind && stream.selected && !stream.is_external())
        .and_then(|stream| map::stream_index(stream.id))
}

/// What to ask the server to make a converted stream of `item`.
///
/// `told` is what a player says it plays, for a stream that keeps of the
/// file what that player takes, with what is converted in any case.
pub(crate) fn request(
    item: &Item,
    source: &str,
    size: Option<&Size>,
    keep_surround: bool,
    told: Option<(&Plays, Step)>,
) -> Value {
    let bitrate = size.map_or(WHOLE, |size| size.bitrate);
    let profile = match told {
        Some((plays, at_least)) => told_profile(bitrate, plays, at_least),
        None => profile(bitrate, keep_surround),
    };
    let at_least = told.map(|(_, at_least)| at_least).unwrap_or_default();
    let mut body = json!({
        "MediaSourceId": source,
        "MaxStreamingBitrate": bitrate,
        "EnableDirectPlay": false,
        "EnableDirectStream": false,
        "EnableTranscoding": true,
        "AllowVideoStreamCopy": size.is_none() && !at_least.converts_video(),
        "AllowAudioStreamCopy": !at_least.converts_sound(),
        "AutoOpenLiveStream": true,
        "AlwaysBurnInSubtitleWhenTranscoding": true,
        // Subtitles from a file of their own are loaded beside the
        // stream, so the server draws none then.
        "SubtitleStreamIndex": chosen_index(item, StreamKind::Subtitle).unwrap_or(-1),
        "DeviceProfile": profile,
    });
    if let Some(audio) = chosen_index(item, StreamKind::Audio) {
        body["AudioStreamIndex"] = json!(audio);
    }
    body
}

/// How `item` was opened, to tell with every report.
#[derive(Debug, Clone)]
pub(crate) struct Opened {
    pub source: String,
    /// What the server knows a converted stream by.
    pub session: Option<String>,
    /// Whether the server heard that it plays.
    pub started: bool,
}

/// The path and the body of a report that `item` is at `position`
/// milliseconds.
pub(crate) fn report(
    item: &Item,
    position: u64,
    state: PlaybackState,
    opened: Option<&Opened>,
    volume: Option<i32>,
) -> (&'static str, Value) {
    let started = opened.is_some_and(|opened| opened.started);
    let path = match state {
        PlaybackState::Stopped => "/Sessions/Playing/Stopped",
        _ if !started => "/Sessions/Playing",
        _ => "/Sessions/Playing/Progress",
    };
    let source = opened
        .map(|opened| opened.source.clone())
        .or_else(|| item.media.first().map(|media| media.id.to_string()));
    let mut body = json!({
        "ItemId": item.rating_key.as_str(),
        "MediaSourceId": source,
        "PositionTicks": position * TICKS_PER_MS,
        "PlaySessionId": opened.and_then(|opened| opened.session.clone()),
        "PlaylistItemId": item.play_queue_item_id.map(|entry| entry.as_str()),
    });
    if state != PlaybackState::Stopped {
        body["CanSeek"] = json!(true);
        body["IsPaused"] = json!(state == PlaybackState::Paused);
        body["PlayMethod"] = json!(match opened.and_then(|opened| opened.session.as_ref()) {
            Some(_) => "Transcode",
            None => "DirectPlay",
        });
        body["AudioStreamIndex"] = json!(chosen_index(item, StreamKind::Audio));
        body["SubtitleStreamIndex"] = json!(chosen_index(item, StreamKind::Subtitle));
        body["VolumeLevel"] = json!(volume);
    }
    (path, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_size() {
        let size = size(Some("1280x720")).unwrap();
        assert_eq!((size.width, size.height, size.bitrate), (1280, 720, 4_000_000));
        assert!(super::size(Some("")).is_none());
        assert!(super::size(Some("0x0")).is_none());
        assert!(super::size(None).is_none());
    }

    #[test]
    fn a_player_that_tells_what_it_plays_keeps_that_of_the_file() {
        let plays = Plays::told(Some("h264:8:1920x1080,hevc,hdr10"), Some("aac:2,mp3,ac3,eac3"), None);
        let body = request(&Item::default(), "file", None, false, Some((&plays, Step::File)));
        let stream = &body["DeviceProfile"]["TranscodingProfiles"][0];
        assert_eq!(stream["Container"], "mp4");
        assert_eq!(stream["VideoCodec"], "hevc,h264");
        assert_eq!(stream["AudioCodec"], "eac3,ac3,aac");
        assert_eq!(body["AllowVideoStreamCopy"], true);
        // How far it plays them is told as well.
        let limits = body["DeviceProfile"]["CodecProfiles"].as_array().unwrap();
        let told = |codec: &str| {
            let limit = limits.iter().find(|limit| limit["Codec"] == codec).unwrap();
            let conditions = limit["Conditions"].as_array().unwrap().iter();
            conditions.map(|one| format!("{}={}", one["Property"].as_str().unwrap(), one["Value"].as_str().unwrap())).collect::<Vec<_>>()
        };
        assert_eq!(told("h264"), ["VideoBitDepth=8", "Width=1920", "Height=1080"]);
        assert_eq!(told("hevc"), ["VideoRangeType=DOVI"]);
        assert_eq!(told("aac"), ["AudioChannels=2"]);
        // After a failure the sound is made anew, then the video as well.
        let body = request(&Item::default(), "file", None, false, Some((&plays, Step::Sound)));
        assert_eq!((&body["AllowVideoStreamCopy"], &body["AllowAudioStreamCopy"]), (&json!(true), &json!(false)));
        let body = request(&Item::default(), "file", None, false, Some((&plays, Step::All)));
        assert_eq!((&body["AllowVideoStreamCopy"], &body["AllowAudioStreamCopy"]), (&json!(false), &json!(false)));
        assert_eq!(body["DeviceProfile"]["TranscodingProfiles"][0]["VideoCodec"], "h264");
        // One that tells nothing gets what it got: H.264 with stereo sound.
        let body = request(&Item::default(), "file", None, false, None);
        let stream = &body["DeviceProfile"]["TranscodingProfiles"][0];
        assert_eq!((&stream["Container"], &stream["VideoCodec"], &stream["AudioCodec"]), (&json!("ts"), &json!("h264"), &json!("aac")));
        assert!(handed_whole(Some("mov,mp4,m4a")) && handed_whole(None));
        assert!(!handed_whole(Some("mkv")) && !handed_whole(Some("matroska,webm")));
    }

    #[test]
    fn reports_a_start_then_progress_then_the_end() {
        let item = Item {
            rating_key: "abc".into(),
            ..Item::default()
        };
        let mut opened = Opened {
            source: "file".into(),
            session: None,
            started: false,
        };
        let (path, body) = report(&item, 1500, PlaybackState::Playing, Some(&opened), Some(80));
        assert_eq!(path, "/Sessions/Playing");
        assert_eq!(body["PositionTicks"], 15_000_000);
        assert_eq!(body["PlayMethod"], "DirectPlay");
        assert_eq!(body["MediaSourceId"], "file");
        opened.started = true;
        opened.session = Some("s1".into());
        let (path, body) = report(&item, 0, PlaybackState::Paused, Some(&opened), None);
        assert_eq!(path, "/Sessions/Playing/Progress");
        assert_eq!(body["IsPaused"], true);
        assert_eq!(body["PlayMethod"], "Transcode");
        let (path, body) = report(&item, 0, PlaybackState::Stopped, Some(&opened), None);
        assert_eq!(path, "/Sessions/Playing/Stopped");
        assert_eq!(body["PlaySessionId"], "s1");
    }
}
