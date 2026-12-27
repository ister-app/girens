//! Asks the sound server, over the PulseAudio protocol, and has it change
//! what keeps surround sound from being passed on.
//!
//! Every function here connects, waits for its answers and lets go again:
//! call them from a thread that may wait, except [`release`], which is
//! short and has to be done before Girens is gone.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::introspect::Introspector;
use libpulse_binding::context::{Context, FlagSet, State};
use libpulse_binding::format::{Encoding, Info as Format};
use libpulse_binding::mainloop::standard::Mainloop;
use libpulse_binding::operation::{Operation, State as OperationState};
use libpulse_binding::proplist::Proplist;
use libpulse_binding::time::MicroSeconds;

use super::{parse_eld, receiver_formats, Card, Output, Stream};

/// The name of the sink other sound waits on, by which one that was left
/// behind is known.
const HOLD_SINK: &str = "girens_passthrough_hold";

/// The property of that sink that names the sink its streams came from.
const HELD_FROM: &str = "girens.held.from";

/// How long the sound server gets to answer.
const PATIENCE: Duration = Duration::from_secs(3);

/// Everything a list of the sound server has, each entry as `$read` makes
/// of it.
macro_rules! list {
    ($session:expr, $ask:ident, $read:expr $(,)?) => {{
        let found = Rc::new(RefCell::new(Vec::new()));
        let answer = found.clone();
        let operation = $session.context.introspect().$ask(move |result| {
            if let ListResult::Item(item) = result {
                answer.borrow_mut().push(($read)(item));
            }
        });
        $session.wait(operation).map(|()| found.take())
    }};
}

/// A connection to the sound server.
struct Session {
    mainloop: Mainloop,
    context: Context,
}

impl Session {
    /// Connects to look.
    fn open() -> Result<Self, String> {
        Self::connect(false)
    }

    /// Connects to change how the sound goes. PipeWire only lets a program
    /// in a sandbox look, unless it says that managing the sound is what it
    /// is there for, as a volume control does.
    fn manage() -> Result<Self, String> {
        Self::connect(true)
    }

    fn connect(manage: bool) -> Result<Self, String> {
        let mainloop = Mainloop::new().ok_or("no main loop")?;
        let mut properties = Proplist::new().ok_or("no properties")?;
        if manage {
            let _ = properties.set_str("media.category", "Manager");
        }
        let mut context =
            Context::new_with_proplist(&mainloop, "Girens", &properties).ok_or("no context")?;
        context
            .connect(None, FlagSet::NOAUTOSPAWN, None)
            .map_err(|err| format!("could not connect: {err}"))?;
        let mut session = Self { mainloop, context };
        let until = Instant::now() + PATIENCE;
        loop {
            match session.context.get_state() {
                State::Ready => return Ok(session),
                State::Failed | State::Terminated => {
                    return Err(format!("could not connect: {}", session.context.errno()))
                }
                _ => session.turn(until)?,
            }
        }
    }

    /// Lets the connection do what is waiting, for a moment at most.
    fn turn(&mut self, until: Instant) -> Result<(), String> {
        if Instant::now() > until {
            return Err("the sound server does not answer".into());
        }
        self.mainloop
            .prepare(Some(MicroSeconds(50_000)))
            .and_then(|()| self.mainloop.poll())
            .and_then(|_| self.mainloop.dispatch())
            .map(|_| ())
            .map_err(|err| format!("the connection failed: {err}"))
    }

    /// Waits for the answer to `operation`.
    fn wait<T: ?Sized>(&mut self, operation: Operation<T>) -> Result<(), String> {
        let until = Instant::now() + PATIENCE;
        while operation.get_state() == OperationState::Running {
            self.turn(until)?;
        }
        Ok(())
    }

    /// Waits for an answer that only tells whether it worked.
    fn done(
        &mut self,
        what: &str,
        ask: impl FnOnce(&mut Introspector, Box<dyn FnMut(bool)>) -> Operation<dyn FnMut(bool)>,
    ) -> Result<(), String> {
        let worked = Rc::new(RefCell::new(false));
        let answer = worked.clone();
        let operation = ask(
            &mut self.context.introspect(),
            Box::new(move |success| *answer.borrow_mut() = success),
        );
        self.wait(operation)?;
        if *worked.borrow() {
            Ok(())
        } else {
            Err(format!("{what}: {}", self.context.errno()))
        }
    }

    fn sinks(&mut self) -> Result<Vec<Sink>, String> {
        list!(
            self,
            get_sink_info_list,
            |sink: &libpulse_binding::context::introspect::SinkInfo| {
                let port = sink.active_port.as_ref().and_then(|port| port.name.clone());
                let port = port.map(|name| name.into_owned());
                let name = sink.name.clone().unwrap_or_default().into_owned();
                let mentions = |word: &str| {
                    name.contains(word) || port.as_deref().is_some_and(|port| port.contains(word))
                };
                Sink {
                    index: sink.index,
                    digital: mentions("hdmi") || mentions("iec958"),
                    name,
                    card: sink.card,
                    port,
                    formats: sink.formats.iter().filter_map(format_name).collect(),
                    alsa_card: sink.proplist.get_str("alsa.card"),
                    held_from: sink.proplist.get_str(HELD_FROM),
                }
            },
        )
    }

    fn inputs(&mut self) -> Result<Vec<Input>, String> {
        list!(
            self,
            get_sink_input_info_list,
            |input: &libpulse_binding::context::introspect::SinkInputInfo| {
                let property = |key| input.proplist.get_str(key);
                Input {
                    index: input.index,
                    sink: input.sink,
                    name: property("application.name")
                        .or_else(|| input.name.clone().map(|name| name.into_owned()))
                        .unwrap_or_default(),
                    process: property("application.process.id"),
                    binary: property("application.process.binary"),
                }
            },
        )
    }

    /// The sink mpv plays on: the one it was pointed at, or the usual one.
    fn sink(&mut self) -> Result<Sink, String> {
        let name = match std::env::var("PULSE_SINK") {
            Ok(name) if !name.is_empty() => name,
            _ => {
                let found = Rc::new(RefCell::new(None));
                let answer = found.clone();
                let operation = self.context.introspect().get_server_info(move |server| {
                    *answer.borrow_mut() = server.default_sink_name.clone().map(|name| name.into_owned());
                });
                self.wait(operation)?;
                let name = found.borrow_mut().take();
                name.ok_or("no default sink")?
            }
        };
        let sink = self.sinks()?.into_iter().find(|sink| sink.name == name);
        sink.ok_or_else(|| format!("no sink {name}"))
    }

    /// The modules that made a sink for other sound to wait on.
    fn hold_modules(&mut self) -> Result<Vec<u32>, String> {
        let modules = list!(
            self,
            get_module_info_list,
            |module: &libpulse_binding::context::introspect::ModuleInfo| {
                let argument = module.argument.as_deref().unwrap_or_default();
                (module.name.as_deref() == Some("module-null-sink") && argument.contains(HOLD_SINK))
                    .then_some(module.index)
            },
        )?;
        Ok(modules.into_iter().flatten().collect())
    }

    /// Puts the sound that waits back where it came from and removes the
    /// sink it waited on. Tells whether there was such a sink.
    fn put_back(&mut self) -> Result<bool, String> {
        let modules = self.hold_modules()?;
        if let Some(hold) = self.sinks()?.into_iter().find(|sink| sink.name == HOLD_SINK) {
            let waiting = self.inputs()?.into_iter().filter(|input| input.sink == hold.index);
            for input in waiting {
                // Without its sink it goes to the usual output by itself.
                let moved = match &hold.held_from {
                    Some(sink) => self.move_input(input.index, sink),
                    None => Ok(()),
                };
                if let Err(err) = moved {
                    log::info!("Stream {} is left to the sound server: {err}", input.index);
                }
            }
        }
        for module in &modules {
            self.unload(*module)?;
        }
        Ok(!modules.is_empty())
    }

    fn move_input(&mut self, input: u32, sink: &str) -> Result<(), String> {
        self.done("could not move a stream", |server, answer| {
            server.move_sink_input_by_name(input, sink, Some(answer))
        })
    }

    fn unload(&mut self, module: u32) -> Result<(), String> {
        self.done("could not unload the module", |server, answer| {
            server.unload_module(module, answer)
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.context.disconnect();
    }
}

struct Sink {
    index: u32,
    name: String,
    card: Option<u32>,
    port: Option<String>,
    formats: Vec<String>,
    digital: bool,
    /// The number ALSA has for its card.
    alsa_card: Option<String>,
    /// On the sink other sound waits on: where that sound came from.
    held_from: Option<String>,
}

struct Input {
    index: u32,
    sink: u32,
    name: String,
    process: Option<String>,
    binary: Option<String>,
}

impl Input {
    /// Whether mpv plays this, inside Girens. In a sandbox the process has
    /// a number another process may have outside of it: the name tells too.
    fn is_own(&self) -> bool {
        let binary = std::env::current_exe().ok();
        let binary = binary.as_deref().and_then(|path| path.file_name()?.to_str());
        self.process.as_deref() == Some(std::process::id().to_string().as_str())
            && self.binary.as_deref() == binary
    }
}

/// The name PulseAudio has for a format, as `pactl` shows it.
fn format_name(format: &Format) -> Option<String> {
    Encoding::to_string(format.get_encoding()).map(|name| name.into_owned())
}

/// What the sound server tells about the output Girens plays on.
pub fn look() -> Result<Output, String> {
    let mut session = Session::open()?;
    let sink = session.sink()?;
    let others = session
        .inputs()?
        .into_iter()
        .filter(|input| input.sink == sink.index && !input.is_own())
        .map(|input| Stream {
            index: input.index,
            name: input.name,
        })
        .collect();

    // The card, and the name it has for what is connected to the output.
    let port = sink.port.clone();
    let cards = list!(
        session,
        get_card_info_list,
        |card: &libpulse_binding::context::introspect::CardInfo| {
            let name = |profile: &libpulse_binding::context::introspect::CardProfileInfo| {
                profile.name.clone().map(|name| name.into_owned())
            };
            let monitor = card
                .ports
                .iter()
                .find(|known| known.name.as_deref() == port.as_deref())
                .and_then(|port| port.proplist.get_str("device.product.name"));
            let card = Card {
                index: card.index,
                profile: card.active_profile.as_deref().and_then(name).unwrap_or_default(),
                profiles: card
                    .profiles
                    .iter()
                    .filter(|profile| profile.available)
                    .filter_map(name)
                    .collect(),
            };
            (card, monitor)
        },
    )?;
    let card = cards
        .into_iter()
        .find(|(card, _)| Some(card.index) == sink.card);
    let (card, monitor) = match card {
        Some((card, monitor)) => (Some(card), monitor),
        None => (None, None),
    };
    let receiver = sink
        .alsa_card
        .as_deref()
        .and_then(|card| receiver_formats(&read_elds(card), monitor.as_deref()));

    Ok(Output {
        sink: sink.index,
        sink_name: sink.name,
        formats: sink.formats,
        digital: sink.digital,
        card,
        others,
        receiver,
    })
}

/// What is connected to the HDMI outputs of an ALSA card. A sandbox that
/// hides it gives nothing, as a card without HDMI does.
fn read_elds(card: &str) -> Vec<super::Eld> {
    let root = "/proc/asound".to_owned();
    // `GIRENS_DEBUG_ASOUND=<folder>` stands in for a receiver that is not
    // there: with `card0/eld#0.0` in it, as the kernel writes it.
    #[cfg(debug_assertions)]
    let root = std::env::var("GIRENS_DEBUG_ASOUND").unwrap_or(root);
    let Ok(entries) = std::fs::read_dir(format!("{root}/card{card}")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("eld#"))
        .filter_map(|entry| parse_eld(&std::fs::read_to_string(entry.path()).ok()?))
        .collect()
}

/// Has a sound card use another profile. The sound server remembers it.
pub fn set_profile(card: u32, profile: &str) -> Result<(), String> {
    Session::manage()?.done("could not set the profile", |server, answer| {
        server.set_card_profile_by_index(card, profile, Some(answer))
    })
}

/// Tells a sink which formats what is connected to it decodes. The sound
/// server remembers it.
pub fn allow_formats(sink: u32, formats: &[String]) -> Result<(), String> {
    let Err(err) = save_formats(sink, formats) else {
        return Ok(());
    };
    // PipeWire refuses all of them for one the output cannot carry: then
    // what it does take is found one at a time.
    let (mut taken, mut last) = (Vec::new(), false);
    for format in formats {
        taken.push(format.clone());
        last = format == super::PCM || save_formats(sink, &taken).is_ok();
        if !last {
            taken.pop();
        }
    }
    if taken.iter().all(|format| format == super::PCM) {
        return Err(err);
    }
    if last {
        Ok(())
    } else {
        save_formats(sink, &taken)
    }
}

/// Has the sound server keep `formats` as what the sink takes.
///
/// This speaks to libpulse itself: libpulse-binding 2.30 hands this one call
/// the addresses of its own wrappers in place of the formats, and has no way
/// to make the call without it.
fn save_formats(sink: u32, formats: &[String]) -> Result<(), String> {
    use libpulse_sys as sys;
    use std::ffi::{c_void, CStr, CString};

    extern "C" fn answered(_: *mut sys::pa_context, success: i32, worked: *mut c_void) {
        // SAFETY: `worked` is the number below, which outlives the call.
        unsafe { *worked.cast::<i32>() = success };
    }

    /// One round of the main loop; `false` when it is of no use to go on.
    unsafe fn turn(mainloop: *mut sys::pa_mainloop, until: Instant) -> bool {
        Instant::now() < until
            && sys::pa_mainloop_prepare(mainloop, 50_000) >= 0
            && sys::pa_mainloop_poll(mainloop) >= 0
            && sys::pa_mainloop_dispatch(mainloop) >= 0
    }

    let names: Vec<CString> = formats
        .iter()
        .filter_map(|name| CString::new(name.as_str()).ok())
        .collect();
    let until = Instant::now() + PATIENCE;
    // SAFETY: every object is made here, used on this thread only and
    // freed below, the context before the main loop it runs on.
    unsafe {
        let mainloop = sys::pa_mainloop_new();
        let properties = sys::pa_proplist_new();
        sys::pa_proplist_sets(properties, c"media.category".as_ptr(), c"Manager".as_ptr());
        let context = sys::pa_context_new_with_proplist(
            sys::pa_mainloop_get_api(mainloop),
            c"Girens".as_ptr(),
            properties,
        );
        sys::pa_proplist_free(properties);
        let wrapped: Vec<*mut sys::pa_format_info> = names
            .iter()
            .map(|name| sys::pa_format_info_from_string(name.as_ptr()))
            .filter(|format| !format.is_null())
            .collect();

        let mut result = Err("the sound server does not answer".to_owned());
        let failure = |context| {
            let text = CStr::from_ptr(sys::pa_strerror(sys::pa_context_errno(context)));
            format!("could not set the formats: {}", text.to_string_lossy())
        };
        if sys::pa_context_connect(context, std::ptr::null(), sys::PA_CONTEXT_NOAUTOSPAWN, std::ptr::null()) >= 0 {
            let ready = loop {
                match sys::pa_context_get_state(context) {
                    sys::pa_context_state_t::Ready => break true,
                    sys::pa_context_state_t::Failed | sys::pa_context_state_t::Terminated => break false,
                    _ if !turn(mainloop, until) => break false,
                    _ => {}
                }
            };
            if ready {
                // -1 until the answer is there.
                let mut worked: i32 = -1;
                let operation = sys::pa_ext_device_restore_save_formats(
                    context,
                    sys::PA_DEVICE_TYPE_SINK,
                    sink,
                    wrapped.len() as u8,
                    wrapped.as_ptr(),
                    Some(answered),
                    std::ptr::from_mut(&mut worked).cast(),
                );
                if !operation.is_null() {
                    while worked < 0 && turn(mainloop, until) {}
                    sys::pa_operation_unref(operation);
                }
                match worked {
                    1.. => result = Ok(()),
                    0 => result = Err(failure(context)),
                    _ => {}
                }
            } else {
                result = Err(failure(context));
            }
        }
        for format in wrapped {
            sys::pa_format_info_free(format);
        }
        sys::pa_context_disconnect(context);
        sys::pa_context_unref(context);
        sys::pa_mainloop_free(mainloop);
        result
    }
}

/// Sound of other programs that is off the output, to put back.
#[derive(Debug)]
pub struct Held(());

/// Takes `streams` off the sink named `sink`, to a sink that plays nothing,
/// until [`release`].
pub fn hold(sink: &str, streams: &[u32]) -> Result<Held, String> {
    let mut session = Session::manage()?;
    // One of an earlier time would have the same name.
    session.put_back()?;
    // The sink remembers where its streams came from, for a run after one
    // that did not end well. A name that would not arrive whole is left out.
    let plain = !sink.is_empty() && sink.chars().all(|c| c.is_ascii_graphic() && !"\"'=".contains(c));
    let from = if plain {
        format!(" {HELD_FROM}={sink}")
    } else {
        String::new()
    };
    let loaded = Rc::new(RefCell::new(None));
    let answer = loaded.clone();
    let operation = session.context.introspect().load_module(
        "module-null-sink",
        &format!("sink_name={HOLD_SINK} sink_properties=device.description=Girens{from}"),
        move |index| *answer.borrow_mut() = Some(index),
    );
    session.wait(operation)?;
    let module = loaded.borrow_mut().take();
    // An index that is no index tells that it failed.
    if module.is_none_or(|index| index == u32::MAX) {
        return Err(format!("could not load the module: {}", session.context.errno()));
    }
    // The session manager has to see the new sink before a stream can be
    // sent there; told too early, it leaves the stream where it is. So the
    // streams are sent until they are seen to be there.
    let mut moved = Err("the streams did not move".to_owned());
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(200));
        let hold = session.sinks()?.into_iter().find(|sink| sink.name == HOLD_SINK);
        let Some(hold) = hold else { continue };
        let left: Vec<u32> = session
            .inputs()?
            .into_iter()
            .filter(|input| streams.contains(&input.index) && input.sink != hold.index)
            .map(|input| input.index)
            .collect();
        if left.is_empty() {
            moved = Ok(Held(()));
            break;
        }
        for stream in left {
            // It may just have ended.
            if let Err(err) = session.move_input(stream, HOLD_SINK) {
                log::info!("Stream {stream} stays where it is: {err}");
                moved = Err(err);
            }
        }
    }
    if moved.is_err() {
        // The sink is of no use.
        let _ = session.put_back();
    }
    moved
}

/// Puts back what [`hold`] took off the output.
pub fn release(_held: Held) {
    log::info!("Giving the sound output back to other programs");
    if let Err(err) = Session::manage().and_then(|mut session| session.put_back()) {
        log::warn!("Could not give the sound output back to other programs: {err}");
    }
}

/// Removes what an earlier run that did not end well left behind.
pub fn clean_up() {
    // Only looking, until there is something to remove.
    let left = Session::open().and_then(|mut session| session.hold_modules());
    match left {
        Ok(modules) if modules.is_empty() => {}
        Ok(_) => {
            log::info!("Removing a sink an earlier run left behind");
            if let Err(err) = Session::manage().and_then(|mut session| session.put_back()) {
                log::warn!("Could not remove it: {err}");
            }
        }
        Err(err) => log::debug!("Could not look for a sink left behind: {err}"),
    }
}
