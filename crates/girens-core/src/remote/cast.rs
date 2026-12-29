//! The receivers on the network (Chromecasts and what else receives Google
//! Cast), which are not players of a server: they are found by listening
//! for them, and play in place of this device (see `player::cast`).

use std::rc::Rc;

use girens_cast::discover::{Change, Found, Watch};

use super::Link;
use crate::i18n::gettext;
use crate::player::cast::CastPage;
use crate::player::Event;
use crate::task;

/// A receiver that was found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receiver {
    pub id: String,
    pub name: String,
    pub model: String,
    /// Whether it plays in place of this device.
    pub chosen: bool,
}

#[derive(Default)]
pub(super) struct Receivers {
    /// Whether receivers are looked for, here or by the interface.
    watched: bool,
    /// Looks for receivers for as long as it is kept.
    watch: Option<Watch>,
    found: Vec<Found>,
    /// The one that plays in place of this device, or is being connected to.
    chosen: Option<String>,
    /// Counts the choices, so that a connection that took long does not
    /// undo a choice made meanwhile.
    choice: u64,
}

impl Link {
    /// Starts looking for receivers, when that was not done yet. What is
    /// found is told as a change of the link.
    ///
    /// Not on Android and Apple's systems, where an application may only
    /// listen on the network through the system, nor on Windows, where the
    /// firewall asks the user about an application that listens: there the
    /// interface has the system look and hands in what it finds (see
    /// [`Link::add_receiver`]).
    pub fn watch_receivers(&self) {
        if std::mem::replace(&mut self.inner.state.borrow_mut().receivers.watched, true) {
            return;
        }
        // Once, here: a receiver that leaves by itself is no longer chosen.
        let weak = Rc::downgrade(&self.inner);
        self.inner.player.connect(move |event| {
            let (Event::ReceiverChanged, Some(inner)) = (event, weak.upgrade()) else {
                return;
            };
            if !inner.player.on_receiver() {
                inner.state.borrow_mut().receivers.chosen = None;
            }
            Link { inner }.changed();
        });
        if cfg!(any(target_os = "android", target_os = "windows", target_vendor = "apple")) {
            return;
        }
        let main = task::main_handle();
        // The link is of the main loop: what is found is taken there, and
        // only there is the link looked up.
        let watch = Watch::start(move |change| {
            main.invoke(move || {
                if let Some(link) = Link::current() {
                    link.heard_receiver(change);
                }
            });
        });
        match watch {
            Ok(watch) => self.inner.state.borrow_mut().receivers.watch = Some(watch),
            Err(error) => log::warn!("Could not look for receivers: {error}"),
        }
    }

    fn heard_receiver(&self, change: Change) {
        {
            let found = &mut self.inner.state.borrow_mut().receivers.found;
            match change {
                Change::Found(receiver) => {
                    if found.contains(&receiver) {
                        return;
                    }
                    found.retain(|known| known.id != receiver.id);
                    found.push(receiver);
                    found.sort_by_key(|receiver| receiver.name.to_lowercase());
                }
                Change::Lost(id) => found.retain(|known| known.id != id),
            }
        }
        self.changed();
    }

    /// Adds a receiver that was found otherwise than by listening here: by
    /// the interface, or named by its address.
    pub fn add_receiver(&self, id: &str, name: &str, model: &str, address: std::net::SocketAddr) {
        self.watch_receivers();
        self.heard_receiver(Change::Found(Found {
            id: id.to_owned(),
            name: name.to_owned(),
            model: model.to_owned(),
            address,
        }));
    }

    /// Takes away a receiver the interface no longer finds.
    pub fn remove_receiver(&self, id: &str) {
        self.heard_receiver(Change::Lost(id.to_owned()));
    }

    /// The receivers that were found, by name.
    pub fn receivers(&self) -> Vec<Receiver> {
        let state = self.inner.state.borrow();
        state
            .receivers
            .found
            .iter()
            .map(|found| Receiver {
                id: found.id.clone(),
                name: found.name.clone(),
                model: found.model.clone(),
                chosen: state.receivers.chosen.as_deref() == Some(found.id.as_str()),
            })
            .collect()
    }

    /// Plays on this receiver from here on: what plays now goes on there.
    pub fn play_on_receiver(&self, id: &str) {
        let (address, name, model, choice) = {
            let mut state = self.inner.state.borrow_mut();
            let Some(found) = state.receivers.found.iter().find(|found| found.id == id) else {
                return;
            };
            let (address, name, model) = (found.address, found.name.clone(), found.model.clone());
            state.receivers.chosen = Some(id.to_owned());
            state.receivers.choice += 1;
            (address, name, model, state.receivers.choice)
        };
        self.changed();
        let link = self.clone();
        task::spawn_local(async move {
            let connected = CastPage::connect(address).await;
            if let Ok(page) = &connected {
                page.set_model(&model);
            }
            if link.inner.state.borrow().receivers.choice != choice {
                // Something else was chosen while this one took its time.
                if let Ok(page) = connected {
                    page.leave();
                }
                return;
            }
            match connected {
                Ok(page) => {
                    link.inner.player.play_on_receiver(page);
                    // To be read as "Plays on Living room".
                    crate::notify::message(&gettext("Plays on {}").replace("{}", &name));
                }
                Err(error) => {
                    link.inner.state.borrow_mut().receivers.chosen = None;
                    crate::notify::failure(&gettext("Could not reach the other device"), &error);
                    link.changed();
                }
            }
        });
    }

    /// Lets go of the receiver and leaves it playing what it plays.
    pub fn forget_receiver(&self) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.receivers.chosen = None;
            state.receivers.choice += 1;
        }
        self.inner.player.forget_receiver();
        self.changed();
    }

    /// Plays on this device again.
    pub fn leave_receiver(&self) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.receivers.chosen = None;
            state.receivers.choice += 1;
        }
        self.inner.player.leave_receiver();
        self.changed();
    }
}
