//! Playback: what plays, the queue behind it, and what the buttons of a
//! player do.
//!
//! The core plays with mpv. Sound needs nothing else; for the picture the
//! interface draws with mpv's render API, on the handle that
//! [`PlayerEvent::MpvCreated`] brings.

use girens_core::runtime::MaybeSend;
use girens_core::player::{self, Player, StartMode};
use girens_model::model::{self, SegmentKind, StreamKind};
use girens_model::ItemId;

use crate::types::{items, ArtistList, Item, Kind};
use crate::{Bridge, BridgeError, Event, Listener, STATE};

/// Where to start an item.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Start {
    /// Ask the user when the item was partly watched: the player answers
    /// with [`PlayerEvent::AskResume`].
    Ask,
    /// Where the user left off; the beginning for something new.
    Resume,
    Beginning,
    At { position_ms: u64 },
}

impl From<Start> for StartMode {
    fn from(start: Start) -> Self {
        match start {
            Start::Ask => StartMode::Ask,
            Start::Resume => StartMode::Resume,
            Start::Beginning => StartMode::Beginning,
            Start::At { position_ms } => StartMode::At(position_ms),
        }
    }
}

/// A part of an item one may want to skip.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Skippable {
    Intro,
    Credits,
}

/// A subtitle that is a picture, as it is on screen now.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SubtitlePicture {
    /// Where to get the sheet the picture is cut out of.
    pub sheet_url: String,
    /// Where the picture is on its sheet; it is as large as on screen.
    pub sheet_x: f32,
    pub sheet_y: f32,
    /// Where it goes on the canvas, and how large.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The subtitles to draw over the video.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SubtitlePictures {
    /// The size of the frame the pictures are placed on.
    pub canvas_width: f32,
    pub canvas_height: f32,
    /// Width over height of the video as it is shown, which need not be
    /// that of the canvas.
    pub aspect: f64,
    pub pictures: Vec<SubtitlePicture>,
}

/// What the player reports.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Enum)]
pub enum PlayerEvent {
    /// mpv was made, which happens before the first item plays. `handle`
    /// is its `mpv_handle *`, to make a render context on; it stays good
    /// for as long as the process lives.
    MpvCreated { handle: u64 },
    /// Something was asked for that takes the server a moment: `true` from
    /// the click until there is something else to show for it.
    Busy { busy: bool },
    /// This item is being opened; `Started` follows once it plays,
    /// `Stopped` when it does not come to that.
    Loading { item: Item },
    /// The item was partly watched; answer with `Bridge::start_current`.
    AskResume { item: Item },
    /// Playback of an item began. `video` tells whether there is a picture.
    Started { item: Item, video: bool },
    Paused { paused: bool },
    Position { position_ms: u64 },
    /// The play queue or the position in it changed.
    QueueChanged,
    /// Playback entered the intro or the credits, or left them.
    Skippable { part: Option<Skippable> },
    /// Another audio or subtitle stream of the loaded item was chosen.
    StreamsChanged,
    /// The subtitles to draw over the video changed.
    Subtitles { pictures: Option<SubtitlePictures> },
    /// Whether the item that is playing starts over when it ends.
    RepeatChanged { repeat: bool },
    /// The playback speed, 1.0 being the normal one.
    SpeedChanged { speed: f64 },
    /// Whether this player plays along with another one, which then
    /// decides what plays and where it is.
    Following { following: bool },
    /// Whether the sound goes to the receiver as it is in the file; the
    /// volume here changes nothing then.
    PassedThrough { passed_through: bool },
    /// A receiver was chosen to play on, or let go of.
    ReceiverChanged,
    /// Nothing is playing any more.
    Stopped,
}

impl From<&player::Event> for PlayerEvent {
    fn from(event: &player::Event) -> Self {
        match event {
            player::Event::ReceiverChanged => Self::ReceiverChanged,
            player::Event::Busy(busy) => Self::Busy { busy: *busy },
            player::Event::Loading(item) => Self::Loading {
                item: Item::from(&**item),
            },
            player::Event::AskResume(item) => Self::AskResume {
                item: Item::from(&**item),
            },
            player::Event::Started { item, video } => Self::Started {
                item: Item::from(&**item),
                video: *video,
            },
            player::Event::Paused(paused) => Self::Paused { paused: *paused },
            player::Event::Position(position) => Self::Position {
                position_ms: *position,
            },
            player::Event::QueueChanged => Self::QueueChanged,
            player::Event::Segment(segment) => Self::Skippable {
                part: segment.map(|segment| match segment {
                    SegmentKind::Intro => Skippable::Intro,
                    SegmentKind::Outro => Skippable::Credits,
                }),
            },
            player::Event::StreamsChanged => Self::StreamsChanged,
            player::Event::Subtitles(pictures) => Self::Subtitles {
                pictures: pictures.as_ref().map(|pictures| SubtitlePictures {
                    canvas_width: pictures.canvas.0,
                    canvas_height: pictures.canvas.1,
                    aspect: pictures.aspect,
                    pictures: pictures
                        .cues
                        .iter()
                        .map(|(sheet, cue)| SubtitlePicture {
                            // With what the server asks to hand it over.
                            sheet_url: match crate::server() {
                                Ok(server) => server.download_url(sheet),
                                Err(_) => sheet.clone(),
                            },
                            sheet_x: cue.sheet_x,
                            sheet_y: cue.sheet_y,
                            x: cue.x,
                            y: cue.y,
                            width: cue.width,
                            height: cue.height,
                        })
                        .collect(),
                }),
            },
            player::Event::RepeatChanged(repeat) => Self::RepeatChanged { repeat: *repeat },
            player::Event::SpeedChanged(speed) => Self::SpeedChanged { speed: *speed },
            player::Event::Following(following) => Self::Following {
                following: *following,
            },
            player::Event::PassedThrough(passed_through) => Self::PassedThrough {
                passed_through: *passed_through,
            },
            player::Event::Stopped => Self::Stopped,
        }
    }
}

/// An audio or subtitle stream of the item that is loaded.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Stream {
    pub id: String,
    /// What to call it in a menu.
    pub title: String,
    /// Three letters, when the file tells.
    pub language_code: Option<String>,
    pub selected: bool,
}

/// The streams of the version of `item` that plays, which is its first.
fn streams(item: &model::Item, kind: StreamKind) -> Vec<Stream> {
    item.media
        .first()
        .map(|media| streams_of(media, kind))
        .unwrap_or_default()
}

/// The streams of one of the files of an item.
fn streams_of(media: &model::Media, kind: StreamKind) -> Vec<Stream> {
    media
        .parts
        .iter()
        .flat_map(|part| part.streams.iter())
        .filter(|stream| stream.kind() == kind)
        .map(|stream| Stream {
            id: stream.id.to_string(),
            title: player::stream_title(stream),
            language_code: stream.language_code.clone(),
            selected: stream.selected,
        })
        .collect()
}

/// One of the files an item comes in, with what there is to choose in it
/// before it plays.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PlayChoice {
    pub id: String,
    /// What to call it in a menu (`1080p · HEVC · MKV · 4.2 GB`).
    pub title: String,
    /// Whether this is the file that plays when the item is started.
    pub selected: bool,
    pub audio_streams: Vec<Stream>,
    /// None of them selected: no subtitles.
    pub subtitle_streams: Vec<Stream>,
}

/// One of the files an item comes in.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Version {
    pub id: String,
    /// The height of the picture, as the server names it (`1080`, `4k`).
    pub resolution: Option<String>,
    pub container: Option<String>,
    /// What to call it in a menu (`1080p · HEVC · MKV · 4.2 GB`).
    pub title: String,
}

/// A chapter of the item that is loaded.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Chapter {
    pub title: Option<String>,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// The player as it is now.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PlayerState {
    /// The entry of the queue that plays or is about to.
    pub current: Option<Item>,
    pub playing: bool,
    pub paused: bool,
    pub position_ms: u64,
    pub queue: Vec<Item>,
    pub queue_index: u32,
    /// Whether what is in the queue can be moved and taken out.
    pub queue_editable: bool,
    pub shuffled: bool,
    pub has_next: bool,
    pub has_previous: bool,
    pub speed: f64,
    pub muted: bool,
    /// 0–100.
    pub volume: i32,
    pub passed_through: bool,
    /// Whether this player plays along with another one.
    pub following: bool,
    pub audio_streams: Vec<Stream>,
    pub subtitle_streams: Vec<Stream>,
    /// The files the item comes in: the one that plays is the first.
    pub versions: Vec<Version>,
    pub chapters: Vec<Chapter>,
}

/// Makes the player, on the thread of the core, and has `listener` hear
/// what it reports.
pub(crate) fn start(listener: std::sync::Arc<dyn Listener>) {
    let player = Player::new();
    let hears = listener.clone();
    // In a browser the page plays, and on iOS the interface; there is no
    // mpv to hand over.
    #[cfg(page_player)]
    let _ = &hears;
    #[cfg(not(page_player))]
    player.connect_mpv_created(move |mpv| {
        #[cfg(target_os = "android")]
        crate::android::mpv_created(mpv.clone());
        hears.event(Event::Player {
            event: PlayerEvent::MpvCreated {
                handle: mpv.ctx.as_ptr() as usize as u64,
            },
        });
    });
    player.connect({
        let listener = listener.clone();
        move |event| {
            listener.event(Event::Player {
                event: PlayerEvent::from(event),
            });
        }
    });
    // Before anything connects: the link ties itself to the server then.
    let link = girens_core::remote::Link::start(&player);
    crate::steered::watch(&link, listener.clone());
    link.connect_changed(move || listener.event(Event::RemoteChanged));
    STATE.with_borrow_mut(|state| state.player = Some(player));
}

/// What is started next plays here: a session of someone else that was
/// steered is let go of.
fn plays_here() {
    if let Some(link) = girens_core::remote::Link::current() {
        link.let_go();
    }
}

/// The player, on the thread of the core.
pub(crate) fn player() -> Player {
    STATE
        .with_borrow(|state| state.player.clone())
        .expect("the player is there before the first call")
}

impl Bridge {
    async fn choose_stream(
        &self,
        item: String,
        version: String,
        kind: StreamKind,
        stream: Option<String>,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let stream = stream.as_deref().map(ItemId::new);
            Ok(player()
                .choose_stream(ItemId::new(&item), ItemId::new(&version), kind, stream)
                .await?)
        })
        .await
    }

    /// Has the player that is steered from here do what a button asks, or
    /// the player here when none is.
    async fn asked(
        &self,
        asked: crate::steered::Asked,
        act: impl FnOnce(&Player) + MaybeSend + 'static,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            if !crate::steered::ask(asked) {
                act(&player());
            }
            Ok(())
        })
        .await
    }

    /// Changes the queue of the player that is steered from here, or of
    /// the player here when none is.
    async fn edited(
        &self,
        edit: crate::steered::Edit,
        act: impl FnOnce(&Player) + MaybeSend + 'static,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            if !crate::steered::edit(edit) {
                act(&player());
            }
            Ok(())
        })
        .await
    }

    /// Has the player do something.
    async fn player<T: MaybeSend + 'static>(
        &self,
        act: impl FnOnce(&Player) -> T + MaybeSend + 'static,
    ) -> Result<T, BridgeError> {
        self.on_core(move || async move { Ok(act(&player())) }).await
    }
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Plays an item: itself, or what it holds (a show, an album, an
    /// artist, a playlist). What happens next comes as events. With `shown`
    /// the interface shows the page of the item already, as loading: it
    /// hears [`PlayerEvent::Stopped`] when the item does not start.
    pub async fn play(
        &self,
        id: String,
        shuffle: bool,
        start: Start,
        shown: bool,
    ) -> Result<(), BridgeError> {
        self.player(move |player| {
            let key = ItemId::new(&id);
            // On the player that was chosen to play on, when one was.
            if girens_core::remote::Link::current().is_some_and(|link| link.play_on_steered(key)) {
                return;
            }
            plays_here();
            if shown {
                player.shows_page();
            }
            player.play(player::PlayTarget::Item(key), shuffle, start.into());
        })
        .await
    }

    /// Plays a playlist from one of its items on.
    pub async fn play_playlist_item(
        &self,
        playlist: String,
        item: String,
    ) -> Result<(), BridgeError> {
        self.player(move |player| {
            let target = player::PlayTarget::PlaylistItem {
                playlist: ItemId::new(&playlist),
                item: ItemId::new(&item),
            };
            plays_here();
            player.play(target, false, StartMode::Ask);
        })
        .await
    }

    /// Plays one of the lists of tracks of an artist from one of its
    /// tracks on: the rest of the list follows. A server that makes no
    /// queue of such a list plays the track within its album.
    pub async fn play_artist_list(
        &self,
        artist: String,
        list: ArtistList,
        track: String,
    ) -> Result<(), BridgeError> {
        self.player(move |player| {
            let target = player::PlayTarget::ArtistList {
                artist: ItemId::new(&artist),
                list: list.into(),
                track: ItemId::new(&track),
            };
            plays_here();
            player.play(target, false, StartMode::Ask);
        })
        .await
    }

    /// Plays a whole library, in the order `sort` or that of the server;
    /// browsed by `of`, that order is one of those.
    pub async fn play_section(
        &self,
        section: String,
        of: Option<Kind>,
        sort: Option<String>,
        shuffle: bool,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let server = crate::server()?;
            let sections = girens_core::runtime::run(async move { server.sections().await }).await?;
            let Some(section) = sections
                .into_iter()
                .find(|known| known.key.as_str() == section)
            else {
                return Err(BridgeError::NotFound {
                    message: format!("no library {section}"),
                });
            };
            let target = player::PlayTarget::Section {
                section,
                of: of.map(Into::into),
                sort,
            };
            plays_here();
            player().play(target, shuffle, StartMode::Ask);
            Ok(())
        })
        .await
    }

    /// Adds an item to the queue: after what plays now, or at the end.
    pub async fn enqueue(&self, id: String, next: bool) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let key = ItemId::new(&id);
            let link = girens_core::remote::Link::current();
            match link.as_ref().and_then(|link| Some((link, link.steered_session()?))) {
                // The queue of a player elsewhere is added to at its end.
                Some((link, session)) => link.add_to_queue(&session, key).await?,
                None => player().enqueue(key, next),
            }
            Ok(())
        })
        .await
    }

    /// Answers [`PlayerEvent::AskResume`].
    pub async fn start_current(&self, start: Start) -> Result<(), BridgeError> {
        self.player(move |player| player.start_current(start.into()))
            .await
    }

    /// Plays another entry of the queue.
    pub async fn play_index(&self, index: u32) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Index(index), move |player| player.play_index(index as usize))
            .await
    }

    pub async fn play_pause(&self) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::PlayPause, Player::play_pause).await
    }

    pub async fn pause(&self) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Pause, Player::pause).await
    }

    pub async fn resume(&self) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Resume, Player::resume).await
    }

    pub async fn stop(&self) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Stop, Player::stop).await
    }

    pub async fn next(&self) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Next, Player::next).await
    }

    pub async fn previous(&self) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Previous, Player::previous).await
    }

    /// Forward by so many seconds, or back for a negative number.
    pub async fn seek_by(&self, seconds: i32) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::SeekBy(seconds), move |player| player.seek_by(seconds)).await
    }

    pub async fn seek_to(&self, position_ms: u64) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::SeekTo(position_ms), move |player| player.seek_to(position_ms)).await
    }

    /// Past the intro or the credits that play now.
    pub async fn skip_part(&self) -> Result<(), BridgeError> {
        self.player(Player::skip_segment).await
    }

    /// So many chapters forward, or back for a negative number.
    pub async fn seek_chapter(&self, steps: i32) -> Result<(), BridgeError> {
        self.player(move |player| player.seek_chapter(steps)).await
    }

    /// Takes the item at `index` of the queue out of it; what plays now
    /// stays. The queue shows it at once.
    pub async fn remove_queued(&self, index: u32) -> Result<(), BridgeError> {
        self.edited(crate::steered::Edit::Remove(index), move |player| player.remove_queued(index as usize))
            .await
    }

    /// Puts back what was last taken out of the queue, where it was.
    pub async fn restore_queued(&self) -> Result<(), BridgeError> {
        self.edited(crate::steered::Edit::Restore, Player::restore_queued).await
    }

    /// Moves the item at `from` in the queue to where the item at `to` is.
    /// The queue shows it at once.
    pub async fn move_queued(&self, from: u32, to: u32) -> Result<(), BridgeError> {
        self.edited(crate::steered::Edit::Move(from, to), move |player| {
            player.move_queued(from as usize, to as usize)
        })
        .await
    }

    /// The playback speed, 1.0 being the normal one.
    pub async fn set_speed(&self, speed: f64) -> Result<(), BridgeError> {
        self.player(move |player| player.set_speed(speed)).await
    }

    /// Has the picture fill the screen, losing what does not fit, instead of
    /// showing all of it between bars.
    pub async fn set_video_fill(&self, fill: bool) -> Result<(), BridgeError> {
        self.player(move |player| player.set_fill(fill)).await
    }

    /// Width by height of the picture that plays, when the player knows it.
    pub async fn video_aspect(&self) -> Result<Option<f64>, BridgeError> {
        self.player(|player| player.video_aspect()).await
    }

    pub async fn set_muted(&self, muted: bool) -> Result<(), BridgeError> {
        self.player(move |player| player.set_muted(muted)).await
    }

    /// From 0 to 100; it is remembered as the setting `volume-level`.
    pub async fn set_volume(&self, volume: i32) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Volume(volume), move |player| player.set_volume(volume)).await
    }

    /// Whether the item that plays starts over when it ends.
    pub async fn set_repeat(&self, repeat: bool) -> Result<(), BridgeError> {
        self.asked(crate::steered::Asked::Repeat(repeat), move |player| player.set_repeat(repeat)).await
    }

    pub async fn set_shuffle(&self, shuffle: bool) -> Result<(), BridgeError> {
        self.player(move |player| player.set_shuffle(shuffle)).await
    }

    /// Chooses one of [`PlayerState::audio_streams`].
    pub async fn set_audio_stream(&self, id: String) -> Result<(), BridgeError> {
        self.player(move |player| player.set_audio_stream(ItemId::new(&id)))
            .await
    }

    /// Chooses one of [`PlayerState::subtitle_streams`], or none.
    pub async fn set_subtitle_stream(&self, id: Option<String>) -> Result<(), BridgeError> {
        self.player(move |player| {
            player.set_subtitle_stream(id.as_deref().map(ItemId::new));
        })
        .await
    }

    /// Plays another of [`PlayerState::versions`], from where playback is.
    pub async fn set_version(&self, id: String) -> Result<(), BridgeError> {
        self.player(move |player| player.set_version(ItemId::new(&id)))
            .await
    }

    /// The files a film or an episode comes in, with the sound and the
    /// subtitles of each, to choose from before it plays. The file that
    /// would play is the first. Nothing for what is not a video.
    pub async fn play_choices(&self, id: String) -> Result<Vec<PlayChoice>, BridgeError> {
        self.on_core(move || async move {
            let server = crate::server()?;
            let key = ItemId::new(&id);
            let mut item = girens_core::runtime::run(async move { server.item(key).await }).await?;
            if !matches!(item.kind, model::ItemKind::Movie | model::ItemKind::Episode | model::ItemKind::Clip) {
                return Ok(Vec::new());
            }
            player().as_it_plays(&mut item);
            Ok(item
                .media
                .iter()
                .enumerate()
                .map(|(index, media)| PlayChoice {
                    id: media.id.to_string(),
                    title: player::file_title(media),
                    selected: index == 0,
                    audio_streams: streams_of(media, StreamKind::Audio),
                    subtitle_streams: streams_of(media, StreamKind::Subtitle),
                })
                .collect())
        })
        .await
    }

    /// Chooses which of [`Self::play_choices`] plays when `item` is started;
    /// what plays of it already goes on in that file.
    pub async fn choose_version(&self, item: String, version: String) -> Result<(), BridgeError> {
        self.player(move |player| player.choose_file(ItemId::new(&item), ItemId::new(&version)))
            .await
    }

    /// Chooses the sound of the file `version` of `item`, before it plays
    /// or while it does.
    pub async fn choose_audio_stream(
        &self,
        item: String,
        version: String,
        stream: String,
    ) -> Result<(), BridgeError> {
        self.choose_stream(item, version, StreamKind::Audio, Some(stream)).await
    }

    /// Chooses the subtitles of the file `version` of `item`, or none.
    pub async fn choose_subtitle_stream(
        &self,
        item: String,
        version: String,
        stream: Option<String>,
    ) -> Result<(), BridgeError> {
        self.choose_stream(item, version, StreamKind::Subtitle, stream).await
    }

    /// The player as it is now.
    pub async fn player_state(&self) -> Result<PlayerState, BridgeError> {
        self.player(|player| {
            if let Some(steered) = crate::steered::state() {
                return steered;
            }
            let loaded = player.loaded_item();
            PlayerState {
                current: player.current_item().as_ref().map(Item::from),
                playing: player.is_playing(),
                paused: player.is_paused(),
                position_ms: player.position(),
                queue: items(&player.queue_items()),
                queue_index: player.queue_index() as u32,
                queue_editable: true,
                shuffled: player.is_shuffled(),
                has_next: player.has_next(),
                has_previous: player.has_previous(),
                speed: player.speed(),
                muted: player.is_muted(),
                volume: player.volume(),
                passed_through: player.sound_passed_through(),
                following: player.is_following(),
                audio_streams: loaded
                    .as_ref()
                    .map(|item| streams(item, StreamKind::Audio))
                    .unwrap_or_default(),
                subtitle_streams: loaded
                    .as_ref()
                    .map(|item| streams(item, StreamKind::Subtitle))
                    .unwrap_or_default(),
                versions: loaded
                    .as_ref()
                    .map(|item| {
                        item.media
                            .iter()
                            .map(|media| Version {
                                id: media.id.to_string(),
                                resolution: media.video_resolution.clone(),
                                container: media.container.clone(),
                                title: player::file_title(media),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                chapters: player
                    .chapters()
                    .iter()
                    .map(|chapter| Chapter {
                        title: chapter.tag.clone(),
                        start_ms: chapter.start_time_offset,
                        end_ms: chapter.end_time_offset,
                    })
                    .collect(),
            }
        })
        .await
    }
}
