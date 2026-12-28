//! The play queue: a list of what is coming, to jump to another entry, to
//! take one out and to drag one to another place. What is dragged shows
//! where it would land: the row it is over makes room. A row is taken out
//! by its button, with Delete, or by sliding it aside on a touch screen;
//! Alt with an arrow moves it a place.

use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::player::{Event, Player};

/// How far a row is slid aside on a touch screen before it is taken out.
const SLIDE_OUT: f64 = 96.0;

/// The rows of the list, each with the list item it is the row of.
type Rows = Rc<RefCell<Vec<(glib::WeakRef<gtk::Box>, glib::WeakRef<gtk::ListItem>)>>>;

mod imp {
    use super::*;

    pub struct QueuePopover {
        pub items: gtk::gio::ListStore,
        pub list: gtk::ListView,
    }

    impl Default for QueuePopover {
        fn default() -> Self {
            Self {
                items: gtk::gio::ListStore::new::<glib::BoxedAnyObject>(),
                list: gtk::ListView::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for QueuePopover {
        const NAME: &'static str = "GirensQueuePopover";
        type Type = super::QueuePopover;
        type ParentType = gtk::Popover;
    }

    impl ObjectImpl for QueuePopover {
        fn constructed(&self) {
            self.parent_constructed();
            // A list view only creates rows for what is visible, however long
            // the queue is.
            self.list
                .set_model(Some(&gtk::NoSelection::new(Some(self.items.clone()))));
            self.list.set_single_click_activate(true);
            self.list.add_css_class("navigation-sidebar");
            let scrolled = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .max_content_height(400)
                .width_request(380)
                .child(&self.list)
                .build();
            self.obj().set_child(Some(&scrolled));
        }
    }

    impl WidgetImpl for QueuePopover {}
    impl PopoverImpl for QueuePopover {}
}

glib::wrapper! {
    pub struct QueuePopover(ObjectSubclass<imp::QueuePopover>)
        @extends gtk::Popover, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native,
                    gtk::ShortcutManager;
}

/// The line under the name: whose track it is, of which show the episode.
fn detail(item: &Item) -> String {
    match item.kind {
        ItemKind::Episode => item.grandparent_title.clone().unwrap_or_default(),
        ItemKind::Track => crate::util::detail_line([
            item.grandparent_title.clone(),
            item.parent_title.clone(),
        ]),
        _ => item.year.map(|year| year.to_string()).unwrap_or_default(),
    }
}

/// The parts of a row, as [`QueuePopover::new`] puts them in it.
struct RowParts {
    cover: gtk::Image,
    title: gtk::Label,
    detail: gtk::Label,
    length: gtk::Label,
    remove: gtk::Button,
}

fn parts(row: &gtk::Widget) -> Option<RowParts> {
    let cover = row.first_child().and_downcast::<gtk::Image>()?;
    let texts = cover.next_sibling()?;
    let title = texts.first_child().and_downcast::<gtk::Label>()?;
    let detail = title.next_sibling().and_downcast::<gtk::Label>()?;
    let length = texts.next_sibling().and_downcast::<gtk::Label>()?;
    let remove = length.next_sibling().and_downcast::<gtk::Button>()?;
    Some(RowParts {
        cover,
        title,
        detail,
        length,
        remove,
    })
}

fn label(item: &Item) -> String {
    match item.kind {
        ItemKind::Episode => match item.season_episode() {
            Some(number) => format!("{number} - {}", item.title),
            None => item.title.clone(),
        },
        _ => item.title.clone(),
    }
}

impl QueuePopover {
    pub fn new(player: &Player) -> Self {
        let popover: Self = glib::Object::new();
        let imp = popover.imp();

        // The row that is being dragged, and the rows there are with the
        // places they show, to find the one the keys are on.
        let dragged: Rc<Cell<Option<u32>>> = Rc::default();
        let rows: Rows = Rc::default();

        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(glib::clone!(
            #[strong]
            player,
            #[strong]
            dragged,
            #[strong]
            rows,
            move |_, object| {
                let Some(list_item) = object.downcast_ref::<gtk::ListItem>() else {
                    return;
                };
                let cover = gtk::Image::builder()
                    .pixel_size(40)
                    .overflow(gtk::Overflow::Hidden)
                    .css_classes(["queue-cover"])
                    .build();
                let text = gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(pango::EllipsizeMode::End)
                    .build();
                let detail = gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(pango::EllipsizeMode::End)
                    .css_classes(["caption", "dim-label"])
                    .build();
                let texts = gtk::Box::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .valign(gtk::Align::Center)
                    .hexpand(true)
                    .build();
                texts.append(&text);
                texts.append(&detail);
                let length = gtk::Label::builder()
                    .css_classes(["caption", "dim-label", "numeric"])
                    .build();
                let remove = gtk::Button::builder()
                    .icon_name("list-remove-symbolic")
                    .tooltip_text(crate::messages::remove_from_queue())
                    .valign(gtk::Align::Center)
                    .css_classes(["flat", "circular"])
                    .build();
                let row = gtk::Box::builder().spacing(10).css_classes(["queue-row"]).build();
                row.append(&cover);
                row.append(&texts);
                row.append(&length);
                row.append(&remove);
                list_item.set_child(Some(&row));

                remove.connect_clicked(glib::clone!(
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    move |_| player.remove_queued(list_item.position() as usize)
                ));

                // A row that is still to come is dragged to the place of
                // another one; the row it is over makes room where it
                // would land.
                let drag = gtk::DragSource::builder()
                    .actions(gdk::DragAction::MOVE)
                    .build();
                drag.connect_prepare(glib::clone!(
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    #[upgrade_or]
                    None,
                    move |_, _, _| {
                        let from = list_item.position();
                        (from as usize > player.queue_index())
                            .then(|| gdk::ContentProvider::for_value(&from.to_value()))
                    }
                ));
                drag.connect_drag_begin(glib::clone!(
                    #[weak]
                    row,
                    #[weak]
                    list_item,
                    #[strong]
                    dragged,
                    move |drag, _| {
                        drag.set_icon(Some(&gtk::WidgetPaintable::new(Some(&row))), 0, 0);
                        dragged.set(Some(list_item.position()));
                        row.add_css_class("dragged");
                    }
                ));
                drag.connect_drag_end(glib::clone!(
                    #[weak]
                    row,
                    #[strong]
                    dragged,
                    move |_, _, _| {
                        dragged.set(None);
                        row.remove_css_class("dragged");
                    }
                ));
                row.add_controller(drag);
                let drop = gtk::DropTarget::new(glib::Type::U32, gdk::DragAction::MOVE);
                drop.connect_enter(glib::clone!(
                    #[weak]
                    row,
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    #[strong]
                    dragged,
                    #[upgrade_or]
                    gdk::DragAction::empty(),
                    move |_, _, _| {
                        let to = list_item.position();
                        let Some(from) = dragged.get().filter(|from| *from != to) else {
                            return gdk::DragAction::empty();
                        };
                        // What plays, and what played, stays where it is.
                        if to as usize <= player.queue_index() {
                            return gdk::DragAction::empty();
                        }
                        row.add_css_class(if from < to { "drop-below" } else { "drop-above" });
                        gdk::DragAction::MOVE
                    }
                ));
                drop.connect_leave(glib::clone!(
                    #[weak]
                    row,
                    move |_| {
                        row.remove_css_class("drop-above");
                        row.remove_css_class("drop-below");
                    }
                ));
                drop.connect_drop(glib::clone!(
                    #[weak]
                    row,
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    #[upgrade_or]
                    false,
                    move |_, value, _, _| {
                        row.remove_css_class("drop-above");
                        row.remove_css_class("drop-below");
                        let Ok(from) = value.get::<u32>() else {
                            return false;
                        };
                        let to = list_item.position();
                        if from == to || to as usize <= player.queue_index() {
                            return false;
                        }
                        player.move_queued(from as usize, to as usize);
                        true
                    }
                ));
                row.add_controller(drop);

                // On a touch screen a row is slid aside to take it out.
                let slide = gtk::GestureDrag::builder().touch_only(true).build();
                slide.connect_drag_update(glib::clone!(
                    #[weak]
                    row,
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    move |slide, across, down| {
                        if list_item.position() as usize == player.queue_index() {
                            return;
                        }
                        if !row.has_css_class("sliding") {
                            // Up or down is the list being rolled.
                            if across.abs() < 16.0 || across.abs() < down.abs() * 1.5 {
                                return;
                            }
                            slide.set_state(gtk::EventSequenceState::Claimed);
                            row.add_css_class("sliding");
                        }
                        let width = f64::from(row.width().max(1));
                        row.set_opacity((1.0 - across.abs() / width).clamp(0.15, 1.0));
                        row.set_margin_start(across.max(0.0) as i32);
                        row.set_margin_end((-across).max(0.0) as i32);
                    }
                ));
                slide.connect_drag_end(glib::clone!(
                    #[weak]
                    row,
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    move |_, across, _| {
                        let slid = row.has_css_class("sliding");
                        row.remove_css_class("sliding");
                        row.set_opacity(1.0);
                        row.set_margin_start(0);
                        row.set_margin_end(0);
                        if slid && across.abs() >= SLIDE_OUT {
                            player.remove_queued(list_item.position() as usize);
                        }
                    }
                ));
                row.add_controller(slide);
                rows.borrow_mut().retain(|(known, _)| known.upgrade().is_some());
                rows.borrow_mut().push((row.downgrade(), list_item.downgrade()));
            }
        ));
        factory.connect_bind(glib::clone!(
            #[strong]
            player,
            move |_, object| {
                let Some(list_item) = object.downcast_ref::<gtk::ListItem>() else {
                    return;
                };
                let (Some(row), Some(entry)) = (
                    list_item.child(),
                    list_item.item().and_downcast::<glib::BoxedAnyObject>(),
                ) else {
                    return;
                };
                let Some(parts) = parts(&row) else {
                    return;
                };
                let item = entry.borrow::<Item>();
                parts.title.set_label(&label(&item));
                let detail = detail(&item);
                parts.detail.set_label(&detail);
                parts.detail.set_visible(!detail.is_empty());
                parts.length.set_label(
                    &item
                        .duration
                        .filter(|duration| *duration > 0)
                        .map(crate::util::format_duration)
                        .unwrap_or_default(),
                );
                // The entry that is playing stands out, and stays: only
                // what is waiting is taken out, of a queue the server keeps.
                let playing = list_item.position() as usize == player.queue_index();
                if playing {
                    parts.title.add_css_class("now-playing");
                } else {
                    parts.title.remove_css_class("now-playing");
                }
                parts.remove.set_visible(!playing);

                parts.cover.set_paintable(gdk::Paintable::NONE);
                parts.cover.set_icon_name(Some("folder-music-symbolic"));
                let (Some(thumb), Some(server)) = (
                    item.cover().map(str::to_owned),
                    crate::session::Session::current().server(),
                ) else {
                    return;
                };
                // The cache is keyed by the item whose image it is.
                let key = match item.kind {
                    ItemKind::Episode => item.grandparent_rating_key.unwrap_or(item.rating_key),
                    ItemKind::Track => item.parent_rating_key.unwrap_or(item.rating_key),
                    _ => item.rating_key,
                };
                let shown = item.rating_key;
                let cover = parts.cover.downgrade();
                let list_item = list_item.downgrade();
                glib::spawn_future_local(async move {
                    let texture = crate::images::cover(&server, key, &thumb, (80, 80)).await;
                    // The row may show something else by now.
                    let still = list_item
                        .upgrade()
                        .and_then(|list_item| list_item.item())
                        .and_downcast::<glib::BoxedAnyObject>()
                        .is_some_and(|entry| entry.borrow::<Item>().rating_key == shown);
                    if let (true, Some(cover), Some(texture)) = (still, cover.upgrade(), texture) {
                        cover.set_paintable(Some(&texture));
                    }
                });
            }
        ));
        imp.list.set_factory(Some(&factory));

        imp.list.connect_activate(glib::clone!(
            #[weak]
            popover,
            #[strong]
            player,
            move |_, position| {
                player.play_index(position as usize);
                popover.popdown();
            }
        ));

        // With the keys: Delete takes the row out that they are on, Alt
        // with an arrow moves it a place among what is still to come.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = list)]
            imp.list,
            #[strong]
            player,
            #[strong]
            rows,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let on = list.focus_child().and_then(|holder| holder.first_child());
                let at = rows.borrow().iter().find_map(|(row, list_item)| {
                    (row.upgrade().map(|row| row.upcast::<gtk::Widget>()) == on)
                        .then(|| list_item.upgrade().map(|list_item| list_item.position()))
                        .flatten()
                });
                let Some(at) = at.map(|at| at as usize) else {
                    return glib::Propagation::Proceed;
                };
                let (current, last) = (player.queue_index(), player.queue_items().len().saturating_sub(1));
                let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
                let to = match key {
                    gdk::Key::Delete | gdk::Key::KP_Delete if at != current => {
                        player.remove_queued(at);
                        at.min(last.saturating_sub(1))
                    }
                    gdk::Key::Up | gdk::Key::KP_Up if alt && at > current + 1 => {
                        player.move_queued(at, at - 1);
                        at - 1
                    }
                    gdk::Key::Down | gdk::Key::KP_Down if alt && at > current && at < last => {
                        player.move_queued(at, at + 1);
                        at + 1
                    }
                    _ => return glib::Propagation::Proceed,
                };
                // The keys stay on the row, where it now is.
                list.scroll_to(to as u32, gtk::ListScrollFlags::FOCUS, None);
                glib::Propagation::Stop
            }
        ));
        imp.list.add_controller(keys);
        #[cfg(debug_assertions)]
        KNOWN.with(|known| known.borrow_mut().push(popover.downgrade()));

        // The list is only filled when it is about to be looked at.
        popover.connect_show(glib::clone!(
            #[strong]
            player,
            move |popover| popover.fill(&player)
        ));
        player.connect(glib::clone!(
            #[weak]
            popover,
            #[strong]
            player,
            move |event| {
                if matches!(event, Event::QueueChanged | Event::Started { .. })
                    && popover.is_visible()
                {
                    popover.fill(&player);
                }
            }
        ));
        popover
    }

    fn fill(&self, player: &Player) {
        let items: Vec<glib::BoxedAnyObject> = player
            .queue_items()
            .into_iter()
            .map(glib::BoxedAnyObject::new)
            .collect();
        let model = &self.imp().items;
        model.splice(0, model.n_items(), &items);
    }
}

#[cfg(debug_assertions)]
thread_local! {
    static KNOWN: RefCell<Vec<glib::WeakRef<QueuePopover>>> = const { RefCell::new(Vec::new()) };
}

/// A step of `GIRENS_DEBUG_PLAYER`: `queuelist` opens the queue that can be
/// seen, `queuelist <n>` also has its n-th row make room as under something
/// that is dragged there. With `GIRENS_DEBUG_POPOVER=<file>` a picture of
/// it is put in that file, as a popover is not part of a picture of the
/// window.
#[cfg(debug_assertions)]
pub fn debug(room: Option<usize>) {
    let popover = KNOWN.with(|known| {
        known
            .borrow()
            .iter()
            .filter_map(|popover| popover.upgrade())
            .find(|popover| popover.parent().is_some_and(|button| button.is_mapped()))
    });
    let Some(popover) = popover else {
        return;
    };
    popover.popup();
    glib::timeout_add_local_once(std::time::Duration::from_secs(2), move || {
        let mut holder = popover.imp().list.first_child();
        for _ in 0..room.unwrap_or(0) {
            holder = holder.and_then(|holder| holder.next_sibling());
        }
        if let (Some(_), Some(row)) = (room, holder.and_then(|holder| holder.first_child())) {
            row.add_css_class("drop-above");
        }
        let Ok(path) = std::env::var("GIRENS_DEBUG_POPOVER") else {
            return;
        };
        glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || {
            let snapshot = gtk::Snapshot::new();
            gtk::WidgetPaintable::new(Some(&popover)).snapshot(
                &snapshot,
                popover.width().into(),
                popover.height().into(),
            );
            let texture = snapshot
                .to_node()
                .and_then(|node| Some(popover.native()?.renderer()?.render_texture(&node, None)));
            if let Some(texture) = texture {
                let _ = texture.save_to_png(&path);
            }
        });
    });
}
