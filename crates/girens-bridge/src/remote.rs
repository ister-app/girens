//! What plays on other players, controlling them, and playing along.
//!
//! A Plex server shows the players of the account and lets them be
//! controlled; an Ister server also lets a player play along with another
//! one, also of someone else who shares it.

use girens_core::remote::Link;
use girens_ister::remote::{Control, PlayState, Repeat, Session};
use girens_model::ItemId;

use crate::{Bridge, BridgeError};

/// Something that plays on a player, here or elsewhere.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct RemoteSession {
    /// What to hand to the calls that are about this session.
    pub id: String,
    pub title: Option<String>,
    pub user_name: Option<String>,
    pub device_name: Option<String>,
    /// What the server knows its player by, where it tells.
    pub device_id: Option<String>,
    pub paused: bool,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    /// 0–100, when the player tells.
    pub volume: Option<i32>,
    /// Whether the user here may control it.
    pub controllable: bool,
    /// How many players play along with it.
    pub followers: u32,
    /// Whether it is what plays here.
    pub own: bool,
    /// Whether it is of the user here, on whichever device.
    pub own_user: bool,
    /// Whether what it plays can go on here instead.
    pub can_fetch: bool,
}

/// The queue of the player of a session.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SessionQueue {
    pub items: Vec<crate::types::Item>,
    /// Which of them plays.
    pub playing: Option<u32>,
}

/// Another player of the user.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct RemoteDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub online: bool,
    /// Whether it is this device.
    pub own: bool,
}

/// A Chromecast, or what else receives Google Cast, on the network: it
/// plays in place of this device, whatever the server.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct RemoteReceiver {
    pub id: String,
    pub name: String,
    pub model: String,
    /// Whether it plays in place of this device.
    pub chosen: bool,
}

/// What a [`RemoteTarget`] is.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TargetKind {
    /// A Chromecast, or what else receives Google Cast.
    Receiver,
    /// Another player of the server in use.
    Player,
}

/// Something to play on instead of this device: a receiver on the network,
/// or another player of the user that is on. They are chosen and let go of
/// the same way, with [`Bridge::play_on_target`] and [`Bridge::play_here`].
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct RemoteTarget {
    pub id: String,
    pub name: String,
    pub kind: TargetKind,
    /// The model of a receiver, the platform of a player.
    pub detail: String,
    /// Whether it plays in place of this device.
    pub chosen: bool,
}

/// What there is besides this player.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct RemoteState {
    /// Whether the server in use knows other players at all.
    pub available: bool,
    /// Whether sessions can be played along with.
    pub can_follow: bool,
    pub sessions: Vec<RemoteSession>,
    pub devices: Vec<RemoteDevice>,
    /// The receivers that were found on the network; none in a browser.
    pub receivers: Vec<RemoteReceiver>,
    /// Everything there is to play on instead of this device: the
    /// receivers and the other players of the user that are on.
    pub targets: Vec<RemoteTarget>,
    /// The session whose player does what the buttons of the player here
    /// ask for, and is shown as the player here.
    pub steered: Option<String>,
    /// Whether what is pressed here is done elsewhere, also while that
    /// player is idle.
    pub steers: bool,
    /// The session this player plays along with.
    pub following: Option<String>,
    /// Whether something plays here that can go on elsewhere.
    pub can_move: bool,
}

/// What to have another player do.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum RemoteControl {
    Play,
    Pause,
    Next,
    Previous,
    Seek { position_ms: u64 },
    /// 0–100.
    Volume { volume: i32 },
    /// Whether what plays there starts over when it ends.
    Repeat { repeat: bool },
    Stop,
}

fn link() -> Result<Link, BridgeError> {
    Link::current().ok_or_else(BridgeError::not_connected)
}

fn session(link: &Link, id: &str) -> Result<Session, BridgeError> {
    link.sessions()
        .into_iter()
        .find(|session| session.queue == id)
        .ok_or_else(|| BridgeError::NotFound {
            message: format!("nothing plays as {id} any more"),
        })
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// What plays elsewhere and which other players there are, as the
    /// server told last. `Event::RemoteChanged` says when to ask again.
    pub async fn remote_state(&self) -> Result<RemoteState, BridgeError> {
        self.on_core(|| async {
            let link = link()?;
            let own_device = link.own_device();
            let sessions = link
                .sessions()
                .iter()
                .map(|session| RemoteSession {
                    id: session.queue.clone(),
                    title: session.title.clone(),
                    user_name: session.user_name.clone(),
                    device_name: session.device_name.clone(),
                    device_id: session.device_id.clone(),
                    paused: session.play_state == PlayState::Paused,
                    position_ms: session.progress,
                    duration_ms: session.duration,
                    volume: session.volume,
                    controllable: session.controllable,
                    followers: session.follower_count,
                    own: link.is_own(session),
                    own_user: link.is_own_user(session),
                    can_fetch: link.can_fetch(session),
                })
                .collect();
            let devices = link
                .devices()
                .into_iter()
                .map(|device| RemoteDevice {
                    own: Some(&device.id) == own_device.as_ref(),
                    id: device.id,
                    name: device.name,
                    platform: device.platform,
                    online: device.online,
                })
                .collect();
            #[cfg(not(target_arch = "wasm32"))]
            let receivers: Vec<RemoteReceiver> = {
                link.watch_receivers();
                link.receivers()
                    .into_iter()
                    .map(|receiver| RemoteReceiver {
                        id: receiver.id,
                        name: receiver.name,
                        model: receiver.model,
                        chosen: receiver.chosen,
                    })
                    .collect()
            };
            #[cfg(target_arch = "wasm32")]
            let receivers = Vec::new();
            let targets = link
                .targets()
                .into_iter()
                .map(|target| RemoteTarget {
                    id: target.id,
                    name: target.name,
                    kind: match target.kind {
                        girens_core::remote::TargetKind::Receiver => TargetKind::Receiver,
                        girens_core::remote::TargetKind::Player => TargetKind::Player,
                    },
                    detail: target.detail,
                    chosen: target.chosen,
                })
                .collect();
            Ok(RemoteState {
                targets,
                steered: link.steered_session().map(|session| session.queue),
                steers: link.steers(),
                available: Link::tied() || !receivers.is_empty(),
                can_follow: link.shares(),
                sessions,
                devices,
                receivers,
                following: link.following().map(|queue| queue.to_string()),
                can_move: link.leads(),
            })
        })
        .await
    }

    /// Has the player of a session do something. Whether it did shows in
    /// what the session is next; a refusal comes as a message.
    pub async fn remote_control(
        &self,
        session_id: String,
        control: RemoteControl,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            let session = session(&link, &session_id)?;
            let control = match control {
                RemoteControl::Play => Control::Play,
                RemoteControl::Pause => Control::Pause,
                RemoteControl::Next => Control::Next,
                RemoteControl::Previous => Control::Previous,
                RemoteControl::Seek { position_ms } => Control::Seek(position_ms),
                RemoteControl::Volume { volume } => Control::Volume(volume),
                RemoteControl::Repeat { repeat: true } => Control::Repeat(Repeat::One),
                RemoteControl::Repeat { repeat: false } => Control::Repeat(Repeat::None),
                RemoteControl::Stop => Control::Stop,
            };
            link.control(&session, control);
            Ok(())
        })
        .await
    }

    /// What the player of a session has in its queue, and which of it
    /// plays. Nothing when the queue of that session is not known.
    pub async fn session_queue(&self, session_id: String) -> Result<SessionQueue, BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            let session = session(&link, &session_id)?;
            if !link.knows_queue(&session) {
                return Ok(SessionQueue { items: Vec::new(), playing: None });
            }
            let Some(queue) = link.queue_of(&session).await else {
                return Ok(SessionQueue { items: Vec::new(), playing: None });
            };
            let queue = queue?;
            let entry = link.entry_of(&session);
            let playing = entry
                .and_then(|entry| queue.items.iter().position(|item| item.play_queue_item_id == Some(entry)))
                .map(|index| index as u32);
            Ok(SessionQueue {
                items: crate::types::items(&queue.items),
                playing,
            })
        })
        .await
    }

    /// Has the player of a session go to the item at `index` of its queue,
    /// as [`Self::session_queue`] listed it.
    pub async fn session_skip_to(&self, session_id: String, index: u32) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            let session = session(&link, &session_id)?;
            let Some(queue) = link.queue_of(&session).await else {
                return Ok(());
            };
            if let Some(item) = queue?.items.get(index as usize) {
                link.skip_to(&session, item);
            }
            Ok(())
        })
        .await
    }

    /// Adds an item to the end of the queue of a session.
    pub async fn add_to_session(&self, session_id: String, item_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            let session = session(&link, &session_id)?;
            Ok(link.add_to_queue(&session, ItemId::new(&item_id)).await?)
        })
        .await
    }

    /// Who may control one session of the user, whatever is set for the
    /// others: everyone, nobody or the people named. Without a scope it
    /// follows the settings again. Only an Ister server has this.
    pub async fn set_session_sharing(
        &self,
        session_id: String,
        scope: Option<crate::account::ControlScope>,
        people: Vec<String>,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            use crate::account::ControlScope;
            let link = link()?;
            let session = session(&link, &session_id)?;
            let Some(server) = link.server() else {
                return Err(BridgeError::failed("this server does not share a session by itself"));
            };
            let scope = scope.map(|scope| match scope {
                ControlScope::Nobody => "PRIVATE",
                ControlScope::Everyone => "EVERYONE",
                ControlScope::People => "ALLOWLIST",
                ControlScope::WhoeverSees => "SAME_AS_NOW_PLAYING",
            });
            let queue = session.queue_id();
            Ok(girens_core::runtime::run(async move { server.set_session_sharing(queue, scope, &people).await }).await?)
        })
        .await
    }

    /// Plays an item on another device of the user.
    pub async fn play_on(&self, device_id: String, item_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            link()?.play_on(&device_id, ItemId::new(&item_id));
            Ok(())
        })
        .await
    }

    /// Plays on a target from here on, a receiver or another player of the
    /// user: what plays now goes on there, and so does what is played
    /// after it. The player here then shows what plays there.
    pub async fn play_on_target(&self, target_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            link()?.play_on_target(&target_id);
            Ok(())
        })
        .await
    }

    /// Plays on this device again: what the target played goes on here.
    pub async fn play_here(&self) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            link()?.play_here();
            Ok(())
        })
        .await
    }

    /// Stops playing elsewhere and leaves what plays there playing: nothing
    /// comes to this device, and the player here shows nothing of it any
    /// more.
    pub async fn leave_there(&self) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            link()?.leave_there();
            Ok(())
        })
        .await
    }

    /// Takes the controls of a session that plays elsewhere: the player
    /// here shows it, and its buttons are done there, until
    /// [`Self::play_here`].
    pub async fn steer(&self, session_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            link.steer(&session(&link, &session_id)?);
            Ok(())
        })
        .await
    }

    /// Plays on a receiver from here on: what plays now goes on there, and
    /// so does what is played after it.
    pub async fn play_on_receiver(&self, receiver_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            #[cfg(not(target_arch = "wasm32"))]
            link()?.play_on_receiver(&receiver_id);
            #[cfg(target_arch = "wasm32")]
            let _ = receiver_id;
            Ok(())
        })
        .await
    }

    /// Hands in a receiver the interface found on the network, where the
    /// system does the looking (Android, Apple's systems, Windows): `_googlecast._tcp`,
    /// with the name it announces itself under as `id`, and `fn` and `md` of
    /// its text record as name and model. `host` is its address in numbers.
    pub async fn receiver_found(
        &self,
        id: String,
        name: String,
        model: String,
        host: String,
        port: u16,
    ) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let ip: std::net::IpAddr = host
                    .trim_matches(['[', ']'])
                    .parse()
                    .map_err(|_| BridgeError::NotFound { message: format!("{host} is not an address") })?;
                let name = if name.is_empty() { id.clone() } else { name };
                link()?.add_receiver(&id, &name, &model, std::net::SocketAddr::new(ip, port));
            }
            #[cfg(target_arch = "wasm32")]
            let _ = (id, name, model, host, port);
            Ok(())
        })
        .await
    }

    /// Says that a receiver the interface found is gone.
    pub async fn receiver_lost(&self, id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            #[cfg(not(target_arch = "wasm32"))]
            link()?.remove_receiver(&id);
            #[cfg(target_arch = "wasm32")]
            let _ = id;
            Ok(())
        })
        .await
    }

    /// Plays on this device again; what plays on the receiver goes on here.
    pub async fn leave_receiver(&self) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            #[cfg(not(target_arch = "wasm32"))]
            link()?.leave_receiver();
            Ok(())
        })
        .await
    }

    /// Has what plays here go on on another device of the user.
    pub async fn move_to(&self, device_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            link()?.move_to(&device_id);
            Ok(())
        })
        .await
    }

    /// Has what a session plays go on here instead.
    pub async fn fetch(&self, session_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            link.fetch(&session(&link, &session_id)?);
            Ok(())
        })
        .await
    }

    /// Plays along with a session: this player then plays what that one
    /// plays, where it is.
    pub async fn follow(&self, session_id: String) -> Result<(), BridgeError> {
        self.on_core(move || async move {
            let link = link()?;
            let session = session(&link, &session_id)?;
            link.follow(session.queue_id());
            Ok(())
        })
        .await
    }

    pub async fn stop_following(&self) -> Result<(), BridgeError> {
        self.on_core(|| async {
            link()?.stop_following();
            Ok(())
        })
        .await
    }
}
