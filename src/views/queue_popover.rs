//! The play queue: a list of what is coming, to jump to another entry, to
//! take one out and to drag one to another place.

use adw::subclass::prelude::*;
use girens_model::model::{Item, ItemKind};
use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use crate::i18n::gettext;
use crate::player::{Event, Player};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct QueuePopover {
        pub titles: gtk::StringList,
        pub list: gtk::ListView,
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
                .set_model(Some(&gtk::NoSelection::new(Some(self.titles.clone()))));
            self.list.set_single_click_activate(true);
            self.list.add_css_class("navigation-sidebar");
            let scrolled = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .max_content_height(400)
                .width_request(340)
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
                let text = gtk::Label::builder()
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(pango::EllipsizeMode::End)
                    .build();
                let remove = gtk::Button::builder()
                    .icon_name("list-remove-symbolic")
                    .tooltip_text(gettext("Remove from the queue"))
                    .valign(gtk::Align::Center)
                    .css_classes(["flat", "circular"])
                    .build();
                let row = gtk::Box::builder().spacing(6).build();
                row.append(&text);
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
                let (Some(row), Some(title)) = (
                    list_item.child(),
                    list_item.item().and_downcast::<gtk::StringObject>(),
                ) else {
                    return;
                };
                let (Some(text), Some(remove)) = (
                    row.first_child().and_downcast::<gtk::Label>(),
                    row.last_child(),
                ) else {
                    return;
                };
                text.set_label(&title.string());
                // The entry that is playing stands out, and stays: only
                // what is waiting is taken out, of a queue the server keeps.
                let playing = list_item.position() as usize == player.queue_index();
                if playing {
                    text.add_css_class("heading");
                } else {
                    text.remove_css_class("heading");
                }
                remove.set_visible(!playing && player.server_queue().is_some());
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
        let titles: Vec<String> = player.queue_items().iter().map(label).collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let model = &self.imp().titles;
        model.splice(0, model.n_items(), &titles);
    }
}
