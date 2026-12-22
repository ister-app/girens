//! What plays, large: the sheet that the music bar opens into. The cover,
//! whose it is with links to the album and the artist, the stars, where it
//! is, the buttons, and what comes after it.

use adw::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::{glib, pango};

use super::MediaControls;
use crate::i18n::gettext;
use crate::player::{Event, Player};

/// How many of the items that wait are listed.
const UP_NEXT: usize = 50;
/// The speeds to choose from, 1.0 being the normal one.
const SPEEDS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

fn round_button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .build()
}

fn round_toggle(icon: &str, tooltip: &str) -> gtk::ToggleButton {
    gtk::ToggleButton::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .build()
}

/// Whose track it is and what it is on, each a link to its page.
fn credits(item: &Item) -> String {
    let link = |key: Option<girens_model::ItemId>, title: Option<&str>, kind: &str| {
        let title = title.filter(|title| !title.is_empty())?;
        Some(match key {
            Some(key) => format!(
                "<a href=\"{kind}:{}\">{}</a>",
                glib::markup_escape_text(key.as_str()),
                glib::markup_escape_text(title)
            ),
            None => glib::markup_escape_text(title).to_string(),
        })
    };
    let parts = match item.kind {
        ItemKind::Track => vec![
            link(item.grandparent_rating_key, item.grandparent_title.as_deref(), "artist"),
            link(item.parent_rating_key, item.parent_title.as_deref(), "album"),
        ],
        ItemKind::Episode => vec![
            link(item.grandparent_rating_key, item.grandparent_title.as_deref(), "show"),
            link(item.parent_rating_key, item.parent_title.as_deref(), "show"),
        ],
        _ => vec![item.year.map(|year| year.to_string())],
    };
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// A line of what waits in the queue.
fn queue_row(item: &Item, index: usize) -> gtk::ListBoxRow {
    let title = gtk::Label::builder()
        .label(&item.title)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .build();
    let detail = crate::util::detail_line([
        item.grandparent_title.clone(),
        item.parent_title.clone(),
    ]);
    let texts = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    texts.append(&title);
    if !detail.is_empty() {
        texts.append(
            &gtk::Label::builder()
                .label(detail)
                .xalign(0.0)
                .ellipsize(pango::EllipsizeMode::End)
                .css_classes(["caption", "dim-label"])
                .build(),
        );
    }
    let length = gtk::Label::builder()
        .label(
            item.duration
                .filter(|duration| *duration > 0)
                .map(crate::util::format_duration)
                .unwrap_or_default(),
        )
        .css_classes(["caption", "dim-label", "numeric"])
        .build();
    let content = gtk::Box::builder()
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();
    content.append(&texts);
    content.append(&length);
    let row = gtk::ListBoxRow::builder().child(&content).build();
    // The place in the queue, for when the row is chosen.
    row.set_widget_name(&index.to_string());
    row
}

/// The sheet. `close` is called when a link on it leads to another page.
pub fn sheet(player: &Player, controls: &MediaControls, close: impl Fn() + 'static) -> gtk::Widget {
    let close = std::rc::Rc::new(close);
    // The cover behind everything, out of focus: the colours of what plays.
    let backdrop = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_target(false)
        .css_classes(["now-backdrop"])
        .build();
    let cover = gtk::Image::builder()
        .pixel_size(280)
        .overflow(gtk::Overflow::Hidden)
        .halign(gtk::Align::Center)
        .css_classes(["album-cover", "hero-cover"])
        .build();
    cover
        .bind_property("paintable", &backdrop, "paintable")
        .sync_create()
        .build();
    let title = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(pango::EllipsizeMode::End)
        .justify(gtk::Justification::Center)
        .css_classes(["title-1"])
        .build();
    // Filled by the controls, which every place that names what plays
    // shares; not shown here, where the line below has links.
    let plain = gtk::Label::builder().visible(false).build();
    let credit = gtk::Label::builder()
        .wrap(true)
        .justify(gtk::Justification::Center)
        .css_classes(["tile-subtitle", "dim-label"])
        .build();
    credit.connect_activate_link(glib::clone!(
        #[strong]
        close,
        move |label, address| {
            if let Some((kind, key)) = address.split_once(':') {
                let action = match kind {
                    "artist" => "win.show-artist-by-id",
                    "album" => "win.show-album-by-id",
                    _ => "win.show-show-by-id",
                };
                close();
                let _ = label.activate_action(action, Some(&key.to_variant()));
            }
            glib::Propagation::Stop
        }
    ));
    let rating = adw::Bin::builder().halign(gtk::Align::Center).build();

    // Where it is.
    let adjustment = gtk::Adjustment::new(0.0, 0.0, 1.0, 0.01, 0.01, 0.0);
    let elapsed = gtk::Label::builder()
        .width_chars(6)
        .css_classes(["caption", "numeric", "dim-label"])
        .build();
    let left = gtk::Label::builder()
        .width_chars(6)
        .css_classes(["caption", "numeric", "dim-label"])
        .build();
    let scale = gtk::Scale::builder()
        .adjustment(&adjustment)
        .hexpand(true)
        .draw_value(false)
        .build();
    let seek = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    seek.append(&elapsed);
    seek.append(&scale);
    seek.append(&left);

    // The buttons.
    let shuffle = round_toggle("media-playlist-shuffle-symbolic", &gettext("Shuffle"));
    let previous = round_button("media-skip-backward-symbolic", &gettext("Previous"));
    let play_image = gtk::Image::builder()
        .icon_name("media-playback-start-symbolic")
        .pixel_size(24)
        .build();
    let play = gtk::Button::builder()
        .child(&play_image)
        .tooltip_text(gettext("Play"))
        .valign(gtk::Align::Center)
        .css_classes(["circular", "suggested-action", "now-play"])
        .build();
    let next = round_button("media-skip-forward-symbolic", &gettext("Next"));
    let repeat = round_toggle("media-playlist-repeat-symbolic", &gettext("Repeat"));
    let transport = gtk::Box::builder()
        .spacing(12)
        .halign(gtk::Align::Center)
        .build();
    for widget in [
        shuffle.upcast_ref::<gtk::Widget>(),
        previous.upcast_ref(),
        play.upcast_ref(),
        next.upcast_ref(),
        repeat.upcast_ref(),
    ] {
        transport.append(widget);
    }

    // The sound, the speed, the timer and the way out.
    let volume = gtk::ScaleButton::builder()
        .icons([
            "audio-volume-muted-symbolic",
            "audio-volume-high-symbolic",
            "audio-volume-low-symbolic",
            "audio-volume-medium-symbolic",
        ])
        .adjustment(&gtk::Adjustment::new(100.0, 0.0, 100.0, 5.0, 10.0, 0.0))
        .tooltip_text(gettext("Volume"))
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .build();
    let speeds: Vec<String> = SPEEDS.iter().map(|speed| format!("{speed}×")).collect();
    let speeds: Vec<&str> = speeds.iter().map(String::as_str).collect();
    let speed = gtk::DropDown::from_strings(&speeds);
    speed.set_selected(2);
    speed.set_valign(gtk::Align::Center);
    speed.set_tooltip_text(Some(&gettext("Speed")));
    speed.add_css_class("flat");
    let sleep = round_button("weather-clear-night-symbolic", &gettext("Sleep Timer"));
    let stop = round_button("media-playback-stop-symbolic", &gettext("Stop"));
    let extras = gtk::Box::builder()
        .spacing(12)
        .halign(gtk::Align::Center)
        .build();
    for widget in [
        volume.upcast_ref::<gtk::Widget>(),
        speed.upcast_ref(),
        sleep.upcast_ref(),
        stop.upcast_ref(),
    ] {
        extras.append(widget);
    }

    // What comes after it.
    let next_heading = gtk::Label::builder()
        .label(gettext("Up next"))
        .xalign(0.0)
        .margin_top(18)
        .css_classes(["row-heading"])
        .build();
    let queue = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();

    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(28)
        .margin_bottom(28)
        .margin_start(18)
        .margin_end(18)
        .build();
    for widget in [
        cover.upcast_ref::<gtk::Widget>(),
        title.upcast_ref(),
        credit.upcast_ref(),
        rating.upcast_ref(),
        seek.upcast_ref(),
        transport.upcast_ref(),
        extras.upcast_ref(),
        next_heading.upcast_ref(),
        queue.upcast_ref(),
    ] {
        column.append(widget);
    }
    title.set_margin_top(14);
    let clamp = adw::Clamp::builder()
        .maximum_size(560)
        .child(&column)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&clamp)
        .build();
    let page = gtk::Overlay::builder().child(&backdrop).build();
    page.add_overlay(&scrolled);
    // The backdrop takes the size of the rest, not the other way round.
    page.set_measure_overlay(&scrolled, true);
    page.add_css_class("now-playing-sheet");

    controls.add_parts(
        (&play, &play_image, &previous, &next),
        (&adjustment, &elapsed, &left),
        (&title, &plain),
        &cover,
        &volume,
    );

    shuffle.connect_toggled(glib::clone!(
        #[strong]
        player,
        move |button| {
            if player.is_shuffled() != button.is_active() {
                player.set_shuffle(button.is_active());
            }
        }
    ));
    repeat.connect_toggled(glib::clone!(
        #[strong]
        player,
        move |button| player.set_repeat(button.is_active())
    ));
    speed.connect_selected_notify(glib::clone!(
        #[strong]
        player,
        move |choice| {
            if let Some(speed) = SPEEDS.get(choice.selected() as usize) {
                if (player.speed() - speed).abs() > 0.001 {
                    player.set_speed(*speed);
                }
            }
        }
    ));
    sleep.connect_clicked(super::sleep::present);
    stop.connect_clicked(glib::clone!(
        #[strong]
        player,
        #[strong]
        close,
        move |_| {
            close();
            player.stop();
        }
    ));
    queue.connect_row_activated(glib::clone!(
        #[strong]
        player,
        move |_, row| {
            if let Ok(index) = row.widget_name().parse::<usize>() {
                player.play_index(index);
            }
        }
    ));

    let show_queue = glib::clone!(
        #[strong]
        player,
        #[weak]
        queue,
        #[weak]
        next_heading,
        #[weak]
        shuffle,
        move || {
            queue.remove_all();
            let items = player.queue_items();
            let from = player.queue_index() + 1;
            for (index, item) in items.iter().enumerate().skip(from).take(UP_NEXT) {
                queue.append(&queue_row(item, index));
            }
            let any = items.len() > from;
            queue.set_visible(any);
            next_heading.set_visible(any);
            if shuffle.is_active() != player.is_shuffled() {
                shuffle.set_active(player.is_shuffled());
            }
        }
    );
    player.connect(glib::clone!(
        #[weak]
        credit,
        #[weak]
        rating,
        #[weak]
        repeat,
        #[weak]
        speed,
        move |event| match event {
            Event::Started { item, video: false } => {
                credit.set_markup(&credits(item));
                rating.set_child(Some(&super::extras::stars(item.rating_key, item.user_rating)));
                show_queue();
            }
            Event::QueueChanged => show_queue(),
            Event::RepeatChanged(on) => {
                if repeat.is_active() != *on {
                    repeat.set_active(*on);
                }
            }
            Event::SpeedChanged(now) => {
                let at = SPEEDS.iter().position(|speed| (speed - now).abs() < 0.001);
                if let Some(at) = at.filter(|at| *at as u32 != speed.selected()) {
                    speed.set_selected(at as u32);
                }
            }
            _ => {}
        }
    ));
    page.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_links_to_its_artist_and_its_album() {
        let track = Item {
            kind: ItemKind::Track,
            grandparent_title: Some("Wolves & Co".into()),
            grandparent_rating_key: Some("7".into()),
            parent_title: Some("Howling".into()),
            ..Item::default()
        };
        assert_eq!(
            credits(&track),
            "<a href=\"artist:7\">Wolves &amp; Co</a> · Howling"
        );
    }
}
