//! Tells the user when something failed: a translated sentence in a toast
//! at the bottom of the window, the technical detail in the terminal.

use std::cell::RefCell;
use std::fmt::Display;

pub use girens_core::notify::{connect_failure, failure, message};

thread_local! {
    static OVERLAY: RefCell<Option<adw::ToastOverlay>> = const { RefCell::new(None) };
}

/// Sets where toasts are shown.
pub fn set_overlay(overlay: &adw::ToastOverlay) {
    OVERLAY.set(Some(overlay.clone()));
    let overlay = overlay.clone();
    girens_core::notify::set_presenter(move |text| {
        // Long enough to read a sentence.
        let toast = adw::Toast::new(text);
        toast.set_timeout(8);
        overlay.add_toast(toast);
    });
}

/// Like [`failure`], with a button that calls `retry`.
pub fn failure_with_retry(text: &str, detail: &dyn Display, retry: impl Fn() + 'static) {
    log::warn!("{text}: {detail}");
    OVERLAY.with_borrow(|overlay| {
        if let Some(overlay) = overlay {
            let toast = adw::Toast::new(text);
            toast.set_timeout(8);
            toast.set_button_label(Some(&crate::i18n::gettext("Retry")));
            toast.connect_button_clicked(move |_| retry());
            overlay.add_toast(toast);
        }
    });
    girens_core::notify::failed();
}
