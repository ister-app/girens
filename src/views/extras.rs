//! Parts that several pages of an item share: the stars to rate it with
//! and the row of who is in it.

use girens_model::model::CastMember;
use girens_model::ItemId;
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::i18n::ngettext_f;
use crate::session::Session;
use crate::{images, runtime};

/// Shows `stars` of the five as given.
fn show_stars(row: &gtk::Box, stars: u8) {
    let mut star = row.first_child();
    let mut index = 0;
    while let Some(widget) = star {
        index += 1;
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            button.set_icon_name(if index <= stars {
                "starred-symbolic"
            } else {
                "non-starred-symbolic"
            });
        }
        star = widget.next_sibling();
    }
}

/// Five stars to rate the item `key` with, showing `rating` (of 10). The
/// star that says what it has takes the rating away again.
pub fn stars(key: ItemId, rating: Option<f32>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("rating-stars");
    let given = std::rc::Rc::new(std::cell::Cell::new(
        (rating.unwrap_or(0.0) / 2.0).round().clamp(0.0, 5.0) as u8,
    ));
    for star in 1..=5u8 {
        let button = gtk::Button::builder()
            .icon_name("non-starred-symbolic")
            .css_classes(["flat", "circular"])
            .tooltip_text(ngettext_f("{} star", "{} stars", u32::from(star)))
            .build();
        button.connect_clicked(glib::clone!(
            #[weak]
            row,
            #[strong]
            given,
            move |_| {
                let stars = if given.get() == star { 0 } else { star };
                given.set(stars);
                show_stars(&row, stars);
                let Some(server) = Session::current().server() else {
                    return;
                };
                glib::spawn_future_local(async move {
                    let rated =
                        runtime::run(async move { server.rate(key, f32::from(stars) * 2.0).await })
                            .await;
                    if let Err(err) = rated {
                        crate::notify::failure(&crate::messages::could_not_save_rating(), &err);
                    }
                });
            }
        ));
        row.append(&button);
    }
    show_stars(&row, given.get());
    row
}

/// Someone of the cast: their picture, their name and who they play.
/// Leads to their page: that of an artist, with what else they are in.
fn person(member: &CastMember) -> gtk::Widget {
    let avatar = adw::Avatar::new(96, Some(&member.name), true);
    let name = gtk::Label::builder()
        .label(&member.name)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(12)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    content.append(&avatar);
    content.append(&name);
    if let Some(role) = member.role.as_deref().filter(|role| !role.is_empty()) {
        let role = gtk::Label::builder()
            .label(role)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(12)
            .css_classes(["caption", "dim-label"])
            .build();
        content.append(&role);
    }
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["flat", "cover-tile"])
        .valign(gtk::Align::Start)
        .width_request(124)
        .build();
    if let Some(server) = Session::current().server() {
        let page = server.person_page(member);
        button.set_action_name(Some("win.show-artist-by-id"));
        button.set_action_target_value(Some(&page.rating_key.as_str().to_variant()));
    }
    if let (Some(thumb), Some(server)) = (member.thumb.clone(), Session::current().server()) {
        let key = ItemId::new(&member.id);
        glib::spawn_future_local(glib::clone!(
            #[weak]
            avatar,
            async move {
                if let Some(texture) = images::cover(&server, key, &thumb, (192, 192)).await {
                    avatar.set_custom_image(Some(texture.upcast_ref::<gdk::Paintable>()));
                }
            }
        ));
    }
    button.upcast()
}

/// Puts who is in something in `row`, next to each other.
pub fn fill_cast(row: &gtk::Box, cast: &[CastMember]) {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    for member in cast {
        row.append(&person(member));
    }
}
