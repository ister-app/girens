//! The audio and subtitle streams of what is playing: making mpv use the
//! ones chosen on the server, and drawing subtitles that are pictures.

use std::rc::Rc;

use girens_model::model::{Media, Stream, StreamKind};
use girens_model::ItemId;

use super::{EndAction, Event, Inner, SubtitlePictures};
use crate::runtime;
use crate::session::Session;

/// What to call a file an item comes in where one is chosen: its picture,
/// how that is stored, the kind of file and its size, as far as known
/// (`1080p · HEVC · HDR · MKV · 4.2 GB`).
pub fn file_title(media: &Media) -> String {
    let video = media
        .parts
        .iter()
        .flat_map(|part| part.streams.iter())
        .find(|stream| stream.kind() == StreamKind::Video);
    let resolution = media.video_resolution.as_deref().map(|height| {
        if height.chars().all(|letter| letter.is_ascii_digit()) {
            format!("{height}p")
        } else {
            height.to_uppercase()
        }
    });
    let codec = video
        .and_then(|stream| stream.codec.as_deref())
        .map(|codec| match codec.to_lowercase().as_str() {
            "h264" | "avc" => "H.264".to_owned(),
            "hevc" | "h265" => "HEVC".to_owned(),
            "mpeg2video" => "MPEG-2".to_owned(),
            "mpeg4" => "MPEG-4".to_owned(),
            other => other.to_uppercase(),
        });
    // No server tells it apart from the name it gives the picture.
    let range = video
        .and_then(|stream| {
            stream
                .extended_display_title
                .as_deref()
                .or(stream.display_title.as_deref())
        })
        .and_then(|title| {
            let title = title.to_lowercase();
            if title.contains("dolby vision") || title.contains("dovi") {
                Some("Dolby Vision")
            } else if title.contains("hdr") {
                Some("HDR")
            } else {
                None
            }
        })
        .map(str::to_owned);
    let container = media
        .container
        .as_deref()
        .or_else(|| media.parts.first().and_then(|part| part.container.as_deref()))
        // Some servers name every kind the file could be (`mov,mp4,m4a`).
        .and_then(|container| container.split(',').next())
        .filter(|container| !container.is_empty())
        .map(str::to_uppercase);
    let size = media
        .parts
        .iter()
        .filter_map(|part| part.size)
        .reduce(|sum, size| sum + size)
        .filter(|size| *size > 0)
        .map(|size| crate::diagnostics::format_bytes(size as f64));
    let parts: Vec<String> = [resolution, codec, range, container, size]
        .into_iter()
        .flatten()
        .collect();
    if parts.is_empty() {
        media.id.to_string()
    } else {
        parts.join(" · ")
    }
}

/// What to call a stream of sound or subtitles in a menu.
pub fn stream_title(stream: &Stream) -> String {
    stream
        .extended_display_title
        .clone()
        .or_else(|| stream.display_title.clone())
        .or_else(|| stream.title.clone())
        .or_else(|| stream.language.clone())
        .unwrap_or_default()
}

struct MpvTrack {
    kind: String,
    id: i64,
    ff_index: Option<i64>,
    title: Option<String>,
}

impl Inner {
    pub(super) fn on_tracks_available(self: &Rc<Self>) {
        let apply = {
            let mut state = self.state.borrow_mut();
            match state.current.as_mut() {
                // A transcoded stream already contains only what was selected.
                Some(playing)
                    if playing.session.is_none()
                        && !playing.loading.kind.is_audio()
                        && !playing.tracks_applied =>
                {
                    playing.tracks_applied = true;
                    true
                }
                _ => false,
            }
        };
        if apply {
            self.apply_streams();
        }
    }

    /// Makes mpv use the streams that are selected on the server.
    pub(super) fn apply_streams(self: &Rc<Self>) {
        let (Some(server), Some(loading)) = (
            Session::current().server(),
            self.state
                .borrow()
                .current
                .as_ref()
                .map(|playing| playing.loading.clone()),
        ) else {
            return;
        };
        let tracks = self.mpv_tracks();
        let find = |kind: &str, matches: &dyn Fn(&MpvTrack) -> bool| {
            tracks
                .iter()
                .find(|track| track.kind == kind && matches(track))
                .map(|track| track.id)
        };

        if let Some(stream) = loading.selected_stream(StreamKind::Audio) {
            let id = if server.streams_in_order() {
                // The stream offers the audio of the file one by one.
                loading
                    .streams(StreamKind::Audio)
                    .position(|other| other.id == stream.id)
                    .and_then(|position| {
                        tracks
                            .iter()
                            .filter(|track| track.kind == "audio")
                            .nth(position)
                    })
                    .map(|track| track.id)
                    // Not there: the one told before loading is neither.
                    .or_else(|| {
                        self.set_mpv("aid", "auto");
                        None
                    })
            } else {
                let index = stream.index.map(i64::from);
                find("audio", &|track| index.is_some() && track.ff_index == index)
            };
            if let Some(id) = id {
                self.set_mpv("aid", id);
            }
        }

        let subtitle = loading.selected_stream(StreamKind::Subtitle);
        let pictures = subtitle.filter(|stream| stream.pictures);
        self.use_pictures(&server, loading.rating_key, pictures);
        match subtitle {
            None => self.set_mpv("sid", "no"),
            // Drawn by the player itself, over the video.
            Some(stream) if stream.pictures => self.set_mpv("sid", "no"),
            Some(stream) => match stream.key.as_deref() {
                // A sidecar file: mpv loads it from the server, titled with
                // the stream id so that it is recognised next time.
                Some(key) => {
                    let title = stream.id.to_string();
                    match find("sub", &|track| track.title.as_deref() == Some(&title)) {
                        Some(id) => self.set_mpv("sid", id),
                        None => self.command(
                            "sub-add",
                            &[&server.download_url(key), "select", &title],
                        ),
                    }
                }
                None => {
                    let index = stream.index.map(i64::from);
                    if let Some(id) =
                        find("sub", &|track| index.is_some() && track.ff_index == index)
                    {
                        self.set_mpv("sid", id);
                    }
                }
            },
        }
    }

    /// Fetches the pictures of `stream` to draw them while playing, or
    /// stops drawing any when another kind of subtitles was chosen.
    pub(super) fn use_pictures(
        self: &Rc<Self>,
        server: &crate::backend::Server,
        item: ItemId,
        stream: Option<&girens_model::model::Stream>,
    ) {
        let wanted = stream.and_then(|stream| Some((stream.id, stream.key.clone()?)));
        let had_any = {
            let mut state = self.state.borrow_mut();
            let Some(playing) = state.current.as_mut() else {
                return;
            };
            let loaded = playing.pictures.as_ref().map(|(id, _)| *id);
            if loaded.is_some() && loaded == wanted.as_ref().map(|(id, _)| *id) {
                return;
            }
            playing.pictures = None;
            !std::mem::take(&mut playing.shown).is_empty()
        };
        if had_any {
            self.emit(Event::Subtitles(None));
        }
        let Some((id, key)) = wanted else {
            return;
        };
        let (inner, server) = (self.clone(), server.clone());
        crate::task::spawn_local(async move {
            let fetched =
                runtime::run(async move { server.picture_subtitles(&key).await }).await;
            let pictures = match fetched {
                Ok(pictures) => Rc::new(pictures),
                Err(err) => {
                    crate::notify::failure(
                        &crate::i18n::gettext("Could not load the subtitles"),
                        &err,
                    );
                    return;
                }
            };
            let mut state = inner.state.borrow_mut();
            // Unless something else plays by now, or other subtitles were
            // chosen.
            let still_wanted = state.current.as_ref().is_some_and(|playing| {
                playing.loading.rating_key == item
                    && playing
                        .loading
                        .selected_stream(StreamKind::Subtitle)
                        .is_some_and(|stream| stream.id == id)
            });
            if let (true, Some(playing)) = (still_wanted, state.current.as_mut()) {
                playing.pictures = Some((id, pictures));
            }
        });
    }

    /// Tells which subtitle pictures are on screen at `time`, in seconds
    /// into the file, when that changed.
    pub(super) fn show_pictures(&self, time: f64) {
        let changed = {
            let mut state = self.state.borrow_mut();
            let Some(playing) = state.current.as_mut() else {
                return;
            };
            let Some((_, pictures)) = playing.pictures.clone() else {
                return;
            };
            let active = pictures.active_at((time.max(0.0) * 1000.0) as u64);
            if active == playing.shown {
                return;
            }
            playing.shown.clone_from(&active);
            (!active.is_empty()).then(|| {
                let cues = active
                    .into_iter()
                    .filter_map(|cue| Some((pictures.sheets.get(cue.sheet)?.clone(), cue)))
                    .collect();
                (pictures, cues)
            })
        };
        let subtitles = changed.map(|(pictures, cues)| {
            let canvas = (pictures.width, pictures.height);
            let aspect = self
                .mpv
                .get()
                .and_then(|mpv| mpv.get_property::<f64>("video-params/aspect").ok())
                .filter(|aspect| *aspect > 0.0)
                .unwrap_or(f64::from(canvas.0) / f64::from(canvas.1.max(1.0)));
            SubtitlePictures {
                canvas,
                aspect,
                cues,
            }
        });
        self.emit(Event::Subtitles(subtitles));
    }

    fn mpv_tracks(&self) -> Vec<MpvTrack> {
        let Some(mpv) = self.mpv.get() else {
            return Vec::new();
        };
        let count = mpv.get_property::<i64>("track-list/count").unwrap_or(0);
        (0..count)
            .filter_map(|index| {
                let property = |name: &str| format!("track-list/{index}/{name}");
                Some(MpvTrack {
                    kind: mpv.get_property::<String>(&property("type")).ok()?,
                    id: mpv.get_property::<i64>(&property("id")).ok()?,
                    ff_index: mpv.get_property::<i64>(&property("ff-index")).ok(),
                    title: mpv.get_property::<String>(&property("title")).ok(),
                })
            })
            .collect()
    }

    /// Stores the choice on the server and applies it: directly for direct
    /// play, by restarting the stream when transcoding.
    pub(super) fn select_stream(self: Rc<Self>, kind: StreamKind, stream_id: Option<ItemId>) {
        let (Some(server), Some(loading)) = (
            Session::current().server(),
            self.state
                .borrow()
                .current
                .as_ref()
                .map(|playing| playing.loading.clone()),
        ) else {
            return;
        };
        let Some(part) = loading.parts().next().cloned() else {
            return;
        };
        crate::task::spawn_local(async move {
            let key = loading.rating_key;
            let updated = runtime::run(async move {
                match (kind, stream_id) {
                    (StreamKind::Audio, Some(id)) => server.select_audio_stream(&part, id).await?,
                    (StreamKind::Subtitle, id) => server.select_subtitle_stream(&part, id).await?,
                    _ => {}
                }
                server.item(key).await
            })
            .await;
            let updated = match updated {
                Ok(updated) => updated,
                Err(err) => {
                    crate::notify::failure(
                        &crate::i18n::gettext("Could not change the stream"),
                        &err,
                    );
                    return;
                }
            };

            let mut updated = updated;
            self.prefer_version(&mut updated, &self.known_plays());
            let transcoding = {
                let mut state = self.state.borrow_mut();
                match state.current.as_mut() {
                    Some(playing) if playing.loading.rating_key == key => {
                        playing.loading = updated;
                        Some((playing.session.is_some(), playing.position))
                    }
                    _ => None,
                }
            };
            if transcoding.is_some() {
                self.emit(Event::StreamsChanged);
            }
            match transcoding {
                Some((true, position)) => {
                    self.end_with(EndAction::Restart((position * 1000.0) as u64))
                }
                Some((false, _)) => self.apply_streams(),
                None => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use girens_model::model::Part;

    fn video(codec: &str, title: &str) -> Stream {
        Stream {
            stream_type: 1,
            codec: Some(codec.into()),
            display_title: Some(title.into()),
            ..Stream::default()
        }
    }

    #[test]
    fn a_file_is_called_by_what_is_known_of_it() {
        let media = Media {
            id: ItemId::new("7"),
            container: Some("mkv".into()),
            video_resolution: Some("1080".into()),
            parts: vec![Part {
                size: Some(4_200_000_000),
                streams: vec![video("hevc", "1080p HDR10 (HEVC Main 10)")],
                ..Part::default()
            }],
        };
        assert_eq!(file_title(&media), "1080p · HEVC · HDR · MKV · 4.2 GB");
    }

    #[test]
    fn a_file_of_which_nothing_is_known_is_called_by_its_id() {
        let media = Media {
            id: ItemId::new("7"),
            ..Media::default()
        };
        assert_eq!(file_title(&media), "7");
    }

    #[test]
    fn a_resolution_in_letters_and_a_list_of_containers() {
        let media = Media {
            id: ItemId::new("7"),
            container: Some("mov,mp4,m4a".into()),
            video_resolution: Some("4k".into()),
            parts: vec![Part {
                streams: vec![video("h264", "4K (H.264)")],
                ..Part::default()
            }],
        };
        assert_eq!(file_title(&media), "4K · H.264 · MOV");
    }
}
