//! The play queue: a list of what is coming, to jump to another entry, to
//! take one out and to drag one to another place.

use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use crate::player::{Event, Player};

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

        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(glib::clone!(
            #[strong]
            player,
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
                let row = gtk::Box::builder().spacing(10).build();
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

                // A row is dragged to the place of another one.
                let drag = gtk::DragSource::builder()
                    .actions(gdk::DragAction::MOVE)
                    .build();
                drag.connect_prepare(glib::clone!(
                    #[weak]
                    list_item,
                    #[upgrade_or]
                    None,
                    move |_, _, _| {
                        Some(gdk::ContentProvider::for_value(
                            &list_item.position().to_value(),
                        ))
                    }
                ));
                drag.connect_drag_begin(glib::clone!(
                    #[weak]
                    row,
                    move |drag, _| {
                        drag.set_icon(Some(&gtk::WidgetPaintable::new(Some(&row))), 0, 0);
                    }
                ));
                row.add_controller(drag);
                let drop = gtk::DropTarget::new(glib::Type::U32, gdk::DragAction::MOVE);
                drop.connect_drop(glib::clone!(
                    #[weak]
                    list_item,
                    #[strong]
                    player,
                    #[upgrade_or]
                    false,
                    move |_, value, _, _| {
                        let Ok(from) = value.get::<u32>() else {
                            return false;
                        };
                        let to = list_item.position();
                        if from == to {
                            return false;
                        }
                        player.move_queued(from as usize, to as usize);
                        true
                    }
                ));
                row.add_controller(drop);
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
                parts
                    .remove
                    .set_visible(!playing && player.server_queue().is_some());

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
