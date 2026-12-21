//! Small helpers shared by the views.

use girens_model::model::Item;
use gtk::glib;

use crate::i18n::{gettext, gettext_f};

pub use girens_core::util::*;

/// `02 Jan 2020` (in the user's language) for a `2020-01-02` date.
pub fn format_date(iso_date: &str) -> Option<String> {
    let mut parts = iso_date.splitn(3, '-').map(str::parse::<i32>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    let date = glib::DateTime::from_local(year, month, day, 0, 0, 0.0).ok()?;
    date.format("%d %b %Y").ok().map(Into::into)
}

/// The name of a season in the language of the user, where the server
/// names it by its number in English.
pub fn season_name(season: &Item) -> String {
    match season.index {
        Some(0) if season.title == "Specials" => gettext("Specials"),
        Some(number) if season.title == format!("Season {number}") => {
            gettext_f("Season {}", &[&number.to_string()])
        }
        _ => season.title.clone(),
    }
}
