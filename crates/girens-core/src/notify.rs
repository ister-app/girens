//! Tells the user when something failed: a translated sentence for the
//! interface to show, the technical detail in the log.

use std::cell::RefCell;
use std::fmt::Display;
use girens_model::time::{Duration, Instant};

/// The same message is not repeated within this time, e.g. when one outage
/// makes several requests fail.
const REPEAT_AFTER: Duration = Duration::from_secs(5);

thread_local! {
    static PRESENTER: RefCell<Option<Box<dyn Fn(&str)>>> = const { RefCell::new(None) };
    static LAST: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
    static ON_FAILURE: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Hands in how the interface shows a message.
pub fn set_presenter(present: impl Fn(&str) + 'static) {
    PRESENTER.set(Some(Box::new(present)));
}

/// Registers what is called after every failure; the window uses it to check
/// whether the server is still reachable.
pub fn connect_failure(callback: impl Fn() + 'static) {
    ON_FAILURE.set(Some(Box::new(callback)));
}

/// Shows `text` (already translated) to the user.
pub fn message(text: &str) {
    let repeated = LAST.with_borrow(|last| {
        last.as_ref()
            .is_some_and(|(shown, at)| shown == text && at.elapsed() < REPEAT_AFTER)
    });
    if repeated {
        return;
    }
    PRESENTER.with_borrow(|present| {
        if let Some(present) = present {
            present(text);
        }
    });
    LAST.set(Some((text.to_owned(), Instant::now())));
}

/// Reports a failure: `text` (already translated) for the user, `detail` for
/// the log.
pub fn failure(text: &str, detail: &dyn Display) {
    log::warn!("{text}: {detail}");
    message(text);
    failed();
}

/// Tells who asked with [`connect_failure`] that something failed which the
/// interface reported itself.
pub fn failed() {
    // Taken out while it runs, so that a failure inside it cannot recurse.
    if let Some(callback) = ON_FAILURE.take() {
        callback();
        ON_FAILURE.set(Some(callback));
    }
}
