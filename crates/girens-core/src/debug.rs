//! Development aids, only compiled into debug builds.

/// With `GIRENS_DEBUG_TIMING=1`, prints how long after process start `what`
/// happened. Call [`mark_start`] first thing in `main`.
pub fn mark(what: &str) {
    if std::env::var_os("GIRENS_DEBUG_TIMING").is_some() {
        eprintln!("timing: {what} after {} ms", start().elapsed().as_millis());
    }
}

pub fn mark_start() {
    start();
}

fn start() -> &'static girens_model::time::Instant {
    static START: std::sync::OnceLock<girens_model::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(girens_model::time::Instant::now)
}
