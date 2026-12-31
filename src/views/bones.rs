//! The places of what is being asked for, in the shape and the size of
//! what comes. The style sheet lets them breathe, unless the user asked
//! for less motion.

use super::cover_box::Shape;
use super::list::List;
use super::row_list::RowWidget;
use gtk::prelude::*;

/// An empty block of so many pixels.
pub fn block(width: i32, height: i32) -> gtk::Box {
    gtk::Box::builder()
        .css_classes(["bone"])
        .width_request(width)
        .height_request(height)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .build()
}

/// A name with something under it. Not all names are equally long.
fn words(number: i32) -> gtk::Box {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    words.append(&block(130 + number * 53 % 110, 12));
    words.append(&block(80 + number * 31 % 60, 10));
    words
}

/// The places of `count` rows of a boxed list, with a picture as large as
/// `picture` before each.
pub fn rows(count: i32, picture: Option<i32>) -> gtk::Widget {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .valign(gtk::Align::Start)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(12)
        .margin_end(12)
        .build();
    for number in 0..count {
        let line = gtk::Box::builder()
            .spacing(12)
            .height_request(if picture.is_some_and(|side| side > 40) { 66 } else { 54 })
            .margin_start(12)
            .margin_end(12)
            .build();
        if let Some(side) = picture {
            line.append(&block(side, side));
        }
        line.append(&words(number));
        let row = gtk::ListBoxRow::builder()
            .child(&line)
            .activatable(false)
            .focusable(false)
            .build();
        list.append(&row);
    }
    held(&adw::Clamp::builder().maximum_size(600).child(&list).build())
}

/// The places of `count` tiles in a grid, with pictures of this size and
/// the two lines of text of a tile when `named`.
pub fn tiles(count: i32, (width, height): (i32, i32), named: bool) -> gtk::Widget {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .valign(gtk::Align::Start)
        .halign(gtk::Align::Start)
        .min_children_per_line(2)
        .max_children_per_line(12)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(6)
        .margin_end(6)
        .build();
    for number in 0..count {
        let tile = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        tile.append(&block(width, height));
        if named {
            tile.append(&block(width / 2 + number * 23 % (width / 3), 12));
            tile.append(&block(width / 3, 10));
        }
        let child = gtk::FlowBoxChild::builder().child(&tile).focusable(false).build();
        flow.append(&child);
    }
    held(&flow)
}

/// The places of `count` headings with a row of tiles under each.
pub fn shelves(count: i32, shape: Shape, cover_width: i32) -> gtk::Widget {
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    for number in 0..count {
        let heading = block(120 + number * 53 % 70, 16);
        heading.set_margin_top(22);
        heading.set_margin_bottom(14);
        heading.set_margin_start(18);
        page.append(&heading);
        let list: List = gtk::glib::Object::new();
        list.set_margin_start(6);
        list.set_cover_width(cover_width);
        list.set_placeholders(12, shape);
        page.append(&list);
    }
    held(&page)
}

/// The place of a series of comics: its cover with words beside it, over
/// its volumes with covers of `size`.
pub fn series(size: (i32, i32)) -> gtk::Widget {
    let head = gtk::Box::builder()
        .spacing(18)
        .margin_top(24)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .build();
    head.append(&block(150, 225));
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .valign(gtk::Align::Center)
        .build();
    for (width, height) in [(240, 24), (110, 12), (380, 12), (340, 12)] {
        words.append(&block(width, height));
    }
    head.append(&words);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&head);
    page.append(&tiles(12, size, true));
    page.upcast()
}

/// The row that keeps the place of an episode, as `ShowViewItem` has it.
pub fn episode_row(number: i32) -> RowWidget {
    let row = gtk::Box::builder()
        .spacing(14)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(4)
        .margin_end(4)
        .build();
    row.append(&block(176, 99));
    row.append(&words(number));
    RowWidget::inert(&row)
}

/// Shows as much of `content` as fits: there is nothing to scroll to, to
/// press or to read out.
fn held(content: &impl IsA<gtk::Widget>) -> gtk::Widget {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::External)
        .vexpand(true)
        .can_target(false)
        .can_focus(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .child(content)
        .build()
        .upcast()
}
