//! What only Android needs, called from Kotlin over JNI (the rest of the
//! bridge goes through the generated bindings):
//!
//! - mpv decodes with the codecs of the device and plays sound through the
//!   system, for both of which FFmpeg wants the Java VM;
//! - certificates of servers are checked against the authorities Android
//!   trusts, which are in files the core has to be pointed to, and requests
//!   go through the proxy of Android, which only an application is told;
//! - the video is drawn by mpv itself on a `Surface` of the interface.
//!
//! mpv answers a question only between two steps of its own work, and a
//! decoder of the device that stalls keeps it in one step for good. What
//! the interface asks of mpv is therefore done on a thread of its own, and
//! the interface waits for it only so long (see [`ask`]).
//!
//! The Kotlin side is the object `nl.g4d.girens.core.Android`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Sender, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JObject};
use jni::refs::Global;
use jni::EnvUnowned;
use libmpv2::Mpv;

#[link(name = "avcodec")]
extern "C" {
    fn av_jni_set_java_vm(vm: *mut c_void, log_ctx: *mut c_void) -> std::ffi::c_int;
}

#[derive(Default)]
struct Video {
    mpv: Option<Arc<Mpv>>,
    /// The size of the surface, for an mpv that is made after it.
    size: Option<(i32, i32)>,
    /// What mpv draws on; kept for as long as mpv may use it.
    surface: Option<Surface>,
}

type Surface = Arc<Global<JObject<'static>>>;

/// How long the interface waits for mpv to take or leave a surface. Both
/// take a fraction of a second; past this mpv is stuck, and an interface
/// that waits on stops answering as well.
const PATIENCE: Duration = Duration::from_secs(3);

type Work = Box<dyn FnOnce() + Send>;

/// Set while mpv let the patience run out and has not answered since:
/// nobody waits for it a second time.
static STUCK: AtomicBool = AtomicBool::new(false);

/// The thread that asks mpv things for the interface, in the order they
/// were asked.
fn asker() -> &'static Sender<(Work, SyncSender<()>)> {
    static ASKER: OnceLock<Sender<(Work, SyncSender<()>)>> = OnceLock::new();
    ASKER.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel::<(Work, SyncSender<()>)>();
        let spawned = std::thread::Builder::new()
            .name("girens-surface".into())
            .spawn(move || {
                attach_core_thread();
                for (work, done) in receiver {
                    work();
                    STUCK.store(false, Ordering::Relaxed);
                    let _ = done.try_send(());
                }
            });
        if let Err(err) = spawned {
            log::warn!("No thread to ask mpv with: {err}");
        }
        sender
    })
}

/// Puts `work` in the line of what mpv is asked. The answer says when it
/// is done.
fn queue(work: impl FnOnce() + Send + 'static) -> std::sync::mpsc::Receiver<()> {
    let (done, answer) = sync_channel(1);
    let _ = asker().send((Box::new(work), done));
    answer
}

/// Waits until mpv did what was queued, but no longer than [`PATIENCE`].
fn wait(answer: std::sync::mpsc::Receiver<()>, what: &str) {
    if STUCK.load(Ordering::Relaxed) {
        return;
    }
    if answer.recv_timeout(PATIENCE).is_err() {
        STUCK.store(true, Ordering::Relaxed);
        log::error!("mpv does not answer ({what}): the interface goes on without it");
    }
}

static VIDEO: Mutex<Video> = Mutex::new(Video {
    mpv: None,
    size: None,
    surface: None,
});

/// Ties the thread of the core to the Java VM for as long as it lives. mpv
/// calls Android from whichever thread asks it something (pausing the
/// sound, for one) and keeps what it got to do so; a thread that others
/// tie and untie as they need it leaves mpv with something that is gone.
pub(crate) fn attach_core_thread() {
    let attached = jni::JavaVM::singleton()
        .and_then(|vm| vm.attach_current_thread(|_env| -> Result<(), jni::errors::Error> { Ok(()) }));
    if let Err(err) = attached {
        log::warn!("The core is not tied to the Java VM: {err}");
    }
}

/// Called when the player made mpv, which may be after the interface made
/// its surface.
pub(crate) fn mpv_created(mpv: Arc<Mpv>) {
    let answer = {
        let mut video = VIDEO.lock().unwrap_or_else(|err| err.into_inner());
        video.mpv = Some(mpv.clone());
        let (surface, size) = (video.surface.clone(), video.size);
        let mpv = mpv.clone();
        // Queued while the lock is held, so that it comes before what a
        // surface that changes right now asks.
        queue(move || {
            match &surface {
                Some(surface) => attach(&mpv, surface),
                None => set(&mpv, "vid", "no"),
            }
            if let Some((width, height)) = size {
                set(&mpv, "android-surface-size", format!("{width}x{height}").as_str());
            }
        })
    };
    wait(answer, "a new player");
    match authorities() {
        Ok(file) => set(&mpv, "tls-ca-file", file.to_string_lossy().as_ref()),
        Err(err) => log::warn!("mpv has no certificate authorities to check with: {err}"),
    }
    // `GIRENS_MPV_LOG_FILE` has mpv write down what it does.
    if let Ok(file) = std::env::var("GIRENS_MPV_LOG_FILE") {
        set(&mpv, "msg-level", "all=v");
        set(&mpv, "log-file", file.as_str());
    }
}

/// The certificate authorities Android trusts, in one file: mpv fetches
/// over HTTPS itself and takes them in no other form. The application
/// wrote that file, with the ones the user added in it; without it the
/// ones of the system are put together here, anew for every start, as an
/// update of Android can change them.
fn authorities() -> std::io::Result<std::path::PathBuf> {
    if let Some(file) = std::env::var_os("SSL_CERT_FILE") {
        return Ok(file.into());
    }
    let mut bundle = Vec::new();
    for dir in std::env::var("SSL_CERT_DIR").unwrap_or_default().split(':') {
        let Ok(files) = std::fs::read_dir(dir) else {
            continue;
        };
        for file in files.flatten() {
            if let Ok(authority) = std::fs::read(file.path()) {
                bundle.extend_from_slice(&authority);
                bundle.push(b'\n');
            }
        }
        // The second directory holds the same ones for older Androids.
        if !bundle.is_empty() {
            break;
        }
    }
    if bundle.is_empty() {
        return Err(std::io::Error::other("none were found"));
    }
    let dir = girens_core::host::cache_dir();
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("authorities.pem");
    std::fs::write(&file, bundle)?;
    Ok(file)
}

/// Tells the core which proxy Android wants requests to go through:
/// `host` and `port`, and the hosts in `except` that are reached without
/// it. No `host` is no proxy. The application says so again whenever
/// Android changes its mind, as it does from one network to the next.
#[uniffi::export]
pub fn go_through_proxy(host: Option<String>, port: u16, except: Vec<String>) {
    let proxy = host
        .filter(|host| !host.trim().is_empty() && port > 0)
        .map(|host| girens_model::net::Proxy {
            host: host.trim().to_owned(),
            port,
            except,
        });
    // Android says the same more than once.
    if !girens_model::net::go_through(proxy.clone()) {
        return;
    }
    match proxy {
        Some(proxy) => log::info!(
            "Requests go through the proxy at {}:{}, but for {} exceptions",
            proxy.host,
            proxy.port,
            proxy.except.len()
        ),
        None => log::info!("Requests go without a proxy"),
    }
}

fn set(mpv: &Mpv, name: &str, value: impl libmpv2::SetData) {
    if let Err(err) = mpv.set_property(name, value) {
        log::warn!("mpv did not take {name}: {err}");
    }
}

/// Has mpv draw the picture again a moment after the surface got another
/// size. The first picture after that still lands in a buffer of the old
/// size, and a video that is paused has no next one to put it right: it
/// stayed blown up after a small window was made large again. Moving the
/// picture by less than a pixel, and back, is what makes mpv draw.
fn redraw_later(mpv: Arc<Mpv>) {
    let spawned = std::thread::Builder::new()
        .name("girens-redraw".into())
        .spawn(move || {
            for pan in [0.000_001, 0.0] {
                std::thread::sleep(Duration::from_millis(150));
                let mpv = mpv.clone();
                queue(move || set(&mpv, "video-pan-x", pan));
            }
        });
    if let Err(err) = spawned {
        log::warn!("No thread to draw the picture again with: {err}");
    }
}

fn attach(mpv: &Mpv, surface: &Surface) {
    // mpv takes the surface as the address of a global reference to it.
    set(mpv, "wid", surface.as_raw() as i64);
    set(mpv, "force-window", "yes");
    set(mpv, "vo", "gpu");
    // Last, so that the decoder is made once, for the output it gets.
    set(mpv, "vid", "auto");
}

/// Without a surface nothing decodes the video: the sound plays on, and a
/// decoder of the device does not sit in an application nobody looks at,
/// where it was seen to stall and to take mpv with it.
fn detach(mpv: &Mpv) {
    set(mpv, "vid", "no");
    set(mpv, "vo", "null");
    set(mpv, "force-window", "no");
    set(mpv, "wid", 0i64);
}

/// `Android.init(context)`: once, before the bridge starts.
#[unsafe(no_mangle)]
pub extern "system" fn Java_nl_g4d_girens_core_Android_init<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    _context: JObject<'local>,
) {
    let _ = android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("girens"),
    );
    std::panic::set_hook(Box::new(|panic| log::error!("{panic}")));
    // The certificate authorities Android trusts, for everything that
    // checks a certificate (see `girens_model::net`). The application wrote
    // them to the file `SSL_CERT_FILE` names, the ones the user added among
    // them; when it could not, there are those of the system, where Android
    // keeps them.
    if std::env::var_os("SSL_CERT_FILE").is_none() {
        std::env::set_var(
            "SSL_CERT_DIR",
            "/apex/com.android.conscrypt/cacerts:/system/etc/security/cacerts",
        );
    }
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let vm = env.get_java_vm()?;
        // SAFETY: the VM lives as long as the process, and FFmpeg only
        // keeps the pointer.
        let code = unsafe { av_jni_set_java_vm(vm.get_raw().cast(), std::ptr::null_mut()) };
        if code < 0 {
            log::warn!("FFmpeg did not take the Java VM: error {code}");
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `Android.setSurface(surface)`: the surface to draw the video on, or
/// `null` when it is gone. To be called before the surface is destroyed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_nl_g4d_girens_core_Android_setSurface<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let surface: Option<Surface> = if surface.is_null() {
            None
        } else {
            Some(Arc::new(env.new_global_ref(surface)?))
        };
        let answer = {
            let mut video = VIDEO.lock().unwrap_or_else(|err| err.into_inner());
            let old = std::mem::replace(&mut video.surface, surface.clone());
            video.mpv.clone().map(|mpv| {
                queue(move || {
                    // First away from the old one, which mpv may not touch
                    // after this call. It is kept until mpv let go of it,
                    // however long that takes.
                    if old.is_some() {
                        detach(&mpv);
                    }
                    if let Some(surface) = &surface {
                        attach(&mpv, surface);
                    }
                    drop(old);
                })
            })
        };
        if let Some(answer) = answer {
            wait(answer, "a surface");
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `Android.setSurfaceSize(width, height)`: the size of the surface in
/// pixels, which mpv cannot ask for itself.
#[unsafe(no_mangle)]
pub extern "system" fn Java_nl_g4d_girens_core_Android_setSurfaceSize<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    width: i32,
    height: i32,
) {
    let answer = {
        let mut video = VIDEO.lock().unwrap_or_else(|err| err.into_inner());
        video.size = Some((width, height));
        video.mpv.clone().map(|mpv| {
            redraw_later(mpv.clone());
            queue(move || set(&mpv, "android-surface-size", format!("{width}x{height}").as_str()))
        })
    };
    if let Some(answer) = answer {
        wait(answer, "the size of a surface");
    }
}
