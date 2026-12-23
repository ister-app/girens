//! Making a dynamic playlist: one that holds whatever fits its rules at
//! the moment it is looked at. The server keeps the rules; see
//! [`Feature::SmartPlaylists`].

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use girens_model::model::{ItemKind, LibrarySection, SmartPlaylist, SmartRule};
use girens_model::ItemId;
use gtk::glib;

use crate::backend::Feature;
use crate::i18n::gettext;
use crate::runtime;
use crate::session::Session;

/// What a rule compares: decides how it can be compared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    Text,
    Number,
    Date,
    Flag,
}

/// What a rule can look at in a library that holds `kind`, by the name
/// the server knows it by.
fn fields(kind: ItemKind) -> Vec<(&'static str, String, Sort)> {
    let mut fields = vec![("TITLE", gettext("Title"), Sort::Text)];
    if kind == ItemKind::Artist {
        fields.push(("ARTIST_NAME", gettext("Artist"), Sort::Text));
        fields.push(("ALBUM_NAME", gettext("Album"), Sort::Text));
    }
    fields.push(("GENRE", gettext("Genre"), Sort::Text));
    fields.push(("RELEASE_YEAR", gettext("Year"), Sort::Number));
    fields.push(("RATING", gettext("My rating (1 to 10)"), Sort::Number));
    if kind == ItemKind::Artist {
        fields.push(("PLAY_COUNT", gettext("Times played"), Sort::Number));
        fields.push(("LAST_PLAYED_AT", gettext("Last played"), Sort::Date));
    } else {
        fields.push(("WATCHED", gettext("Watched"), Sort::Flag));
    }
    fields.push(("DATE_ADDED", gettext("Added"), Sort::Date));
    fields
}

/// How something of `sort` can be compared: the server's name, ours, and
/// the value that goes with it when the user does not give one.
fn operators(sort: Sort) -> Vec<(&'static str, String, Option<&'static str>)> {
    match sort {
        Sort::Text => vec![
            ("CONTAINS", gettext("contains"), None),
            ("NOT_CONTAINS", gettext("does not contain"), None),
            ("EQUALS", gettext("is"), None),
            ("NOT_EQUALS", gettext("is not"), None),
        ],
        Sort::Number => vec![
            ("EQUALS", gettext("is"), None),
            ("GREATER_THAN", gettext("is more than"), None),
            ("LESS_THAN", gettext("is less than"), None),
        ],
        Sort::Date => vec![
            ("IN_LAST_DAYS", gettext("in the last days"), None),
            ("AFTER", gettext("after (year-month-day)"), None),
            ("BEFORE", gettext("before (year-month-day)"), None),
        ],
        Sort::Flag => vec![
            ("EQUALS", gettext("yes"), Some("true")),
            ("EQUALS", gettext("no"), Some("false")),
        ],
    }
}

/// The orders a playlist can be in, as a library is sorted.
fn orders() -> Vec<(&'static str, String)> {
    vec![
        ("titleSort:asc", gettext("By name")),
        ("titleSort:desc", gettext("By name, last first")),
        ("addedAt:desc", gettext("Newest first")),
        ("addedAt:asc", gettext("Oldest first")),
        ("year:desc", gettext("By year, newest first")),
        ("year:asc", gettext("By year, oldest first")),
    ]
}

fn names<T>(list: &[T], name: impl Fn(&T) -> &str) -> gtk::StringList {
    let names: Vec<&str> = list.iter().map(name).collect();
    gtk::StringList::new(&names)
}

/// A rule as the user is setting it.
struct Row {
    widget: gtk::Box,
    field: gtk::DropDown,
    operator: gtk::DropDown,
    value: gtk::Entry,
}

impl Row {
    fn sort(&self, kind: ItemKind) -> Sort {
        fields(kind)
            .get(self.field.selected() as usize)
            .map_or(Sort::Text, |(_, _, sort)| *sort)
    }

    /// The rule, or `None` while it lacks what it compares with.
    fn rule(&self, kind: ItemKind) -> Option<SmartRule> {
        let fields = fields(kind);
        let (field, _, sort) = fields.get(self.field.selected() as usize)?;
        let operators = operators(*sort);
        let (operator, _, fixed) = operators.get(self.operator.selected() as usize)?;
        let typed = self.value.text().trim().to_owned();
        let value = match fixed {
            Some(fixed) => (*fixed).to_owned(),
            None if typed.is_empty() => return None,
            None => typed,
        };
        Some(SmartRule {
            field: (*field).to_owned(),
            operator: (*operator).to_owned(),
            value: Some(value),
        })
    }
}

struct Form {
    dialog: glib::WeakRef<adw::Dialog>,
    name: adw::EntryRow,
    library: adw::ComboRow,
    any: adw::ComboRow,
    limit: adw::SpinRow,
    order: adw::ComboRow,
    rules: gtk::Box,
    rows: RefCell<Vec<Rc<Row>>>,
    create: gtk::Button,
    sections: Vec<LibrarySection>,
    /// The playlist that is being changed, rather than a new one made.
    editing: Option<ItemId>,
    /// Only shows what fits, without making a playlist of it.
    filter: bool,
    /// What a view shows, of the kinds in [`Form::view`].
    holds: adw::ComboRow,
    /// Set when a view is made or changed rather than a playlist: what
    /// the server knows it by, empty for a new one, and the kinds a view
    /// of its library can show.
    view: Option<(String, Vec<ItemKind>)>,
}

impl Form {
    fn kind(&self) -> ItemKind {
        self.sections
            .get(self.library.selected() as usize)
            .map_or(ItemKind::Movie, |section| section.kind)
    }

    /// What the user asks for, or `None` while something is missing.
    fn wanted(&self) -> Option<SmartPlaylist> {
        let name = self.name.text().trim().to_owned();
        let section = self.sections.get(self.library.selected() as usize)?;
        let kind = self.kind();
        let rules: Option<Vec<SmartRule>> =
            self.rows.borrow().iter().map(|row| row.rule(kind)).collect();
        let rules = rules.filter(|rules| !rules.is_empty())?;
        // What is only shown needs no name.
        if name.is_empty() && !self.filter {
            return None;
        }
        let limit = self.limit.value() as u32;
        Some(SmartPlaylist {
            name,
            section: section.key,
            any: self.any.selected() == 1,
            rules,
            limit: (limit > 0).then_some(limit),
            sort: orders()
                .get(self.order.selected() as usize)
                .map(|(sort, _)| (*sort).to_owned()),
        })
    }

    /// The view the user asks for, or `None` while something is missing.
    fn wanted_view(&self) -> Option<girens_ister::views::View> {
        let (id, kinds) = self.view.as_ref()?;
        let wanted = self.wanted()?;
        Some(girens_ister::views::View {
            id: id.clone(),
            name: wanted.name,
            holds: *kinds.get(self.holds.selected() as usize)?,
            section: Some(wanted.section),
            any: wanted.any,
            rules: wanted.rules,
            limit: wanted.limit,
            sort: wanted.sort,
            plain: true,
        })
    }

    /// Keeps the view on the server and shows it.
    fn keep_view(self: &Rc<Self>) {
        let (Some(wanted), Some(server)) = (self.wanted_view(), super::ister::server()) else {
            return;
        };
        self.create.set_sensitive(false);
        let form = self.clone();
        let failed = gettext("Could not keep the view");
        glib::spawn_future_local(async move {
            let kept = runtime::run(async move {
                if wanted.id.is_empty() {
                    server.create_view(&wanted).await
                } else {
                    server.update_view(&wanted).await
                }
            })
            .await;
            match kept {
                Ok(view) => {
                    let Some(dialog) = form.dialog.upgrade() else {
                        return;
                    };
                    let parent = dialog.parent();
                    dialog.close();
                    if let (Some(parent), Ok(told)) = (parent, serde_json::to_string(&(&view.id, &view.name))) {
                        let _ = parent.activate_action("win.view-kept", Some(&told.to_variant()));
                    }
                }
                Err(err) => {
                    crate::notify::failure(&failed, &err);
                    form.check();
                }
            }
        });
    }

    fn check(&self) {
        self.create.set_sensitive(self.wanted().is_some());
    }

    /// Fits the ways to compare of `row` to what it looks at.
    fn fit(&self, row: &Row) {
        let operators = operators(row.sort(self.kind()));
        row.operator
            .set_model(Some(&names(&operators, |(_, name, _)| name.as_str())));
        row.operator.set_selected(0);
        row.value.set_visible(operators.iter().all(|(_, _, fixed)| fixed.is_none()));
    }

    /// Sets a row to an existing rule. Says whether the rule is one that
    /// can be set here.
    fn fill(&self, row: &Row, rule: &SmartRule) -> bool {
        let fields = fields(self.kind());
        let Some(field) = fields.iter().position(|(name, _, _)| *name == rule.field) else {
            return false;
        };
        row.field.set_selected(field as u32);
        self.fit(row);
        let value = rule.value.as_deref().unwrap_or_default();
        let operators = operators(fields[field].2);
        let Some(operator) = operators.iter().position(|(name, _, fixed)| {
            *name == rule.operator && fixed.is_none_or(|fixed| fixed == value)
        }) else {
            return false;
        };
        row.operator.set_selected(operator as u32);
        row.value.set_text(value);
        true
    }

    fn add_row(self: &Rc<Self>) {
        let field = gtk::DropDown::builder().valign(gtk::Align::Center).build();
        field.set_model(Some(&names(&fields(self.kind()), |(_, name, _)| name.as_str())));
        let operator = gtk::DropDown::builder().valign(gtk::Align::Center).build();
        let value = gtk::Entry::builder()
            .hexpand(true)
            .valign(gtk::Align::Center)
            .width_chars(8)
            .build();
        let remove = gtk::Button::builder()
            .icon_name("list-remove-symbolic")
            .tooltip_text(gettext("Remove this rule"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular"])
            .build();
        // Under each other where there is no room for them side by side.
        let widget = gtk::Box::builder().spacing(6).build();
        let wrap = adw::WrapBox::builder()
            .child_spacing(6)
            .line_spacing(6)
            .hexpand(true)
            .build();
        wrap.append(&field);
        wrap.append(&operator);
        wrap.append(&value);
        widget.append(&wrap);
        widget.append(&remove);
        let row = Rc::new(Row {
            widget,
            field,
            operator,
            value,
        });
        self.fit(&row);
        row.field.connect_selected_notify({
            let (form, row) = (Rc::downgrade(self), Rc::downgrade(&row));
            move |_| {
                if let (Some(form), Some(row)) = (form.upgrade(), row.upgrade()) {
                    form.fit(&row);
                    form.check();
                }
            }
        });
        row.operator.connect_selected_notify({
            let form = Rc::downgrade(self);
            move |_| {
                if let Some(form) = form.upgrade() {
                    form.check();
                }
            }
        });
        row.value.connect_changed({
            let form = Rc::downgrade(self);
            move |_| {
                if let Some(form) = form.upgrade() {
                    form.check();
                }
            }
        });
        remove.connect_clicked({
            let (form, row) = (Rc::downgrade(self), Rc::downgrade(&row));
            move |_| {
                if let (Some(form), Some(row)) = (form.upgrade(), row.upgrade()) {
                    form.rules.remove(&row.widget);
                    form.rows.borrow_mut().retain(|other| !Rc::ptr_eq(other, &row));
                    form.check();
                }
            }
        });
        self.rules.append(&row.widget);
        self.rows.borrow_mut().push(row);
        self.check();
    }

    /// Another library holds other things: the rules start over.
    fn start_over(self: &Rc<Self>) {
        for row in self.rows.take() {
            self.rules.remove(&row.widget);
        }
        self.add_row();
    }

    fn make(self: &Rc<Self>) {
        if self.view.is_some() {
            return self.keep_view();
        }
        let (Some(wanted), Some(server)) = (self.wanted(), Session::current().server()) else {
            return;
        };
        if self.filter {
            let Some(dialog) = self.dialog.upgrade() else {
                return;
            };
            let parent = dialog.parent();
            dialog.close();
            if let (Some(parent), Ok(rules)) = (parent, serde_json::to_string(&wanted)) {
                let _ = parent.activate_action("win.show-filtered", Some(&rules.to_variant()));
            }
            return;
        }
        self.create.set_sensitive(false);
        let form = self.clone();
        let editing = self.editing;
        glib::spawn_future_local(async move {
            let made = runtime::run(async move {
                match editing {
                    Some(playlist) => server
                        .update_smart_playlist(playlist, &wanted)
                        .await
                        .map(|()| playlist),
                    None => server.create_smart_playlist(&wanted).await,
                }
            })
            .await;
            match made {
                Ok(playlist) => {
                    let Some(dialog) = form.dialog.upgrade() else {
                        return;
                    };
                    let parent = dialog.parent();
                    dialog.close();
                    if let Some(parent) = parent {
                        let _ = parent.activate_action("win.playlists-changed", None);
                        // One that was changed is on its page already,
                        // which shows it anew.
                        let action = if editing.is_some() {
                            "win.playlist-changed-by-id"
                        } else {
                            "win.show-playlist-by-id"
                        };
                        let _ = parent
                            .activate_action(action, Some(&playlist.as_str().to_variant()));
                    }
                }
                Err(err) => {
                    let what = if editing.is_some() {
                        gettext("Could not change the playlist")
                    } else {
                        gettext("Could not make the playlist")
                    };
                    crate::notify::failure(&what, &err);
                    form.check();
                }
            }
        });
    }
}

/// Whether the server in use keeps playlists that are made by rules.
pub fn offered() -> bool {
    Session::current()
        .server()
        .is_some_and(|server| server.supports(Feature::SmartPlaylists))
}

/// Asks what the playlist is to hold, of the libraries in `sections` that
/// can have one, and makes it.
pub fn present(parent: &impl IsA<gtk::Widget>, sections: &[LibrarySection]) {
    present_for(parent, sections, Mode::New);
}

/// Asks by which rules to show what is in the library `section`.
pub fn present_filter(parent: &impl IsA<gtk::Widget>, sections: &[LibrarySection], section: ItemId) {
    present_for(parent, sections, Mode::Filter(section));
}

/// Asks for the name of a playlist that holds what fits `rules`, which
/// can still be changed.
pub fn present_saving(parent: &impl IsA<gtk::Widget>, sections: &[LibrarySection], rules: SmartPlaylist) {
    present_for(parent, sections, Mode::Save(rules));
}

/// What the dialog is for.
enum Mode {
    /// Making a playlist.
    New,
    /// Changing the playlist with this id.
    Edit(ItemId, SmartPlaylist),
    /// Showing what in this library fits.
    Filter(ItemId),
    /// Making a playlist of rules that are there already.
    Save(SmartPlaylist),
    /// Making a view, or with an id changing the one that has it.
    View(girens_ister::views::View),
}

/// Asks for the rules of a view of a library, to make it or to change
/// it. `view` says the library; its id is empty for a new one.
pub fn present_view(parent: &impl IsA<gtk::Widget>, sections: &[LibrarySection], view: girens_ister::views::View) {
    present_for(parent, sections, Mode::View(view));
}

/// What the items of a kind are called together.
fn kind_label(kind: ItemKind) -> String {
    match kind {
        ItemKind::Artist => gettext("Artists"),
        ItemKind::Album => gettext("Albums"),
        ItemKind::Track => gettext("Tracks"),
        ItemKind::Episode => gettext("Episodes"),
        ItemKind::Movie => gettext("Movies"),
        _ => gettext("Shows"),
    }
}

/// Shows the rules of the playlist `playlist` to change them, or tells
/// that they cannot be changed here.
pub fn present_existing(parent: &impl IsA<gtk::Widget>, sections: Vec<LibrarySection>, playlist: ItemId) {
    let Some(server) = Session::current().server() else {
        return;
    };
    let parent = parent.as_ref().downgrade();
    glib::spawn_future_local(async move {
        let known = runtime::run(async move { server.smart_playlist(playlist).await }).await;
        let Some(parent) = parent.upgrade() else {
            return;
        };
        match known {
            Ok(Some(rules)) => present_for(&parent, &sections, Mode::Edit(playlist, rules)),
            Ok(None) => crate::notify::message(&gettext(
                "The rules of this playlist can only be changed on the page of the server",
            )),
            Err(err) => crate::notify::failure(&gettext("Could not read the playlist"), &err),
        }
    });
}

fn present_for(
    parent: &impl IsA<gtk::Widget>,
    sections: &[LibrarySection],
    mode: Mode,
) {
    let filter = matches!(mode, Mode::Filter(_));
    // A view shows one of the kinds its library has.
    let kept = match &mode {
        Mode::View(view) => view.section.map(|section| {
            let kinds = girens_ister::views::kinds_of(section);
            let shown = kinds.iter().position(|kind| *kind == view.holds).unwrap_or(0);
            (view.id.clone(), kinds, shown)
        }),
        _ => None,
    };
    if matches!(mode, Mode::View(_)) && kept.is_none() {
        return;
    }
    let (editing, existing) = match mode {
        Mode::View(view) => (
            None,
            view.section.map(|section| SmartPlaylist {
                name: view.name,
                section,
                any: view.any,
                rules: view.rules,
                limit: view.limit,
                // A library names its orders a little differently.
                sort: view.sort.map(|sort| sort.replace("originallyAvailableAt", "year")),
            }),
        ),
        Mode::New => (None, None),
        Mode::Edit(playlist, rules) => (Some(playlist), Some(rules)),
        Mode::Save(rules) => (None, Some(rules)),
        // The library is all that is known of what to show.
        Mode::Filter(section) => (
            None,
            Some(SmartPlaylist {
                name: String::new(),
                section,
                any: false,
                rules: Vec::new(),
                limit: None,
                sort: None,
            }),
        ),
    };
    let sections: Vec<LibrarySection> = sections
        .iter()
        .filter(|section| {
            matches!(section.kind, ItemKind::Movie | ItemKind::Show | ItemKind::Artist)
                // Books and podcasts come as libraries of music too.
                && ["movie-", "show-", "artist-"]
                    .iter()
                    .any(|prefix| section.key.as_str().starts_with(prefix))
        })
        .cloned()
        .collect();
    if sections.is_empty() {
        crate::notify::message(&gettext("There is no library to make a playlist of"));
        return;
    }

    let name = adw::EntryRow::builder().title(gettext("Name")).build();
    let library = adw::ComboRow::builder()
        .title(gettext("Library"))
        .model(&names(&sections, |section| section.title.as_str()))
        .build();
    let holds = adw::ComboRow::builder()
        .title(gettext("What It Shows"))
        .visible(kept.is_some())
        .build();
    if let Some((_, kinds, shown)) = &kept {
        let labels: Vec<String> = kinds.iter().map(|kind| kind_label(*kind)).collect();
        holds.set_model(Some(&names(&labels, |label| label.as_str())));
        holds.set_selected(*shown as u32);
    }
    let changing = kept.as_ref().is_some_and(|(id, ..)| !id.is_empty());
    let general = adw::PreferencesGroup::new();
    general.add(&name);
    general.add(&library);
    general.add(&holds);

    let any = adw::ComboRow::builder()
        .title(gettext("Holds what fits"))
        .model(&gtk::StringList::new(&[
            &gettext("All of the rules"),
            &gettext("Any of the rules"),
        ]))
        .build();
    let rules = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(12)
        .margin_end(6)
        .build();
    let rules_row = adw::PreferencesRow::builder()
        .activatable(false)
        .child(&rules)
        .build();
    let add = adw::ButtonRow::builder()
        .title(gettext("Add a Rule"))
        .start_icon_name("list-add-symbolic")
        .build();
    let ruled = adw::PreferencesGroup::builder().title(gettext("Rules")).build();
    ruled.add(&any);
    ruled.add(&rules_row);
    ruled.add(&add);

    let limit = adw::SpinRow::builder()
        .title(gettext("At most"))
        .subtitle(gettext("How many it holds; 0 for all that fits"))
        .adjustment(&gtk::Adjustment::new(0.0, 0.0, 1000.0, 5.0, 25.0, 0.0))
        .build();
    let order = adw::ComboRow::builder()
        .title(gettext("Order"))
        .model(&names(&orders(), |(_, name)| name.as_str()))
        .build();
    let shape = adw::PreferencesGroup::new();
    shape.add(&limit);
    shape.add(&order);

    let page = adw::PreferencesPage::new();
    page.add(&general);
    page.add(&ruled);
    page.add(&shape);

    let cancel = gtk::Button::with_label(&gettext("Cancel"));
    let create = gtk::Button::builder()
        .label(if filter {
            gettext("Show")
        } else if editing.is_some() || kept.is_some() {
            gettext("Save")
        } else {
            gettext("Create")
        })
        .css_classes(["suggested-action"])
        .build();
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    header.pack_start(&cancel);
    header.pack_end(&create);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    let dialog = adw::Dialog::builder()
        .title(if changing {
            gettext("Edit View")
        } else if kept.is_some() {
            gettext("New View")
        } else if filter {
            gettext("Filter")
        } else if editing.is_some() {
            gettext("Edit Dynamic Playlist")
        } else {
            gettext("New Dynamic Playlist")
        })
        .content_width(520)
        .content_height(620)
        .child(&view)
        .build();

    let form = Rc::new(Form {
        dialog: dialog.downgrade(),
        name,
        library,
        any,
        limit,
        order,
        rules,
        rows: RefCell::new(Vec::new()),
        create,
        sections,
        editing,
        filter,
        holds,
        view: kept.map(|(id, kinds, _)| (id, kinds)),
    });
    form.name.set_visible(!filter);
    match &existing {
        Some(known) => {
            form.name.set_text(&known.name);
            // The library of a playlist is not changed afterwards.
            let library = form
                .sections
                .iter()
                .position(|section| section.key == known.section);
            form.library.set_selected(library.unwrap_or(0) as u32);
            form.library.set_sensitive(false);
            form.any.set_selected(u32::from(known.any));
            // One made elsewhere may hold more than can be asked for here.
            let limit = f64::from(known.limit.unwrap_or(0));
            if limit > form.limit.adjustment().upper() {
                form.limit.adjustment().set_upper(limit);
            }
            form.limit.set_value(limit);
            let order = orders()
                .iter()
                .position(|(sort, _)| Some(*sort) == known.sort.as_deref());
            form.order.set_selected(order.unwrap_or(0) as u32);
            let mut all = library.is_some();
            if known.rules.is_empty() {
                form.add_row();
            }
            for rule in &known.rules {
                form.add_row();
                let row = form.rows.borrow().last().cloned();
                all &= row.is_some_and(|row| form.fill(&row, rule));
            }
            if !all {
                crate::notify::message(&gettext(
                    "The rules of this playlist can only be changed on the page of the server",
                ));
                return;
            }
            form.check();
        }
        None => form.add_row(),
    }
    form.name.connect_changed({
        let form = Rc::downgrade(&form);
        move |_| {
            if let Some(form) = form.upgrade() {
                form.check();
            }
        }
    });
    form.library.connect_selected_notify({
        let form = Rc::downgrade(&form);
        move |_| {
            if let Some(form) = form.upgrade() {
                form.start_over();
            }
        }
    });
    add.connect_activated({
        let form = Rc::downgrade(&form);
        move |_| {
            if let Some(form) = form.upgrade() {
                form.add_row();
            }
        }
    });
    cancel.connect_clicked({
        let dialog = dialog.downgrade();
        move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        }
    });
    form.create.connect_clicked({
        let form = Rc::downgrade(&form);
        move |_| {
            if let Some(form) = form.upgrade() {
                form.make();
            }
        }
    });
    #[cfg(debug_assertions)]
    let debug_form = Rc::downgrade(&form);
    // The dialog keeps the form for as long as it is there.
    dialog.connect_closed(move |_| form.rows.borrow_mut().clear());
    // `GIRENS_DEBUG_FORM="<name>|<what the first rule compares with>|save"`
    // fills the form in, and with `save` keeps what it asks for.
    #[cfg(debug_assertions)]
    if let Ok(wanted) = std::env::var("GIRENS_DEBUG_FORM") {
        if let (Some(form), Some(dialog)) = (debug_form.upgrade(), debug_form.upgrade().and_then(|form| form.dialog.upgrade())) {
            let _ = dialog;
            let mut parts = wanted.split('|');
            form.name.set_text(parts.next().unwrap_or_default());
            if let Some(row) = form.rows.borrow().first() {
                row.value.set_text(parts.next().unwrap_or_default());
            }
            if parts.next() == Some("save") {
                glib::idle_add_local_once(move || form.make());
            }
        }
    }
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_is_asked_other_things_than_films() {
        let of = |kind| -> Vec<&'static str> {
            fields(kind).into_iter().map(|(field, _, _)| field).collect()
        };
        assert!(of(ItemKind::Artist).contains(&"PLAY_COUNT"));
        assert!(!of(ItemKind::Artist).contains(&"WATCHED"));
        assert!(of(ItemKind::Movie).contains(&"WATCHED"));
        assert!(!of(ItemKind::Show).contains(&"ARTIST_NAME"));
    }

    #[test]
    fn yes_and_no_bring_their_own_value() {
        let flags = operators(Sort::Flag);
        assert_eq!(flags[0].2, Some("true"));
        assert_eq!(flags[1].2, Some("false"));
        assert!(operators(Sort::Text).iter().all(|(_, _, fixed)| fixed.is_none()));
    }
}
