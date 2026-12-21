//! What only Android needs, called from Kotlin over JNI (the rest of the
//! bridge goes through the generated bindings):
//!
//! - mpv decodes with the codecs of the device and plays sound through the
//!   system, for both of which FFmpeg wants the Java VM;
//! - certificates of servers are checked against the authorities Android
//!   trusts, which are in files the core has to be pointed to;
//! - the video is drawn by mpv itself on a `Surface` of the interface.
//!
//! The Kotlin side is the object `nl.g4d.girens.core.Android`.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};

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
    surface: Option<Global<JObject<'static>>>,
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
    let mut video = VIDEO.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(surface) = &video.surface {
        attach(&mpv, surface);
    }
    if let Some((width, height)) = video.size {
        set(&mpv, "android-surface-size", format!("{width}x{height}").as_str());
    }
    match authorities() {
        Ok(file) => set(&mpv, "tls-ca-file", file.to_string_lossy().as_ref()),
        Err(err) => log::warn!("mpv has no certificate authorities to check with: {err}"),
    }
    // `GIRENS_MPV_LOG_FILE` has mpv write down what it does.
    if let Ok(file) = std::env::var("GIRENS_MPV_LOG_FILE") {
        set(&mpv, "msg-level", "all=v");
        set(&mpv, "log-file", file.as_str());
    }
    video.mpv = Some(mpv);
}

/// The certificate authorities Android trusts, in one file: mpv fetches
/// over HTTPS itself and takes them in no other form. Written anew for
/// every start, as an update of Android can change them.
fn authorities() -> std::io::Result<std::path::PathBuf> {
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

fn set(mpv: &Mpv, name: &str, value: impl libmpv2::SetData) {
    if let Err(err) = mpv.set_property(name, value) {
        log::warn!("mpv did not take {name}: {err}");
    }
}

fn attach(mpv: &Mpv, surface: &Global<JObject<'static>>) {
    // mpv takes the surface as the address of a global reference to it.
    set(mpv, "wid", surface.as_raw() as i64);
    set(mpv, "force-window", "yes");
    set(mpv, "vo", "gpu");
}

fn detach(mpv: &Mpv) {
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
    // Where Android keeps the certificate authorities it trusts, for
    // everything that checks a certificate (see `girens_model::net`).
    std::env::set_var(
        "SSL_CERT_DIR",
        "/apex/com.android.conscrypt/cacerts:/system/etc/security/cacerts",
    );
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
        let surface = if surface.is_null() {
            None
        } else {
            Some(env.new_global_ref(surface)?)
        };
        let mut video = VIDEO.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(mpv) = &video.mpv {
            // First away from the old one, which mpv may not touch after
            // this call.
            if video.surface.is_some() {
                detach(mpv);
            }
            if let Some(surface) = &surface {
                attach(mpv, surface);
            }
        }
        video.surface = surface;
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
    let mut video = VIDEO.lock().unwrap_or_else(|err| err.into_inner());
    video.size = Some((width, height));
    if let Some(mpv) = &video.mpv {
        set(mpv, "android-surface-size", format!("{width}x{height}").as_str());
    }
}
