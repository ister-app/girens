//! Why surround sound is not passed on to the receiver, and what to do
//! about it.
//!
//! mpv only tells that the output refused the sound as it is. The sound
//! server knows why: it is asked over the PulseAudio protocol, which PipeWire
//! answers too and which is the one mpv plays through here. This module holds
//! what is concluded from its answer; [`pulse`] asks and acts, [`prompt`]
//! tells the user.

pub mod prompt;
pub mod pulse;

/// The formats a receiver decodes, as PulseAudio names them, in the order
/// they are offered to it.
const BITSTREAMS: [&str; 5] = [
    "ac3-iec61937",
    "eac3-iec61937",
    "dts-iec61937",
    "dtshd-iec61937",
    "truehd-iec61937",
];

const PCM: &str = "pcm";

/// What the sound server tells about where the sound of Girens goes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    /// The index and the name of the sink.
    pub sink: u32,
    pub sink_name: String,
    /// The formats the sink takes, as PulseAudio names them.
    pub formats: Vec<String>,
    /// Whether the sink is an HDMI or S/PDIF output, where a receiver can be.
    pub digital: bool,
    /// The sound card the sink is of.
    pub card: Option<Card>,
    /// What other programs play on the sink.
    pub others: Vec<Stream>,
    /// The formats the receiver says it decodes, when it tells.
    pub receiver: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub index: u32,
    /// The name of the profile in use.
    pub profile: String,
    /// The names of the profiles that can be chosen now.
    pub profiles: Vec<String>,
}

/// Sound another program plays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stream {
    pub index: u32,
    /// The name of the program.
    pub name: String,
}

/// Why the output refused the sound as it is.
#[derive(Debug, Clone, PartialEq)]
pub enum Cause {
    /// The card is set to encode all sound itself, which leaves no way to
    /// hand it something encoded already. `profile` does without.
    EncoderProfile { card: u32, profile: String },
    /// The output is not told that the receiver decodes this. `formats` is
    /// what to allow, when the receiver tells what it decodes.
    CodecsOff {
        sink: u32,
        formats: Option<Vec<String>>,
    },
    /// The output takes it, but only while nothing else plays on it.
    SinkBusy { streams: Vec<Stream> },
    /// The output takes it and nothing else plays on it. The sound server
    /// does not let go at once of what Girens itself played there just
    /// before, so a little later it may well work.
    JustLeft,
    /// Nothing Girens can do something about: the receiver does not decode
    /// it, or there is no receiver.
    Unknown,
}

/// Why `output` refused the track with `codec`, as mpv names it.
pub fn classify(output: &Output, codec: &str) -> Cause {
    let wanted: &[&str] = match codec {
        "ac3" => &["ac3-iec61937"],
        "eac3" => &["eac3-iec61937"],
        // The core of lossless DTS is tried after the whole of it.
        "dts" => &["dtshd-iec61937", "dts-iec61937"],
        "truehd" => &["truehd-iec61937"],
        _ => return Cause::Unknown,
    };
    let among = |formats: &[String]| formats.iter().any(|format| wanted.contains(&format.as_str()));
    if output.receiver.as_deref().is_some_and(|formats| !among(formats)) {
        return Cause::Unknown;
    }
    if among(&output.formats) {
        return if output.others.is_empty() {
            Cause::JustLeft
        } else {
            Cause::SinkBusy {
                streams: output.others.clone(),
            }
        };
    }
    let only_pcm = output.formats.iter().all(|format| format == PCM);
    if only_pcm {
        let plain = output
            .card
            .as_ref()
            .and_then(|card| Some((card.index, plain_profile(&card.profile, &card.profiles)?)));
        if let Some((card, profile)) = plain {
            return Cause::EncoderProfile { card, profile };
        }
    }
    match &output.receiver {
        Some(receiver) if output.digital => Cause::CodecsOff {
            sink: output.sink,
            formats: Some(
                std::iter::once(PCM)
                    .chain(BITSTREAMS)
                    .filter(|format| *format == PCM || receiver.iter().any(|known| known == format))
                    .map(str::to_owned)
                    .collect(),
            ),
        },
        // Someone who allowed some formats by hand left this one out.
        None if output.digital && only_pcm => Cause::CodecsOff {
            sink: output.sink,
            formats: None,
        },
        _ => Cause::Unknown,
    }
}

/// What marks the output of a profile that encodes the sound itself.
const ENCODERS: [&str; 3] = ["-ac3", "-a52", "-dts"];

/// The profile to use in place of `active`, which encodes all sound to
/// AC-3 or DTS: the one for the same connector and as many speakers that
/// leaves the sound as it is. `None` when `active` does not encode, or when
/// there is no such profile among `profiles`.
///
/// `output:hdmi-ac3-surround-extra1` gives `output:hdmi-surround-extra1`;
/// over S/PDIF, where six channels only fit encoded, it is the stereo one.
pub fn plain_profile(active: &str, profiles: &[String]) -> Option<String> {
    let output = active.split('+').find(|part| part.starts_with("output:"))?;
    let (marker, at) = ENCODERS
        .iter()
        .find_map(|marker| Some((marker, output.find(marker)?)))?;
    let (device, rest) = (&output[..at], &output[at + marker.len()..]);
    let extra = rest.find("-extra").map_or("", |at| &rest[at..]);
    [format!("{device}{rest}"), format!("{device}-stereo{extra}")]
        .into_iter()
        .map(|plain| {
            active
                .split('+')
                .map(|part| if part == output { plain.as_str() } else { part })
                .collect::<Vec<_>>()
                .join("+")
        })
        .find(|profile| profiles.contains(profile))
}

/// What a receiver or screen tells over HDMI about itself: the kernel has
/// it in `/proc/asound/card*/eld#*`.
#[derive(Debug, Clone, PartialEq)]
pub struct Eld {
    pub monitor: String,
    /// The formats it decodes, as PulseAudio names them.
    pub formats: Vec<String>,
}

/// Reads one `eld#` file; `None` when nothing is connected there.
pub fn parse_eld(text: &str) -> Option<Eld> {
    let mut eld = Eld {
        monitor: String::new(),
        formats: Vec::new(),
    };
    let (mut present, mut valid) = (false, false);
    for line in text.lines() {
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim();
        match key {
            "monitor_present" => present = value == "1",
            "eld_valid" => valid = value == "1",
            "monitor_name" => eld.monitor = value.to_owned(),
            // "[0xa] E-AC-3/DD+ (Dolby Digital Plus)"
            _ if key.starts_with("sad") && key.ends_with("_coding_type") => {
                let number = value
                    .strip_prefix("[0x")
                    .and_then(|rest| rest.split_once(']'))
                    .and_then(|(number, _)| u8::from_str_radix(number, 16).ok());
                let format = match number {
                    Some(0x1) => PCM,
                    Some(0x2) => "ac3-iec61937",
                    Some(0x7) => "dts-iec61937",
                    Some(0xa) => "eac3-iec61937",
                    Some(0xb) => "dtshd-iec61937",
                    Some(0xc) => "truehd-iec61937",
                    _ => continue,
                };
                if !eld.formats.iter().any(|known| known == format) {
                    eld.formats.push(format.to_owned());
                }
            }
            _ => {}
        }
    }
    (present && valid).then_some(eld)
}

/// The formats the receiver on the output decodes, from what is connected
/// to its card. `monitor` is the name the output has for what is connected
/// to it. Of several that may be the one, only what all decode counts.
pub fn receiver_formats(elds: &[Eld], monitor: Option<&str>) -> Option<Vec<String>> {
    let named: Vec<&Eld> = elds
        .iter()
        .filter(|eld| monitor.is_some_and(|monitor| eld.monitor == monitor))
        .collect();
    let candidates = if named.is_empty() {
        elds.iter().collect()
    } else {
        named
    };
    let (first, others) = candidates.split_first()?;
    Some(
        first
            .formats
            .iter()
            .filter(|format| others.iter().all(|eld| eld.formats.contains(format)))
            .cloned()
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn hdmi(formats: &[&str]) -> Output {
        Output {
            sink: 7,
            sink_name: "alsa_output.pci-0000_04_00.1.hdmi-stereo".into(),
            formats: names(formats),
            digital: true,
            card: Some(Card {
                index: 3,
                profile: "output:hdmi-stereo".into(),
                profiles: names(&["output:hdmi-stereo", "output:hdmi-surround", "off"]),
            }),
            others: Vec::new(),
            receiver: None,
        }
    }

    fn browser() -> Stream {
        Stream {
            index: 12,
            name: "Firefox".into(),
        }
    }

    #[test]
    fn a_profile_that_encodes_gives_way_to_the_plain_one() {
        let all = names(&[
            "off",
            "output:hdmi-stereo",
            "output:hdmi-surround",
            "output:hdmi-surround71",
            "output:hdmi-ac3-surround",
            "output:hdmi-surround-extra1",
            "output:hdmi-ac3-surround-extra1",
            "output:hdmi-surround+input:analog-stereo",
            "output:iec958-stereo",
            "output:iec958-ac3-surround-51",
            "output:iec958-stereo-extra2",
        ]);
        let plain = |active: &str| plain_profile(active, &all);
        assert_eq!(plain("output:hdmi-ac3-surround").as_deref(), Some("output:hdmi-surround"));
        assert_eq!(
            plain("output:hdmi-ac3-surround-extra1").as_deref(),
            Some("output:hdmi-surround-extra1")
        );
        assert_eq!(
            plain("output:hdmi-ac3-surround+input:analog-stereo").as_deref(),
            Some("output:hdmi-surround+input:analog-stereo")
        );
        // Six channels do not fit an S/PDIF cable undecoded.
        assert_eq!(
            plain("output:iec958-ac3-surround-51").as_deref(),
            Some("output:iec958-stereo")
        );
        assert_eq!(
            plain("output:iec958-dts-surround-51-extra2").as_deref(),
            Some("output:iec958-stereo-extra2")
        );
        // Nothing encodes, or there is nothing plain to go to.
        assert_eq!(plain("output:hdmi-surround"), None);
        assert_eq!(plain("off"), None);
        assert_eq!(plain("output:hdmi-ac3-surround-extra5"), None);
        assert_eq!(plain_profile("output:hdmi-ac3-surround", &[]), None);
    }

    #[test]
    fn the_card_of_a_steam_deck_encodes() {
        let mut output = hdmi(&["pcm"]);
        output.card = Some(Card {
            index: 3,
            profile: "output:hdmi-ac3-surround".into(),
            profiles: names(&["output:hdmi-stereo", "output:hdmi-surround", "output:hdmi-ac3-surround"]),
        });
        output.receiver = Some(names(&["pcm", "ac3-iec61937", "eac3-iec61937"]));
        // Other sound does not matter before the profile is another one.
        output.others = vec![browser()];
        assert_eq!(
            classify(&output, "eac3"),
            Cause::EncoderProfile {
                card: 3,
                profile: "output:hdmi-surround".into()
            }
        );
        // What the receiver does not decode is not helped by another profile.
        assert_eq!(classify(&output, "truehd"), Cause::Unknown);
    }

    #[test]
    fn formats_that_are_off_can_be_allowed() {
        let mut output = hdmi(&["pcm"]);
        assert_eq!(
            classify(&output, "ac3"),
            Cause::CodecsOff {
                sink: 7,
                formats: None
            }
        );
        output.receiver = Some(names(&["pcm", "dts-iec61937", "ac3-iec61937", "dtshd-iec61937"]));
        let allowed = Cause::CodecsOff {
            sink: 7,
            formats: Some(names(&["pcm", "ac3-iec61937", "dts-iec61937", "dtshd-iec61937"])),
        };
        assert_eq!(classify(&output, "ac3"), allowed);
        assert_eq!(classify(&output, "dts"), allowed);
        // Some are on, this one is not though the receiver decodes it.
        output.formats = names(&["pcm", "dts-iec61937"]);
        assert_eq!(classify(&output, "ac3"), allowed);
    }

    #[test]
    fn nothing_is_asked_where_it_would_not_help() {
        // A screen that only takes PCM.
        let mut output = hdmi(&["pcm"]);
        output.receiver = Some(names(&["pcm"]));
        assert_eq!(classify(&output, "ac3"), Cause::Unknown);
        // Speakers or headphones: nothing decodes there.
        let mut output = hdmi(&["pcm"]);
        output.digital = false;
        output.card = None;
        assert_eq!(classify(&output, "ac3"), Cause::Unknown);
        // Formats chosen by hand, with a receiver that tells nothing.
        let output = hdmi(&["pcm", "ac3-iec61937"]);
        assert_eq!(classify(&output, "truehd"), Cause::Unknown);
        // The output takes it and nothing else plays: worth another try.
        assert_eq!(classify(&output, "ac3"), Cause::JustLeft);
        // Not something that is passed on at all.
        let mut output = hdmi(&["pcm", "ac3-iec61937"]);
        output.others = vec![browser()];
        assert_eq!(classify(&output, "aac"), Cause::Unknown);
    }

    #[test]
    fn other_sound_keeps_the_output_busy() {
        let mut output = hdmi(&["pcm", "ac3-iec61937", "dts-iec61937"]);
        output.others = vec![browser()];
        let busy = Cause::SinkBusy {
            streams: vec![browser()],
        };
        assert_eq!(classify(&output, "ac3"), busy);
        // Lossless DTS goes as its core where only that is taken.
        assert_eq!(classify(&output, "dts"), busy);
        assert_eq!(classify(&output, "eac3"), Cause::Unknown);
    }

    const DENON: &str = "monitor_present\t\t1\neld_valid\t\t1\nmonitor_name\t\tDENON-AVR\n\
        connection_type\t\tHDMI\nsad_count\t\t5\n\
        sad0_coding_type\t[0x1] LPCM\nsad0_channels\t\t8\n\
        sad1_coding_type\t[0x2] AC-3\nsad2_coding_type\t[0x7] DTS\n\
        sad3_coding_type\t[0xa] E-AC-3/DD+ (Dolby Digital Plus)\n\
        sad4_coding_type\t[0xc] MLP (Dolby TrueHD)\nsad5_coding_type\t[0xb] DTS-HD\n\
        sad6_coding_type\t[0x1] LPCM\n";

    #[test]
    fn the_receiver_tells_what_it_decodes() {
        let denon = parse_eld(DENON).unwrap();
        assert_eq!(denon.monitor, "DENON-AVR");
        assert_eq!(
            denon.formats,
            names(&[
                "pcm",
                "ac3-iec61937",
                "dts-iec61937",
                "eac3-iec61937",
                "truehd-iec61937",
                "dtshd-iec61937"
            ])
        );
        assert_eq!(parse_eld("monitor_present\t\t0\neld_valid\t\t0\n"), None);

        let screen = parse_eld(
            "monitor_present\t\t1\neld_valid\t\t1\nmonitor_name\t\tDELL U2515H\n\
             sad0_coding_type\t[0x1] LPCM\n",
        )
        .unwrap();
        let both = [screen.clone(), denon.clone()];
        assert_eq!(receiver_formats(&both, Some("DENON-AVR")), Some(denon.formats.clone()));
        assert_eq!(receiver_formats(&both, Some("DELL U2515H")), Some(names(&["pcm"])));
        // Which of the two it is, is not known: what both take.
        assert_eq!(receiver_formats(&both, None), Some(names(&["pcm"])));
        assert_eq!(receiver_formats(&both, Some("Other")), Some(names(&["pcm"])));
        assert_eq!(receiver_formats(std::slice::from_ref(&denon), None), Some(denon.formats.clone()));
        assert_eq!(receiver_formats(&[], Some("DENON-AVR")), None);
    }
}
