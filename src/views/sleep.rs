//! The sleep timer: pauses what plays after a while or after a number of
//! items. It can start by itself when something begins to play at night.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::config;
use crate::i18n::{gettext, gettext_f, ngettext_f};
use crate::player::{Event, Player};

/// The lengths to choose from, in minutes.
const MINUTES: [u32; 5] = [15, 30, 45, 60, 90];
/// The numbers of items to choose from; one is "the end of this one".
const ITEMS: [u32; 3] = [1, 2, 3];

enum Running {
    Off,
    /// Until this moment on the monotonic clock, in microseconds.
    Until(i64, glib::SourceId),
    /// Until this many items ended, the one that plays included.
    Items(u32),
}

thread_local! {
    static RUNNING: RefCell<Running> = const { RefCell::new(Running::Off) };
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
}

/// Whether `now` lies from `from` up to `until`, all minutes of the day;
/// `until` may be past midnight.
fn within(now: i32, from: i32, until: i32) -> bool {
    if from == until {
        false
    } else if from < until {
        (from..until).contains(&now)
    } else {
        now >= from || now < until
    }
}

/// Has the timer follow this player.
pub fn start(player: &Player) {
    PLAYER.with(|kept| kept.replace(Some(player.clone())));
    player.connect(|event| match event {
        Event::Started { .. } => started(),
        Event::Stopped => {
            // Counting items ends with the queue; the clock goes on.
            let counting = RUNNING.with(|running| matches!(*running.borrow(), Running::Items(_)));
            if counting {
                off();
            }
        }
        _ => {}
    });
}

fn pause() {
    if let Some(player) = PLAYER.with(|kept| kept.borrow().clone()) {
        player.pause();
    }
    crate::notify::message(&gettext("The sleep timer paused playback"));
}

/// Something began to play.
fn started() {
    enum Next {
        Nothing,
        Pause,
        Auto,
    }
    let next = RUNNING.with(|running| {
        let mut running = running.borrow_mut();
        match &mut *running {
            Running::Items(left) if *left <= 1 => {
                *running = Running::Off;
                Next::Pause
            }
            Running::Items(left) => {
                *left -= 1;
                Next::Nothing
            }
            Running::Until(..) => Next::Nothing,
            Running::Off => Next::Auto,
        }
    });
    match next {
        Next::Pause => pause(),
        Next::Nothing => {}
        Next::Auto => {
            let settings = gio::Settings::new(config::APP_ID);
            if !settings.boolean("sleep-auto") {
                return;
            }
            let Ok(now) = glib::DateTime::now_local() else {
                return;
            };
            let minute = now.hour() * 60 + now.minute();
            if !within(minute, settings.int("sleep-from"), settings.int("sleep-until")) {
                return;
            }
            let items = settings.int("sleep-items").max(0) as u32;
            if items > 0 {
                set_items(items);
            } else {
                set_minutes(settings.int("sleep-minutes").max(1) as u32);
            }
            if let Some(left) = left() {
                crate::notify::message(&gettext_f("Sleep timer started: {}", &[&left]));
            }
        }
    }
}

pub fn off() {
    let was = RUNNING.with(|running| running.replace(Running::Off));
    if let Running::Until(_, source) = was {
        source.remove();
    }
}

pub fn set_minutes(minutes: u32) {
    set_seconds(minutes * 60);
}

/// The timer by the second, which only a test asks for.
pub fn set_seconds(seconds: u32) {
    off();
    let source = glib::timeout_add_seconds_local_once(seconds, || {
        // The source is over; it is not to be taken away again.
        RUNNING.with(|running| running.replace(Running::Off));
        pause();
    });
    let until = glib::monotonic_time() + i64::from(seconds) * 1_000_000;
    RUNNING.with(|running| running.replace(Running::Until(until, source)));
}

pub fn set_items(items: u32) {
    off();
    RUNNING.with(|running| running.replace(Running::Items(items.max(1))));
}

/// What an amount of items is called.
fn items_name(items: u32) -> String {
    if items <= 1 {
        gettext("At the end of this item")
    } else {
        ngettext_f(
            "After {} item",
            "After {} items",
            items,
    )
    }
}

fn minutes_name(minutes: u32) -> String {
    ngettext_f(
        "{} minute",
        "{} minutes",
        minutes,
    )
}

/// When playback pauses, in words; nothing while the timer is off.
pub fn left() -> Option<String> {
    RUNNING.with(|running| match &*running.borrow() {
        Running::Off => None,
        Running::Until(until, _) => {
            let seconds = ((*until - glib::monotonic_time()) / 1_000_000).max(0);
            let minutes = ((seconds + 59) / 60).max(1) as u32;
            Some(gettext_f(
                "playback pauses in {}",
                &[&minutes_name(minutes)],
            ))
        }
        Running::Items(1) => Some(gettext("playback pauses at the end of this item")),
        Running::Items(left) => Some(ngettext_f(
            "playback pauses after {} item",
            "playback pauses after {} items",
            *left,
    )),
    })
}

/// What the row in the main menu says under its name.
pub fn summary() -> String {
    match left() {
        Some(left) => {
            // A sentence of its own here.
            let mut letters = left.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => left,
            }
        }
        None => gettext("Off"),
    }
}

/// The dialog to start the timer or to turn it off.
pub fn present(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::Dialog::builder()
        .title(gettext("Sleep Timer"))
        .content_width(380)
        .build();
    let page = adw::PreferencesPage::new();
    let now = adw::PreferencesGroup::builder()
        .description(match left() {
            Some(_) => summary(),
            None => gettext("Pauses playback by itself, after a while or after what plays."),
        })
        .build();
    let choice = |title: String, run: Box<dyn Fn()>| {
        let row = adw::ActionRow::builder()
            .title(title)
            .activatable(true)
            .build();
        row.connect_activated(glib::clone!(
            #[weak]
            dialog,
            move |_| {
                run();
                dialog.close();
                if let Some(left) = left() {
                    crate::notify::message(&gettext_f("Sleep timer started: {}", &[&left]));
                }
            }
        ));
        row
    };
    if left().is_some() {
        let stop = choice(gettext("Turn Off"), Box::new(off));
        stop.add_css_class("error");
        now.add(&stop);
    }
    let clock = adw::PreferencesGroup::builder()
        .title(gettext("After a While"))
        .build();
    for minutes in MINUTES {
        clock.add(&choice(
            minutes_name(minutes),
            Box::new(move || set_minutes(minutes)),
        ));
    }
    let counted = adw::PreferencesGroup::builder()
        .title(gettext("After What Plays"))
        .build();
    for items in ITEMS {
        counted.add(&choice(items_name(items), Box::new(move || set_items(items))));
    }
    page.add(&now);
    page.add(&clock);
    page.add(&counted);
    let view = adw::ToolbarView::builder().content(&page).build();
    view.add_top_bar(&adw::HeaderBar::new());
    dialog.set_child(Some(&view));
    dialog.present(Some(parent));
}

/// A row to set a time of the day, kept as minutes in `key`.
fn time_row(settings: &gio::Settings, title: String, key: &'static str) -> adw::ActionRow {
    let stored = settings.int(key).clamp(0, 24 * 60 - 1);
    let spin = |value: i32, most: f64| {
        let spin = gtk::SpinButton::with_range(0.0, most, 1.0);
        spin.set_orientation(gtk::Orientation::Vertical);
        spin.set_wrap(true);
        spin.set_numeric(true);
        spin.set_width_chars(2);
        spin.set_valign(gtk::Align::Center);
        spin.set_value(f64::from(value));
        // Two digits, as a clock shows them.
        spin.connect_output(|spin| {
            spin.set_text(&format!("{:02}", spin.value_as_int()));
            glib::Propagation::Stop
        });
        spin
    };
    let hours = spin(stored / 60, 23.0);
    let minutes = spin(stored % 60, 59.0);
    hours.set_tooltip_text(Some(&gettext("Hours")));
    minutes.set_tooltip_text(Some(&gettext("Minutes")));
    let save = glib::clone!(
        #[strong]
        settings,
        #[weak]
        hours,
        #[weak]
        minutes,
        move || {
            let value = hours.value_as_int() * 60 + minutes.value_as_int();
            if let Err(err) = settings.set_int(key, value) {
                log::warn!("Could not save {key}: {err}");
            }
        }
    );
    hours.connect_value_changed({
        let save = save.clone();
        move |_| save()
    });
    minutes.connect_value_changed(move |_| save());
    let row = adw::ActionRow::builder().title(title).build();
    let times = gtk::Box::builder()
        .spacing(6)
        // A clock reads the same way in every language.
        .build();
    times.set_direction(gtk::TextDirection::Ltr);
    times.append(&hours);
    times.append(&gtk::Label::new(Some(":")));
    times.append(&minutes);
    row.add_suffix(&times);
    row
}

/// The group of the preferences about the timer starting by itself.
pub fn preferences_group() -> adw::PreferencesGroup {
    let settings = gio::Settings::new(config::APP_ID);
    let group = adw::PreferencesGroup::builder()
        .title(gettext("Sleep Timer"))
        .description(gettext(
            "The sleep timer pauses playback by itself. It is started from the main menu, or by itself at night.",
        ))
        .build();
    let auto = adw::SwitchRow::builder()
        .title(gettext("Start by itself"))
        .subtitle(gettext("When playback begins between these times."))
        .build();
    settings.bind("sleep-auto", &auto, "active").build();
    let from = time_row(&settings, gettext("From"), "sleep-from");
    let until = time_row(&settings, gettext("Until"), "sleep-until");

    // Minutes first, then the counts of items.
    let names: Vec<String> = MINUTES
        .iter()
        .map(|minutes| minutes_name(*minutes))
        .chain(ITEMS.iter().map(|items| items_name(*items)))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let then = adw::ComboRow::builder()
        .title(gettext("Then pause after"))
        .model(&gtk::StringList::new(&names))
        .build();
    let items = settings.int("sleep-items").max(0) as u32;
    let selected = if items > 0 {
        ITEMS.iter().position(|one| *one == items).map(|at| at + MINUTES.len())
    } else {
        let minutes = settings.int("sleep-minutes").max(0) as u32;
        MINUTES.iter().position(|one| *one == minutes)
    };
    then.set_selected(selected.unwrap_or(1) as u32);
    then.connect_selected_notify(glib::clone!(
        #[strong]
        settings,
        move |row| {
            let at = row.selected() as usize;
            let saved = match MINUTES.get(at) {
                Some(minutes) => settings
                    .set_int("sleep-items", 0)
                    .and_then(|()| settings.set_int("sleep-minutes", *minutes as i32)),
                None => settings.set_int(
                    "sleep-items",
                    ITEMS.get(at - MINUTES.len()).copied().unwrap_or(1) as i32,
                ),
            };
            if let Err(err) = saved {
                log::warn!("Could not save the sleep timer: {err}");
            }
        }
    ));
    for row in [from.upcast_ref::<gtk::Widget>(), until.upcast_ref(), then.upcast_ref()] {
        auto.bind_property("active", row, "sensitive")
            .sync_create()
            .build();
    }
    group.add(&auto);
    group.add(&from);
    group.add(&until);
    group.add(&then);
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_night_may_run_past_midnight() {
        // From 22:00 until 06:00.
        assert!(within(23 * 60, 22 * 60, 6 * 60));
        assert!(within(60, 22 * 60, 6 * 60));
        assert!(!within(12 * 60, 22 * 60, 6 * 60));
        assert!(!within(6 * 60, 22 * 60, 6 * 60));
        // Within one day.
        assert!(within(14 * 60, 13 * 60, 15 * 60));
        assert!(!within(16 * 60, 13 * 60, 15 * 60));
        // The same time twice is no time at all.
        assert!(!within(100, 100, 100));
    }
}
