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
            link(item.grandparent_rating_key, item.grandparent_title.as_deref(), "artist").map(|artist| {
                let guests: Vec<_> = item
                    .guests
                    .iter()
                    .filter_map(|guest| link(Some(guest.rating_key), Some(&guest.title), "artist"))
                    .collect();
                if guests.is_empty() {
                    artist
                } else {
                    format!("{artist} feat. {}", guests.join(", "))
                }
            }),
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
        item.performers(),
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

mod tall {
    //! Holds one widget and asks for all the height there is: a sheet is
    //! as tall as what is in it wants to be.

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    /// More than any screen is tall.
    const HEIGHT: i32 = 6000;

    mod imp {
        use super::*;

        #[derive(Default)]
        pub struct Tall;

        #[glib::object_subclass]
        impl ObjectSubclass for Tall {
            const NAME: &'static str = "GirensTall";
            type Type = super::Tall;
            type ParentType = gtk::Widget;
        }

        impl ObjectImpl for Tall {
            fn dispose(&self) {
                while let Some(child) = self.obj().first_child() {
                    child.unparent();
                }
            }
        }

        impl WidgetImpl for Tall {
            fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
                let (least, natural, ..) = self
                    .obj()
                    .first_child()
                    .map_or((0, 0, -1, -1), |child| child.measure(orientation, for_size));
                if orientation == gtk::Orientation::Vertical {
                    (least, natural.max(HEIGHT), -1, -1)
                } else {
                    (least, natural, -1, -1)
                }
            }

            fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
                if let Some(child) = self.obj().first_child() {
                    child.allocate(width, height, baseline, None);
                }
            }
        }
    }

    glib::wrapper! {
        pub struct Tall(ObjectSubclass<imp::Tall>)
            @extends gtk::Widget,
            @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
    }

    impl Tall {
        pub fn new(child: &impl IsA<gtk::Widget>) -> Self {
            let tall: Self = glib::Object::new();
            child.set_parent(&tall);
            tall
        }
    }
}

/// The sheet: it fills the window, dark whatever the cover and the
/// colours of the desktop are, so that what it says can always be read.
/// `close` is called to put it away, also when a link on it leads to
/// another page.
pub fn sheet(player: &Player, controls: &MediaControls, close: impl Fn() + 'static) -> gtk::Widget {
    let close = std::rc::Rc::new(close);
    // The cover behind everything, out of focus: the colours of what plays.
    let backdrop = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .can_target(false)
        .css_classes(["now-backdrop"])
        .build();
    // The controls give the cover to an image; the pictures follow it.
    let source = gtk::Image::builder().visible(false).build();
    let cover = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["now-cover"])
        .build();
    for picture in [&backdrop, &cover] {
        source
            .bind_property("paintable", picture, "paintable")
            .sync_create()
            .build();
    }
    let frame = gtk::AspectFrame::builder()
        .ratio(1.0)
        .obey_child(false)
        .child(&cover)
        .build();
    let stage = adw::Clamp::builder()
        .maximum_size(480)
        .vexpand(true)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(24)
        .margin_end(24)
        .child(&frame)
        .build();

    // At the top: the way back, what plays and whose it is.
    let down = round_button("go-down-symbolic", &gettext("Close"));
    let title = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["title-2"])
        .build();
    // Filled by the controls, which every place that names what plays
    // shares; not shown here, where the line below has links.
    let plain = gtk::Label::builder().visible(false).build();
    let credit = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["now-credit"])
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
    let names = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    names.append(&title);
    names.append(&credit);
    let rating = adw::Bin::builder().valign(gtk::Align::Center).build();
    let top = gtk::Box::builder()
        .spacing(12)
        .margin_top(6)
        .margin_start(12)
        .margin_end(18)
        .build();
    top.append(&down);
    top.append(&names);
    top.append(&rating);

    // Where it is.
    let adjustment = gtk::Adjustment::new(0.0, 0.0, 1.0, 0.01, 0.01, 0.0);
    let elapsed = gtk::Label::builder()
        .width_chars(6)
        .css_classes(["caption", "numeric"])
        .build();
    let left = gtk::Label::builder()
        .width_chars(6)
        .css_classes(["caption", "numeric"])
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

    // The buttons: the sound at the start, playing in the middle, the
    // rest at the end.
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
    let shuffle = round_toggle("media-playlist-shuffle-symbolic", &gettext("Shuffle"));
    let previous = round_button("media-skip-backward-symbolic", &gettext("Previous"));
    let back = round_button("media-seek-backward-symbolic", &gettext("Skip backward"));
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
    let forward = round_button("media-seek-forward-symbolic", &gettext("Skip forward"));
    let next = round_button("media-skip-forward-symbolic", &gettext("Next"));
    let repeat = round_toggle("media-playlist-repeat-symbolic", &gettext("Repeat"));
    let transport = gtk::Box::builder().spacing(4).build();
    for widget in [
        shuffle.upcast_ref::<gtk::Widget>(),
        previous.upcast_ref(),
        back.upcast_ref(),
        play.upcast_ref(),
        forward.upcast_ref(),
        next.upcast_ref(),
        repeat.upcast_ref(),
    ] {
        transport.append(widget);
    }
    let speeds: Vec<String> = SPEEDS.iter().map(|speed| format!("{speed}×")).collect();
    let speeds: Vec<&str> = speeds.iter().map(String::as_str).collect();
    let speed = gtk::DropDown::from_strings(&speeds);
    speed.set_selected(2);
    speed.set_valign(gtk::Align::Center);
    speed.set_tooltip_text(Some(&gettext("Speed")));
    speed.add_css_class("flat");
    let sleep = round_button("weather-clear-night-symbolic", &gettext("Sleep Timer"));
    let stop = round_button("media-playback-stop-symbolic", &gettext("Stop"));
    let queue_toggle = round_toggle("view-list-symbolic", &gettext("Play queue"));
    let extras = gtk::Box::builder().spacing(4).build();
    for widget in [
        speed.upcast_ref::<gtk::Widget>(),
        sleep.upcast_ref(),
        stop.upcast_ref(),
        queue_toggle.upcast_ref(),
    ] {
        extras.append(widget);
    }
    // Next to each other where there is room: the sound at the start,
    // the rest at the end. In a narrow window under each other, with the
    // sound among the rest.
    let small_volume = gtk::ScaleButton::builder()
        .icons([
            "audio-volume-muted-symbolic",
            "audio-volume-high-symbolic",
            "audio-volume-low-symbolic",
            "audio-volume-medium-symbolic",
        ])
        .adjustment(&gtk::Adjustment::new(100.0, 0.0, 100.0, 5.0, 10.0, 0.0))
        .tooltip_text(gettext("Volume"))
        .valign(gtk::Align::Center)
        .visible(false)
        .css_classes(["flat", "circular"])
        .build();
    extras.prepend(&small_volume);
    extras.set_halign(gtk::Align::Center);
    transport.set_halign(gtk::Align::Center);
    let buttons = gtk::CenterBox::builder().shrink_center_last(true).build();
    buttons.set_start_widget(Some(&volume));
    buttons.set_center_widget(Some(&transport));
    buttons.set_end_widget(Some(&extras));
    let foot = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_start(18)
        .margin_end(18)
        .margin_bottom(18)
        .build();
    foot.append(&seek);
    foot.append(&buttons);
    let foot = adw::Clamp::builder().maximum_size(1100).child(&foot).build();

    // What plays and what comes after it, at the side when asked for.
    let queue = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["now-queue"])
        .build();
    let queue_heading = gtk::Label::builder()
        .label(gettext("Up next"))
        .xalign(0.0)
        .margin_start(12)
        .margin_top(12)
        .margin_bottom(6)
        .css_classes(["row-heading"])
        .build();
    let queue_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&queue)
        .build();
    let queue_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .width_request(320)
        .css_classes(["now-queue-side"])
        .build();
    queue_box.append(&queue_heading);
    queue_box.append(&queue_scroll);
    let queue_side = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideLeft)
        .halign(gtk::Align::End)
        .child(&queue_box)
        .build();
    queue_toggle
        .bind_property("active", &queue_side, "reveal-child")
        .sync_create()
        .build();

    let main = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .build();
    // The queue lies over the cover, at the side: it takes no room of its
    // own, so that it also fits a narrow window.
    let upper = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    upper.append(&top);
    upper.append(&stage);
    let upper = gtk::Overlay::builder().child(&upper).vexpand(true).build();
    upper.add_overlay(&queue_side);
    main.append(&upper);
    main.append(&foot);
    main.append(&source);
    main.append(&plain);
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    columns.append(&main);
    let page = gtk::Overlay::builder().child(&backdrop).build();
    page.add_overlay(&columns);
    // The backdrop takes the size of the rest, not the other way round.
    page.set_measure_overlay(&columns, true);
    page.set_overflow(gtk::Overflow::Hidden);
    page.add_css_class("now-playing-sheet");

    controls.add_parts(
        (&play, &play_image, &previous, &next),
        (&adjustment, &elapsed, &left),
        (&title, &plain),
        &source,
        &volume,
    );
    controls.add_volume_button(&small_volume);

    down.connect_clicked(glib::clone!(
        #[strong]
        close,
        move |_| close()
    ));
    back.connect_clicked(glib::clone!(
        #[strong]
        player,
        move |_| player.seek_by(-10)
    ));
    forward.connect_clicked(glib::clone!(
        #[strong]
        player,
        move |_| player.seek_by(30)
    ));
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
        shuffle,
        move || {
            queue.remove_all();
            let items = player.queue_items();
            let from = player.queue_index() + 1;
            for (index, item) in items.iter().enumerate().skip(from).take(UP_NEXT) {
                queue.append(&queue_row(item, index));
            }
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
    // The page arranges itself by the room it has, whatever its own
    // parts would ask for.
    let bin = adw::BreakpointBin::builder()
        .width_request(300)
        .height_request(360)
        .child(&page)
        .build();
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        640.0,
        adw::LengthUnit::Sp,
    ));
    narrow.add_setter(&buttons, "orientation", Some(&gtk::Orientation::Vertical.to_value()));
    narrow.add_setter(&volume, "visible", Some(&false.to_value()));
    narrow.add_setter(&small_volume, "visible", Some(&true.to_value()));
    narrow.add_setter(&rating, "visible", Some(&false.to_value()));
    bin.add_breakpoint(narrow);
    tall::Tall::new(&bin).upcast()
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
        let guest = girens_model::model::Guest {
            rating_key: "8".into(),
            title: "Otter".into(),
        };
        assert_eq!(
            credits(&Item { guests: vec![guest], ..track }),
            "<a href=\"artist:7\">Wolves &amp; Co</a> feat. <a href=\"artist:8\">Otter</a> · Howling"
        );
    }
}
