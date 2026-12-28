//! What can play in place of this device, as one list: the receivers on the
//! network and the other players of the user that are on. Choosing one is
//! the same whichever it is; so is coming back to this device.
//!
//! A receiver plays what this device tells it to, and the player here goes
//! on as before (see `player::cast`). Another player of a server plays by
//! itself: it is *steered*, which is to say that what is pressed here is
//! done there, and what it plays is shown here as if it played here. A
//! session of someone else that may be controlled is steered the same way.

use girens_ister::remote::{Device, Session};

use super::Link;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// A Chromecast, or what else receives Google Cast.
    Receiver,
    /// Another player of the server in use.
    Player,
}

/// Something to play on instead of this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub kind: TargetKind,
    /// What it is: the model of a receiver, the platform of a player.
    pub detail: String,
    /// Whether it plays in place of this device.
    pub chosen: bool,
}

/// What is steered from here: a player of the user, the session of someone
/// else, or both when that session plays on a player that is known.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Steered {
    device: Option<String>,
    queue: Option<String>,
}

impl Steered {
    /// Whether it is still there: a player that went off, or a session of
    /// someone else that ended, is not.
    fn lasts(&self, own: Option<&String>, devices: &[Device], sessions: &[Session]) -> bool {
        let device_on = self
            .device
            .as_ref()
            .is_some_and(|device| Some(device) != own && devices.iter().any(|known| &known.id == device && known.online));
        device_on || self.queue.as_ref().is_some_and(|queue| sessions.iter().any(|session| &session.queue == queue))
    }

    /// What plays on it: on its player when that is known, as that goes on
    /// to other queues; else the session it was taken by.
    fn session<'a>(&self, sessions: &'a [Session]) -> Option<&'a Session> {
        let on_device =
            self.device.as_ref().and_then(|device| sessions.iter().find(|session| session.device_id.as_ref() == Some(device)));
        on_device.or_else(|| self.queue.as_ref().and_then(|queue| sessions.iter().find(|session| &session.queue == queue)))
    }
}

/// The other players of the user that are on, by name.
fn players(own: Option<&String>, steered: Option<&String>, devices: Vec<Device>) -> Vec<Target> {
    let mut players: Vec<Target> = devices
        .into_iter()
        .filter(|device| device.online && Some(&device.id) != own)
        .map(|device| Target {
            chosen: steered == Some(&device.id),
            id: device.id,
            name: device.name,
            kind: TargetKind::Player,
            detail: device.platform,
        })
        .collect();
    players.sort_by_key(|player| player.name.to_lowercase());
    players
}

impl Link {
    /// What is steered, while it is still there; what is not is let go of.
    fn steered(&self) -> Option<Steered> {
        let own = self.own_device();
        let mut state = self.inner.state.borrow_mut();
        let steered = state.steered.clone()?;
        if steered.lasts(own.as_ref(), &state.devices, &state.sessions) {
            Some(steered)
        } else {
            state.steered = None;
            None
        }
    }

    /// The player that is steered from here, when it is one that is known.
    pub fn steered_device(&self) -> Option<String> {
        self.steered()?.device
    }

    /// Whether what is pressed here is done elsewhere.
    pub fn steers(&self) -> bool {
        self.steered().is_some()
    }

    /// What plays on what is steered; nothing while that player is idle.
    pub fn steered_session(&self) -> Option<Session> {
        let steered = self.steered()?;
        let state = self.inner.state.borrow();
        steered.session(&state.sessions).cloned()
    }

    /// Everything there is to play on instead of this device: receivers
    /// first, then the other players of the user that are on, each by name.
    pub fn targets(&self) -> Vec<Target> {
        let own = self.own_device();
        let steered = self.steered_device();
        let mut targets = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        targets.extend(self.receivers().into_iter().map(|receiver| Target {
            id: receiver.id,
            name: receiver.name,
            kind: TargetKind::Receiver,
            detail: receiver.model,
            chosen: receiver.chosen,
        }));
        let players = players(own.as_ref(), steered.as_ref(), self.devices());
        targets.extend(players);
        targets
    }

    /// Plays on this target from here on: what plays now goes on there, and
    /// what is started after it starts there.
    pub fn play_on_target(&self, id: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.receivers().iter().any(|receiver| receiver.id == id) {
            self.inner.state.borrow_mut().steered = None;
            self.play_on_receiver(id);
            return;
        }
        let known = self.devices().iter().any(|device| device.id == id && device.online);
        if !known || Some(id) == self.own_device().as_deref() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.inner.player.on_receiver() {
            self.leave_receiver();
        }
        self.inner.state.borrow_mut().steered = Some(Steered { device: Some(id.to_owned()), queue: None });
        if self.leads() {
            self.move_to(id);
        }
        self.changed();
    }

    /// Takes the controls of a session that plays elsewhere: what is
    /// pressed here is done there from here on. What plays here stops.
    pub fn steer(&self, session: &Session) {
        if self.is_own(session) {
            return;
        }
        // One thing at a time: what plays here ends, and is where it was
        // when it is asked for again.
        if self.inner.player.is_playing() {
            self.inner.player.stop();
        }
        self.inner.state.borrow_mut().steered =
            Some(Steered { device: session.device_id.clone(), queue: Some(session.queue.clone()) });
        self.changed();
    }

    /// Plays on this device again. What a receiver or a player of the user
    /// played goes on here; a session of someone else is only let go of.
    pub fn play_here(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.inner.player.on_receiver() || self.receivers().iter().any(|receiver| receiver.chosen) {
            self.leave_receiver();
        }
        let session = self.steered_session();
        if self.inner.state.borrow_mut().steered.take().is_none() {
            return;
        }
        if let Some(session) = session.filter(|session| self.can_fetch(session)) {
            self.fetch(&session);
        }
        self.changed();
    }

    /// Stops playing elsewhere without what plays there coming here: a
    /// receiver or a steered player goes on by itself, and nothing plays
    /// here.
    pub fn leave_there(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.inner.player.on_receiver() || self.receivers().iter().any(|receiver| receiver.chosen) {
            self.forget_receiver();
        }
        self.let_go();
    }

    /// Lets go of what is steered without asking for what it plays: what
    /// is started next plays here.
    pub fn let_go(&self) {
        if self.inner.state.borrow_mut().steered.take().is_some() {
            self.changed();
        }
    }

    /// Starts the item with this rating key on what is steered, when that
    /// is a player of the user. Tells whether it did: when not, it is for
    /// the player here to play.
    pub fn play_on_steered(&self, key: girens_model::ItemId) -> bool {
        let Some(device) = self.steered_device() else {
            return false;
        };
        self.play_on(&device, key);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str, online: bool) -> Device {
        Device { id: id.into(), name: name.into(), platform: "android".into(), online, last_seen_at: None }
    }

    fn session(queue: &str, device: Option<&str>) -> Session {
        serde_json::from_value(serde_json::json!({
            "playQueueId": queue,
            "userId": "someone",
            "progressInMilliseconds": 0,
            "playState": "PLAYING",
            "controllable": true,
            "deviceId": device,
            "activityKind": "PLAYBACK",
        }))
        .expect("a session")
    }

    #[test]
    fn only_other_players_that_are_on_can_be_played_on() {
        let own = "here".to_owned();
        let devices = vec![
            device("tv", "television", true),
            device("old", "Old phone", false),
            device("here", "This phone", true),
            device("pad", "Tablet", true),
        ];
        let found = players(Some(&own), Some(&"pad".to_owned()), devices);
        let names: Vec<(&str, bool)> = found.iter().map(|target| (target.name.as_str(), target.chosen)).collect();
        assert_eq!(names, [("Tablet", true), ("television", false)]);
    }

    #[test]
    fn a_player_is_steered_until_it_goes_off() {
        let steered = Steered { device: Some("tv".into()), queue: None };
        // Also while it plays nothing.
        assert!(steered.lasts(None, &[device("tv", "Television", true)], &[]));
        assert!(!steered.lasts(None, &[device("tv", "Television", false)], &[]));
        assert!(!steered.lasts(Some(&"tv".to_owned()), &[device("tv", "Television", true)], &[]));
    }

    #[test]
    fn a_session_of_someone_else_is_steered_while_it_lasts() {
        let steered = Steered { device: None, queue: Some("q7".into()) };
        let playing = [session("q7", None)];
        assert!(steered.lasts(None, &[], &playing));
        assert_eq!(steered.session(&playing).map(|session| session.queue.as_str()), Some("q7"));
        assert!(!steered.lasts(None, &[], &[]));
    }

    #[test]
    fn what_a_steered_player_goes_on_to_is_what_is_steered() {
        // Taken by a session that has ended since: its player plays another.
        let steered = Steered { device: Some("tv".into()), queue: Some("q1".into()) };
        let playing = [session("q9", Some("pad")), session("q2", Some("tv"))];
        assert_eq!(steered.session(&playing).map(|session| session.queue.as_str()), Some("q2"));
    }
}
