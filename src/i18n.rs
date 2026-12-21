//! Translation helpers; see [`girens_core::i18n`]. The messages are
//! translated by gettext, which [`crate::host`] hands to the core.

pub use girens_core::i18n::{gettext, gettext_f, ngettext_f};
