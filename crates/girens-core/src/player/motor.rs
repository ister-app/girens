//! Where both mpv and the player of the interface are there, as on Android:
//! what the rest knows as mpv is then whichever of the two was chosen for
//! what plays (see [`Mpv::choose`]). mpv is made when it is first chosen.

use std::cell::{Cell, OnceCell};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use super::engine;

/// What a property can be set to, for both.
pub trait SetData: libmpv2::SetData + engine::SetData {}

impl<T: libmpv2::SetData + engine::SetData> SetData for T {}

/// What a property can be read as, from both.
pub trait GetData: libmpv2::GetData + engine::GetData {}

impl<T: libmpv2::GetData + engine::GetData> GetData for T {}

#[derive(Debug)]
pub enum Error {
    Mpv(libmpv2::Error),
    Page(engine::Error),
    /// Nothing was chosen to play with yet.
    Neither,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Mpv(err) => err.fmt(f),
            Error::Page(err) => err.fmt(f),
            Error::Neither => f.write_str("no player was chosen"),
        }
    }
}

/// The player that was chosen, by the name the rest knows it under.
pub struct Mpv {
    mpv: OnceCell<Arc<libmpv2::Mpv>>,
    page: OnceCell<engine::Mpv>,
    on_page: Cell<bool>,
    /// Called, on the main loop, when the interface told something.
    wake: Rc<dyn Fn()>,
}

impl Mpv {
    pub fn new(wake: impl Fn() + 'static) -> Self {
        Self {
            mpv: OnceCell::new(),
            page: OnceCell::new(),
            on_page: Cell::new(false),
            wake: Rc::new(wake),
        }
    }

    /// Plays with the player of the interface from here on (`page`), or
    /// with mpv, which `make` makes when there is none yet. The other one
    /// lets go of what it played. Without a player of the interface mpv
    /// plays all the same. Tells whether the interface plays.
    pub fn choose(
        &self,
        page: bool,
        make: impl FnOnce() -> Result<Arc<libmpv2::Mpv>, String>,
    ) -> Result<bool, String> {
        let mut page = page;
        if page && self.page.get().is_none() {
            let wake = self.wake.clone();
            match engine::Mpv::new(move || wake()) {
                Ok(made) => {
                    let _ = self.page.set(made);
                }
                Err(err) => {
                    log::warn!("The interface has no player, mpv plays: {err}");
                    page = false;
                }
            }
        }
        if !page && self.mpv.get().is_none() {
            let _ = self.mpv.set(make()?);
        }
        if self.on_page.replace(page) != page {
            let stopped = if page {
                self.mpv.get().map(|mpv| mpv.command("stop", &[]).map_err(Error::Mpv))
            } else {
                // A receiver that was let go of has stopped already, and
                // without it a desktop has no other player to stop.
                self.page
                    .get()
                    .filter(|page| page.has_page() || engine::stands_in())
                    .map(|page| page.command("stop", &[]).map_err(Error::Page))
            };
            if let Some(Err(err)) = stopped {
                log::warn!("The player that is left did not stop: {err}");
            }
            // The interface gives what the video is drawn on to the one
            // that plays.
            if let Some(player) = self.page.get() {
                let _ = player.set_property("active", page);
            }
        }
        Ok(page)
    }

    /// Whether the player of the interface is the one that plays.
    pub fn on_page(&self) -> bool {
        self.on_page.get() && self.page.get().is_some()
    }

    /// mpv, when it was made, whichever plays.
    pub fn mpv(&self) -> Option<&Arc<libmpv2::Mpv>> {
        self.mpv.get()
    }

    /// mpv, when it is the one that plays.
    pub fn playing_mpv(&self) -> Option<&Arc<libmpv2::Mpv>> {
        self.mpv.get().filter(|_| !self.on_page.get())
    }

    pub fn set_property<T: SetData>(&self, name: &str, value: T) -> Result<(), Error> {
        match (self.on_page(), self.page.get(), self.mpv.get()) {
            (true, Some(page), _) => page.set_property(name, value).map_err(Error::Page),
            (false, _, Some(mpv)) => mpv.set_property(name, value).map_err(Error::Mpv),
            _ => Err(Error::Neither),
        }
    }

    pub fn get_property<T: GetData>(&self, name: &str) -> Result<T, Error> {
        match (self.on_page(), self.page.get(), self.mpv.get()) {
            (true, Some(page), _) => page.get_property(name).map_err(Error::Page),
            (false, _, Some(mpv)) => mpv.get_property(name).map_err(Error::Mpv),
            _ => Err(Error::Neither),
        }
    }

    pub fn command(&self, name: &str, args: &[&str]) -> Result<(), Error> {
        match (self.on_page(), self.page.get(), self.mpv.get()) {
            (true, Some(page), _) => page.command(name, args).map_err(Error::Page),
            (false, _, Some(mpv)) => mpv.command(name, args).map_err(Error::Mpv),
            _ => Err(Error::Neither),
        }
    }

    /// The next thing the interface told, if any, whichever plays.
    pub fn next_told(&self) -> Option<engine::Told> {
        self.page.get().and_then(engine::Mpv::next_told)
    }
}
