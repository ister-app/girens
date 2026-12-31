//! What a player plays of a file as it is, and what is left to convert.

use std::fmt;

use crate::model::{Part, Stream, StreamKind};

/// How a file reaches the player: the lightest first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// The file as it is.
    #[default]
    File,
    /// Its video and sound as they are, held another way.
    Repack,
    /// The video as it is, the sound converted.
    Sound,
    /// The sound as it is, the video converted.
    Video,
    /// Both converted.
    All,
}

impl Step {
    /// What to try when a player could not start what it was given this way.
    /// A failure does not tell whether it was the video or the sound, so
    /// converted video goes with converted sound.
    pub fn heavier(self) -> Option<Step> {
        match self {
            Step::File => Some(Step::Repack),
            Step::Repack => Some(Step::Sound),
            Step::Sound | Step::Video => Some(Step::All),
            Step::All => None,
        }
    }

    pub fn converts_video(self) -> bool {
        matches!(self, Step::Video | Step::All)
    }

    pub fn converts_sound(self) -> bool {
        matches!(self, Step::Sound | Step::All)
    }

    /// Both what this converts and what `other` does.
    pub fn and(self, other: Step) -> Step {
        match (
            self.converts_video() || other.converts_video(),
            self.converts_sound() || other.converts_sound(),
        ) {
            (true, true) => Step::All,
            (true, false) => Step::Video,
            (false, true) => Step::Sound,
            (false, false) => self.max(other),
        }
    }
}

/// A format of video a player plays, and how far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFormat {
    pub codec: String,
    /// The most bits a colour; none when the player does not say.
    pub depth: Option<u32>,
    /// The largest picture, width by height.
    pub size: Option<(u32, u32)>,
}

/// A format of sound a player plays, and with how many channels at most.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundFormat {
    pub codec: String,
    pub channels: Option<u32>,
}

/// What a player says it plays. What it says nothing about, it is given to
/// try, and so is a file of which too little is known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plays {
    video: Option<Vec<VideoFormat>>,
    sound: Option<Vec<SoundFormat>>,
    holders: Option<Vec<String>>,
    dolby_vision: bool,
    /// Whether it is fed a stream piece by piece by a library, as a page
    /// is, or reads it by itself. The first reads less out of a stream.
    pub fed: bool,
}

/// A format by the one name players tell it by: servers name some two ways.
pub fn format_name(codec: &str) -> String {
    match codec.to_ascii_lowercase().as_str() {
        "dca" => "dts".to_owned(),
        "h265" => "hevc".to_owned(),
        other => other.to_owned(),
    }
}

/// The names servers give what holds a file, as the one a player tells.
fn holder_name(holder: &str) -> &str {
    match holder {
        "mov" | "m4v" | "m4a" => "mp4",
        "matroska" => "mkv",
        "mpegts" | "m2ts" => "ts",
        other => other,
    }
}

fn split(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|one| !one.is_empty())
}

fn size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

impl Plays {
    /// Reads what a player tells, each a list with commas:
    ///
    /// * `video`: `h264:8:4096x2304,hevc:10:3840x2160,dovi`, where the bits
    ///   and the size may be left out, and `dovi` is Dolby Vision;
    /// * `sound`: `aac:2,ac3`, where the channels may be left out;
    /// * `holders`: `mp4,ts`.
    pub fn told(video: Option<&str>, sound: Option<&str>, holders: Option<&str>) -> Plays {
        let formats: Option<Vec<VideoFormat>> = video.map(|video| {
            split(video)
                .map(|one| {
                    let mut told = one.split(':');
                    VideoFormat {
                        codec: format_name(told.next().unwrap_or_default()),
                        depth: told.next().and_then(|depth| depth.parse().ok()),
                        size: told.next().and_then(size),
                    }
                })
                .collect()
        });
        Plays {
            dolby_vision: formats.iter().flatten().any(|format| format.codec == "dovi"),
            video: formats,
            sound: sound.map(|sound| {
                split(sound)
                    .map(|one| {
                        let (codec, channels) = one.split_once(':').unwrap_or((one, ""));
                        SoundFormat { codec: format_name(codec), channels: channels.parse().ok() }
                    })
                    .collect()
            }),
            holders: holders.map(|holders| split(holders).map(|one| holder_name(one).to_owned()).collect()),
            fed: false,
        }
    }

    /// Whether the player tells which video it plays. One that does not is
    /// given a file as it is, to play or to fail at.
    pub fn tells_video(&self) -> bool {
        self.video.is_some()
    }

    pub fn tells_sound(&self) -> bool {
        self.sound.is_some()
    }

    /// The format of video `codec`, when the player says it plays that.
    pub fn video(&self, codec: &str) -> Option<&VideoFormat> {
        self.video.iter().flatten().find(|format| format.codec == codec)
    }

    /// Whether the player says it plays the sound `codec`.
    pub fn hears(&self, codec: &str) -> bool {
        self.sound(codec).is_some()
    }

    /// The format of sound `codec`, when the player says it plays that.
    pub fn sound(&self, codec: &str) -> Option<&SoundFormat> {
        self.sound.iter().flatten().find(|format| format.codec == codec)
    }

    pub fn shows_dolby_vision(&self) -> bool {
        self.dolby_vision
    }

    /// Leaves only the sound for which `keep` says so.
    pub fn retain_sound(&mut self, keep: impl Fn(&str) -> bool) {
        if let Some(sound) = &mut self.sound {
            sound.retain(|format| keep(&format.codec));
        }
    }

    /// Leaves only the video for which `keep` says so.
    pub fn retain_video(&mut self, keep: impl Fn(&str) -> bool) {
        if let Some(video) = &mut self.video {
            video.retain(|format| keep(&format.codec));
        }
    }

    /// What keeps the player from playing the video of `part` as it is.
    pub fn video_misses(&self, part: &Part) -> Option<Miss> {
        self.video.as_ref()?;
        let stream = part.video()?;
        if part.dolby_only() && !self.dolby_vision {
            return Some(Miss::DolbyVision);
        }
        let codec = format_name(stream.codec.as_deref().unwrap_or_default());
        let Some(format) = self.video(&codec) else {
            return Some(Miss::Video(codec));
        };
        if let (Some(most), Some(depth)) = (format.depth, stream.bit_depth) {
            if depth > most {
                return Some(Miss::Depth(depth));
            }
        }
        // No player that has to tell what it plays decodes more colour than
        // this: 4:2:2 and 4:4:4 are for making films, not for watching them.
        if stream.chroma_subsampling.as_deref().is_some_and(|chroma| chroma != "4:2:0") {
            return Some(Miss::Colour);
        }
        if let (Some(most), Some(width), Some(height)) = (format.size, stream.width, stream.height) {
            // A film on its side is as large as one that lies.
            let fits = |width, height| width <= most.0 && height <= most.1;
            if !fits(width, height) && !fits(height, width) {
                return Some(Miss::Size(width, height));
            }
        }
        None
    }

    /// What keeps the player from playing this sound as it is.
    pub fn sound_misses(&self, stream: &Stream) -> Option<Miss> {
        self.sound.as_ref()?;
        let codec = format_name(stream.codec.as_deref().unwrap_or_default());
        let Some(format) = self.sound(&codec) else {
            return Some(Miss::Sound(codec));
        };
        match (format.channels, stream.channels) {
            (Some(most), Some(channels)) if channels > most => Some(Miss::Channels(channels)),
            _ => None,
        }
    }

    /// What keeps the player from reading the file itself.
    pub fn holder_misses(&self, holder: Option<&str>) -> Option<Miss> {
        let (holders, holder) = (self.holders.as_ref()?, holder?.to_ascii_lowercase());
        let fits = split(&holder).any(|one| holders.iter().any(|told| told == holder_name(one)));
        (!fits).then_some(Miss::Holder(holder))
    }

    /// What has to be done to `part` for this player: its video, the track
    /// of its sound that is chosen, and what holds them. Music is judged by
    /// its sound alone: what holds that hardly ever keeps it from playing.
    pub fn verdict(&self, part: &Part) -> Verdict {
        Verdict {
            holder: part.video().and_then(|_| self.holder_misses(part.container.as_deref())),
            video: self.video_misses(part),
            sound: part.chosen_sound().and_then(|stream| self.sound_misses(stream)),
        }
    }
}

/// Why something does not play as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    Holder(String),
    Video(String),
    Depth(u32),
    Colour,
    Size(u32, u32),
    DolbyVision,
    Sound(String),
    Channels(u32),
}

impl fmt::Display for Miss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Miss::Holder(holder) => write!(f, "the file is {holder}"),
            Miss::Video(codec) => write!(f, "the video is {codec}"),
            Miss::Depth(depth) => write!(f, "the video has {depth} bits a colour"),
            Miss::Colour => f.write_str("the video has more colour than 4:2:0"),
            Miss::Size(width, height) => write!(f, "the video is {width}x{height}"),
            Miss::DolbyVision => f.write_str("the video is only Dolby Vision"),
            Miss::Sound(codec) => write!(f, "the sound is {codec}"),
            Miss::Channels(channels) => write!(f, "the sound has {channels} channels"),
        }
    }
}

/// What a player lacks for a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub holder: Option<Miss>,
    pub video: Option<Miss>,
    pub sound: Option<Miss>,
}

impl Verdict {
    /// The least that has to be done for it.
    pub fn step(&self) -> Step {
        match (&self.holder, &self.video, &self.sound) {
            (_, Some(_), Some(_)) => Step::All,
            (_, Some(_), None) => Step::Video,
            (_, None, Some(_)) => Step::Sound,
            (Some(_), None, None) => Step::Repack,
            (None, None, None) => Step::File,
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let misses: Vec<String> =
            [&self.holder, &self.video, &self.sound].into_iter().flatten().map(Miss::to_string).collect();
        if misses.is_empty() {
            f.write_str("all of it plays")
        } else {
            f.write_str(&misses.join(", "))
        }
    }
}

impl Part {
    /// The video of this file. A cover kept in the file counts as a video
    /// there, but is not what plays.
    pub fn video(&self) -> Option<&Stream> {
        self.streams.iter().find(|stream| {
            stream.kind() == StreamKind::Video && {
                let codec = stream.codec.as_deref().unwrap_or_default().to_ascii_lowercase();
                !crate::model::COVER_CODECS.contains(&codec.as_str())
            }
        })
    }

    /// The sound of this file that is to play: the track that is chosen,
    /// else the first.
    pub fn chosen_sound(&self) -> Option<&Stream> {
        let mut tracks =
            self.streams.iter().filter(|stream| stream.kind() == StreamKind::Audio && !stream.is_external());
        tracks.clone().find(|stream| stream.selected).or_else(|| tracks.next())
    }

    /// Whether the video is Dolby Vision that only a player with Dolby
    /// Vision shows as it is meant.
    pub fn dolby_only(&self) -> bool {
        self.video().is_some_and(|stream| stream.dolby_only || stream.dovi_profile == Some(5))
    }

    /// Chooses, where the player does not play the sound that is chosen, a
    /// track in the same language that it does play: the Dolby Digital that
    /// a disc carries beside its TrueHD, which sounds from every speaker
    /// where converting leaves two. Tells whether it chose another.
    pub fn prefer_heard(&mut self, plays: &Plays) -> bool {
        let Some(chosen) = self.chosen_sound() else {
            return false;
        };
        if plays.sound_misses(chosen).is_none() {
            return false;
        }
        fn language(stream: &Stream) -> Option<&str> {
            stream.language_code.as_deref().or(stream.language.as_deref())
        }
        let better = self.streams.iter().position(|stream| {
            stream.kind() == StreamKind::Audio
                && !stream.is_external()
                && plays.sound_misses(stream).is_none()
                && language(stream) == language(chosen)
        });
        let Some(better) = better else {
            return false;
        };
        for (place, stream) in self.streams.iter_mut().enumerate() {
            if stream.kind() == StreamKind::Audio {
                stream.selected = place == better;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(holder: &str, streams: &[(u32, &str, bool)]) -> Part {
        Part {
            container: Some(holder.to_owned()),
            streams: streams
                .iter()
                .map(|(stream_type, codec, selected)| Stream {
                    stream_type: *stream_type,
                    codec: Some((*codec).to_owned()),
                    selected: *selected,
                    ..Stream::default()
                })
                .collect(),
            ..Part::default()
        }
    }

    /// A film in `video` of so many bits and so large, with this sound.
    fn film(holder: &str, video: &str, depth: u32, size: (u32, u32), sound: &str, channels: u32) -> Part {
        let mut part = part(holder, &[(1, video, false), (2, sound, true)]);
        part.streams[0].bit_depth = Some(depth);
        (part.streams[0].width, part.streams[0].height) = (Some(size.0), Some(size.1));
        part.streams[0].chroma_subsampling = Some("4:2:0".into());
        part.streams[1].channels = Some(channels);
        part
    }

    #[test]
    fn every_player_gets_of_every_file_what_it_plays() {
        const HD: (u32, u32) = (1920, 1080);
        const UHD: (u32, u32) = (3840, 2160);
        let browser = Plays::told(Some("h264:8,av1"), Some("aac,mp3,opus"), Some("mp4,webm"));
        let television =
            Plays::told(Some("h264:8,hevc:10:3840x2160,dovi"), Some("aac,ac3,eac3"), Some("mp4,mkv,ts"));
        let receiver = Plays::told(Some("h264:8:1920x1080"), Some("aac:2"), Some("mp4"));
        let mpv = Plays::default();
        let files = [
            // The file, then the step for the browser, the television, the receiver and mpv.
            (film("mov,mp4,m4a", "h264", 8, HD, "aac", 2), [Step::File, Step::File, Step::File]),
            (film("mkv", "h264", 8, HD, "aac", 2), [Step::Repack, Step::File, Step::Repack]),
            (film("mp4", "h264", 8, HD, "aac", 6), [Step::File, Step::File, Step::Sound]),
            (film("mkv", "h264", 8, HD, "dca", 6), [Step::Sound, Step::Sound, Step::Sound]),
            (film("mkv", "h264", 10, HD, "aac", 2), [Step::Video, Step::Video, Step::Video]),
            (film("mkv", "h264", 8, UHD, "aac", 2), [Step::Repack, Step::File, Step::Video]),
            (film("mkv", "hevc", 10, UHD, "truehd", 8), [Step::All, Step::Sound, Step::All]),
            (film("mp4", "h265", 10, UHD, "eac3", 6), [Step::All, Step::File, Step::All]),
            (film("mkv", "hevc", 12, UHD, "eac3", 6), [Step::All, Step::Video, Step::All]),
        ];
        for (file, steps) in files {
            let made: Vec<Step> =
                [&browser, &television, &receiver].map(|plays| plays.verdict(&file).step()).to_vec();
            assert_eq!(made, steps, "{:?}", file.streams.iter().map(|one| &one.codec).collect::<Vec<_>>());
            assert_eq!(mpv.verdict(&file).step(), Step::File);
        }
        assert_eq!(
            browser.verdict(&film("mkv", "hevc", 10, UHD, "truehd", 8)).to_string(),
            "the file is mkv, the video is hevc, the sound is truehd"
        );
    }

    #[test]
    fn what_is_not_known_of_a_file_does_not_keep_it_from_playing() {
        let plays = Plays::told(Some("h264:8:1920x1080"), Some("aac:2"), Some("mp4"));
        let mut file = part("mp4", &[(1, "h264", false), (2, "aac", true)]);
        assert_eq!(plays.verdict(&file).step(), Step::File);
        file.container = None;
        assert_eq!(plays.verdict(&file).step(), Step::File);
        // A film on its side is as large as one that lies; 4:4:4 is for nobody.
        (file.streams[0].width, file.streams[0].height) = (Some(1080), Some(1920));
        assert_eq!(plays.verdict(&file).step(), Step::File);
        file.streams[0].chroma_subsampling = Some("4:4:4".into());
        assert_eq!(plays.verdict(&file).step(), Step::Video);
        // Music plays by its sound, whatever holds it.
        let plays_flac = Plays::told(Some("h264"), Some("flac"), Some("mp4"));
        assert_eq!(plays_flac.verdict(&part("flac", &[(1, "mjpeg", false), (2, "flac", false)])).step(), Step::File);
        assert_eq!(plays_flac.verdict(&part("asf", &[(2, "wmav2", false)])).step(), Step::Sound);
        // Dolby Vision with no picture under it goes only to who shows it.
        let mut dolby = part("mp4", &[(1, "hevc", false)]);
        dolby.streams[0].dovi_profile = Some(5);
        assert_eq!(Plays::told(Some("hevc"), None, None).verdict(&dolby).step(), Step::Video);
        assert_eq!(Plays::told(Some("hevc,dovi"), None, None).verdict(&dolby).step(), Step::File);
    }

    #[test]
    fn a_failure_is_followed_by_the_next_step() {
        assert_eq!(Step::File.heavier(), Some(Step::Repack));
        assert_eq!(Step::Repack.heavier(), Some(Step::Sound));
        assert_eq!(Step::Sound.heavier(), Some(Step::All));
        assert_eq!(Step::Video.heavier(), Some(Step::All));
        assert_eq!(Step::All.heavier(), None);
        assert_eq!(Step::Video.and(Step::Sound), Step::All);
        assert_eq!(Step::Video.and(Step::Repack), Step::Video);
        assert_eq!(Step::File.and(Step::Repack), Step::Repack);
    }

    #[test]
    fn a_track_that_is_heard_is_chosen_over_one_that_is_not() {
        let plays = Plays::told(Some("h264,hevc"), Some("aac,eac3,dts"), None);
        // The cover in the file does not count, nor the sound that is not chosen.
        let film = part("mkv", &[(1, "mjpeg", false), (1, "HEVC", false), (2, "truehd", false), (2, "eac3", true)]);
        assert_eq!(plays.verdict(&film).step(), Step::File);
        // Without a choice it is the first that sounds.
        let first = part("mkv", &[(1, "hevc", false), (2, "truehd", false), (2, "eac3", false)]);
        assert_eq!(plays.verdict(&first).step(), Step::Sound);
        let lang = |part: &mut Part, languages: &[&str]| {
            for (stream, language) in part.streams.iter_mut().filter(|stream| stream.stream_type == 2).zip(languages) {
                stream.language_code = Some((*language).to_owned());
            }
        };
        let mut disc = part("mkv", &[(1, "hevc", false), (2, "truehd", true), (2, "ac3", false), (2, "eac3", false)]);
        lang(&mut disc, &["eng", "fre", "eng"]);
        assert!(disc.prefer_heard(&plays));
        assert_eq!(disc.streams.iter().map(|stream| stream.selected).collect::<Vec<_>>(), [false, false, false, true]);
        assert!(!disc.prefer_heard(&plays));
        // None in another language.
        let mut other = part("mkv", &[(1, "hevc", false), (2, "truehd", true), (2, "eac3", false)]);
        lang(&mut other, &["eng", "fre"]);
        assert!(!other.prefer_heard(&plays));
        assert!(other.streams[1].selected);
    }
}
