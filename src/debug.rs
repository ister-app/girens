//! Development aids, only compiled into debug builds.

use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};

pub use girens_core::debug::{mark, mark_start};

/// With `GIRENS_DEBUG_SCREENSHOT=<file.png>` the window is rendered to that
/// file after `GIRENS_DEBUG_SCREENSHOT_DELAY` seconds (default 5) and the
/// application quits. Used to check the UI from scripts.
pub fn schedule_screenshot(window: &gtk::Window) {
    // `GIRENS_DEBUG_OPEN=local-server` shows the questions of a server on
    // this computer without starting one: they come before any connection.
    if std::env::var("GIRENS_DEBUG_OPEN").as_deref() == Ok("local-server") {
        let window = window.clone();
        glib::timeout_add_local_once(Duration::from_secs(1), move || {
            glib::spawn_future_local(async move {
                let answer = crate::views::local_server::ask(&window, None).await;
                eprintln!("local server: {answer:?}");
            });
        });
    }
    // `GIRENS_DEBUG_OPEN=background` starts the server on this computer
    // without an account, to try what Girens does while one runs: closing
    // the window then hides it, and the tray icon brings it back.
    if std::env::var("GIRENS_DEBUG_OPEN").as_deref() == Ok("background") {
        glib::spawn_future_local(async {
            match girens_core::runtime::run(girens_core::local_server::start()).await {
                Ok(address) => eprintln!("local server: runs at {address}"),
                Err(err) => eprintln!("local server: {err}"),
            }
        });
    }
    let Ok(path) = std::env::var("GIRENS_DEBUG_SCREENSHOT") else {
        return;
    };
    let delay = std::env::var("GIRENS_DEBUG_SCREENSHOT_DELAY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5);
    let window = window.downgrade();
    glib::timeout_add_local_once(Duration::from_secs(delay), move || {
        let Some(window) = window.upgrade() else {
            return;
        };
        match render(&window) {
            Some(texture) => match texture.save_to_png(&path) {
                Ok(()) => eprintln!("Screenshot written to {path}"),
                Err(err) => eprintln!("Could not write {path}: {err}"),
            },
            None => eprintln!(
                "Could not render the window ({}x{}, mapped {}, visible {})",
                window.width(),
                window.height(),
                window.is_mapped(),
                window.is_visible()
            ),
        }
        // An open dialog keeps the window from closing, so then the process
        // simply ends; otherwise closing exercises the normal shutdown.
        if std::env::var("GIRENS_DEBUG_OPEN").is_ok_and(|open| open != "background") {
            std::process::exit(0);
        }
        window.close();
    });
}

fn render(window: &gtk::Window) -> Option<gdk::Texture> {
    let (width, height) = (window.width(), window.height());
    let snapshot = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(window)).snapshot(&snapshot, width.into(), height.into());
    let node = snapshot.to_node()?;
    Some(window.renderer()?.render_texture(&node, None))
}

/// Does what `GIRENS_DEBUG_ACCOUNT` asks, once: switching connects again,
/// which must not repeat the step. Also called when the sign-in page shows,
/// to sign in from there.
pub fn account_step(window: &crate::window::PlexWindow) {
    static ACCOUNT_STEP: std::sync::Once = std::sync::Once::new();
    if let Ok(step) = std::env::var("GIRENS_DEBUG_ACCOUNT") {
        ACCOUNT_STEP.call_once(|| window.debug_account(&step));
    }
    // `GIRENS_DEBUG_WAITING=cancel@8`: presses that button of the page that
    // waits for the browser (`cancel` or `copy`), after so many seconds.
    static WAITING_STEP: std::sync::Once = std::sync::Once::new();
    if let Ok(step) = std::env::var("GIRENS_DEBUG_WAITING") {
        WAITING_STEP.call_once(|| {
            let Some((button, at)) = step.rsplit_once('@') else {
                return;
            };
            let (button, at) = (button.to_owned(), at.parse().unwrap_or(0));
            let window = window.downgrade();
            glib::timeout_add_local_once(Duration::from_secs(at), move || {
                if let Some(window) = window.upgrade() {
                    window.debug_waiting(&button);
                }
            });
        });
    }
}

/// With `GIRENS_DEBUG_LOGIN_URL=<file>` the page to sign in at is written to
/// that file instead of opened in the browser, for a script to sign in.
pub fn take_login_url(url: &str) -> bool {
    let Ok(file) = std::env::var("GIRENS_DEBUG_LOGIN_URL") else {
        return false;
    };
    if let Err(err) = std::fs::write(&file, url) {
        eprintln!("Could not write {file}: {err}");
    }
    true
}

/// Collects the widgets under `widget` that have the style class `class`,
/// in the order they are in.
fn with_class(widget: &gtk::Widget, class: &str, found: &mut Vec<gtk::Widget>) {
    use gtk::prelude::WidgetExt;
    // What does not show, as the other pages of a stack, is not meant.
    if !widget.is_mapped() {
        return;
    }
    // `icon:<name>` stands for the button with that icon.
    let matches = match class.strip_prefix("icon:") {
        Some(icon) => widget
            .downcast_ref::<gtk::Button>()
            .is_some_and(|button| button.icon_name().as_deref() == Some(icon)),
        // `node:<name>` stands for the widgets of that kind, as `toggle`.
        None => match class.strip_prefix("node:") {
            Some(node) => widget.css_name() == node,
            None => widget.has_css_class(class),
        },
    };
    if matches {
        found.push(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        with_class(&next, class, found);
        child = next.next_sibling();
    }
}

/// Seconds between the actions of `GIRENS_DEBUG_ACTIVATE`.
const ACTIVATE_INTERVAL: u64 = 3;

/// With `GIRENS_DEBUG_ACTIVATE="show-show-by-id 123"` that window action is
/// activated once the server is connected; several actions separated by `;`
/// follow each other, to visit one page after another. With `GIRENS_DEBUG_SIDEBAR_ROW=3`
/// that sidebar row is selected; with `GIRENS_DEBUG_SEARCH=text` that is
/// searched for; with `GIRENS_DEBUG_OPEN=preferences|shortcuts|about|sync|accounts|login|pin|wrong-pin` that
/// dialog is opened; with `GIRENS_DEBUG_ACCOUNT="switch 1"` (or `sign-out 1`,
/// `add-server <url> <token>`, `add-ister <address>`, `add-plex`) that is done with the accounts, once. Lets
/// scripts open a page for a screenshot.
pub fn after_connect(window: &crate::window::PlexWindow) {
    if let Ok(spec) = std::env::var("GIRENS_DEBUG_ACTIVATE") {
        for (index, step) in spec.split(';').enumerate() {
            let mut parts = step.split_whitespace();
            let (Some(action), Some(key)) = (
                parts.next().map(str::to_owned),
                parts.next().map(str::to_owned),
            ) else {
                continue;
            };
            // A second word makes a pair of the two, for an action that takes one.
            let parts_after = parts.next().map(str::to_owned);
            let parameter = match &parts_after {
                Some(second) => (key.as_str(), second.as_str()).to_variant(),
                None => key.to_variant(),
            };
            let window = window.downgrade();
            let delay = Duration::from_secs(ACTIVATE_INTERVAL * index as u64);
            glib::timeout_add_local_once(delay, move || {
                if let Some(window) = window.upgrade() {
                    // `press <class> <n>` presses the n-th widget with
                    // that style class on the page in view, its header
                    // bar included; `icon:<name>` for a button by its icon.
                    // `sleep <seconds>` starts the sleep timer.
                    if action == "sleep" {
                        crate::views::sleep::set_seconds(key.parse().unwrap_or(5));
                        return;
                    }
                    // `scroll <pixels>` scrolls the page in view that far down.
                    if action == "scroll" {
                        fn find(widget: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
                            use gtk::prelude::*;
                            // The one that shows and can be scrolled down.
                            if !widget.is_mapped() {
                                return None;
                            }
                            if let Some(scrolled) = widget.downcast_ref::<gtk::ScrolledWindow>() {
                                let adjustment = scrolled.vadjustment();
                                if adjustment.upper() > adjustment.page_size() {
                                    return Some(scrolled.clone());
                                }
                            }
                            let mut child = widget.first_child();
                            while let Some(next) = child {
                                if let Some(found) = find(&next) {
                                    return Some(found);
                                }
                                child = next.next_sibling();
                            }
                            None
                        }
                        match window.page_content().as_ref().and_then(find) {
                            Some(scrolled) => {
                                let adjustment = scrolled.vadjustment();
                                adjustment.set_value(key.parse().unwrap_or(0.0));
                                eprintln!("scroll: at {}", adjustment.value());
                            }
                            None => eprintln!("scroll: nothing to scroll on this page"),
                        }
                        return;
                    }
                    // `select <n> <line>` chooses that line in the n-th row
                    // to choose from that is in sight on the page in view.
                    if action == "select" {
                        fn find(widget: &gtk::Widget, found: &mut Vec<adw::ComboRow>) {
                            use gtk::prelude::*;
                            if !widget.is_visible() {
                                return;
                            }
                            if let Some(row) = widget.downcast_ref::<adw::ComboRow>() {
                                found.push(row.clone());
                                return;
                            }
                            let mut child = widget.first_child();
                            while let Some(next) = child {
                                find(&next, found);
                                child = next.next_sibling();
                            }
                        }
                        let mut found = Vec::new();
                        if let Some(content) = window.page_content() {
                            find(&content, &mut found);
                        }
                        let line = parts_after.as_deref().and_then(|n| n.parse().ok()).unwrap_or(0);
                        match found.get(key.parse::<usize>().unwrap_or(0)) {
                            Some(row) => {
                                use adw::prelude::*;
                                let was = row.selected();
                                row.set_selected(line);
                                eprintln!("select: {} was at line {was}, is at line {}", row.title(), row.selected());
                            }
                            None => eprintln!("select: no row {key} ({} found)", found.len()),
                        }
                        return;
                    }
                    // `stack <name>` shows that page of the first view
                    // stack on the page in view.
                    if action == "stack" {
                        fn find(widget: &gtk::Widget) -> Option<adw::ViewStack> {
                            use gtk::prelude::*;
                            if let Some(stack) = widget.downcast_ref::<adw::ViewStack>() {
                                return Some(stack.clone());
                            }
                            let mut child = widget.first_child();
                            while let Some(next) = child {
                                if let Some(found) = find(&next) {
                                    return Some(found);
                                }
                                child = next.next_sibling();
                            }
                            None
                        }
                        match window.page_content().as_ref().and_then(find) {
                            Some(stack) => stack.set_visible_child_name(&key),
                            None => eprintln!("stack: none on this page"),
                        }
                        return;
                    }
                    // `focus <class> <n>` gives the n-th widget with that
                    // style class the keyboard, as a click on it does.
                    if action == "focus" {
                        let index = parts_after.as_deref().and_then(|n| n.parse().ok()).unwrap_or(0);
                        let mut found = Vec::new();
                        if let Some(content) = window.page_root() {
                            with_class(&content, &key, &mut found);
                        }
                        match found.get(index) {
                            Some(widget) => {
                                let scrolled = widget.ancestor(gtk::ScrolledWindow::static_type());
                                let scrolled = scrolled.and_downcast::<gtk::ScrolledWindow>();
                                let at = |scrolled: &Option<gtk::ScrolledWindow>| {
                                    scrolled.as_ref().map(|scrolled| scrolled.vadjustment().value())
                                };
                                let before = at(&scrolled);
                                let taken = widget.grab_focus();
                                eprintln!("focus: {taken}, page from {before:?} to {:?}", at(&scrolled));
                            }
                            None => eprintln!("focus: no {key} number {index} ({} found)", found.len()),
                        }
                        return;
                    }
                    if action == "press" {
                        let index = parts_after.as_deref().and_then(|n| n.parse().ok()).unwrap_or(0);
                        let mut found = Vec::new();
                        if let Some(content) = window.page_root() {
                            with_class(&content, &key, &mut found);
                        }
                        match found.get(index) {
                            Some(widget) => {
                                widget.activate();
                                // Where the page is after it, for a press that should not move it.
                                glib::timeout_add_local_once(Duration::from_millis(600), glib::clone!(
                                    #[weak]
                                    widget,
                                    move || {
                                        let scrolled = widget.ancestor(gtk::ScrolledWindow::static_type());
                                        if let Some(scrolled) = scrolled.and_downcast::<gtk::ScrolledWindow>() {
                                            eprintln!("press: page at {}", scrolled.vadjustment().value());
                                        }
                                    }
                                ));
                            }
                            None => eprintln!("press: no {key} number {index} ({} found)", found.len()),
                        }
                        return;
                    }
                    // `-` stands for no parameter; an action of the page
                    // itself, as `playlist.rename`, is told to what it shows.
                    let parameter = (key != "-").then_some(&parameter);
                    match (action.contains('.'), window.page_content()) {
                        (true, Some(content)) => {
                            let _ = gtk::prelude::WidgetExt::activate_action(
                                &content, &action, parameter,
                            );
                        }
                        _ => gtk::prelude::ActionGroupExt::activate_action(
                            &window, &action, parameter,
                        ),
                    }
                }
            });
        }
    }
    // `GIRENS_DEBUG_PLAYER="skip@12;seek 170@20"`: what to tell the player,
    // and after how many seconds (`skip`, `next`, `pause`, `resume` to answer the question where to start, `queue` to print it, `seek <seconds>`,
    // `subtitle <n>` for the n-th subtitle stream, `version <n>` for the n-th file,
    // `position` to print it).
    if let Ok(spec) = std::env::var("GIRENS_DEBUG_PLAYER") {
        for step in spec.split(';') {
            let Some((command, at)) = step.rsplit_once('@') else {
                continue;
            };
            let (command, at) = (command.trim().to_owned(), at.trim().parse().unwrap_or(0));
            let window = window.downgrade();
            glib::timeout_add_local_once(Duration::from_secs(at), move || {
                if let Some(window) = window.upgrade() {
                    window.debug_player(&command);
                }
            });
        }
    }
    // `GIRENS_DEBUG_REMOTE="sessions@10;follow@12"`: what to do with the
    // other players of an Ister server, and after how many seconds; see
    // `Link::debug`.
    if let Ok(spec) = std::env::var("GIRENS_DEBUG_REMOTE") {
        for step in spec.split(';') {
            let Some((command, at)) = step.rsplit_once('@') else {
                continue;
            };
            let (command, at) = (command.trim().to_owned(), at.trim().parse().unwrap_or(0));
            glib::timeout_add_local_once(Duration::from_secs(at), move || {
                if let Some(link) = crate::remote::Link::current() {
                    link.debug(&command);
                }
                crate::views::remote::debug(&command);
            });
        }
    }
    // `GIRENS_DEBUG_PLEX="GET /clients@8;GET /player/timeline/poll?wait=0|x-plex-target-client-identifier=abc@9"`:
    // asks the Plex server in use and prints what it says, tokens left out.
    if let Ok(spec) = std::env::var("GIRENS_DEBUG_PLEX") {
        for step in spec.split(';') {
            let Some((request, at)) = step.rsplit_once('@') else {
                continue;
            };
            let (request, at) = (request.trim().to_owned(), at.trim().parse().unwrap_or(0));
            glib::timeout_add_local_once(Duration::from_secs(at), move || {
                let Some(server) = crate::session::Session::current()
                    .server()
                    .and_then(|server| server.as_plex().cloned())
                else {
                    eprintln!("plex: no Plex server in use");
                    return;
                };
                glib::spawn_future_local(async move {
                    let shown = request.clone();
                    let answer = crate::runtime::run(async move {
                        let mut parts = request.split('|');
                        let line = parts.next().unwrap_or_default();
                        let (method, target) = line.split_once(' ').unwrap_or(("GET", line));
                        let (path, query) = target.split_once('?').unwrap_or((target, ""));
                        // `%26` in a value stands for the `&` that would end it.
                        let params: Vec<(&str, String)> = query
                            .split('&')
                            .filter_map(|pair| pair.split_once('='))
                            .map(|(name, value)| (name, value.replace("%26", "&")))
                            .collect();
                        let params: Vec<(&str, &str)> = params
                            .iter()
                            .map(|(name, value)| (*name, value.as_str()))
                            .collect();
                        let headers: Vec<(&str, &str)> =
                            parts.filter_map(|pair| pair.split_once('=')).collect();
                        let method = method.parse().unwrap_or(reqwest::Method::GET);
                        server.raw(method, path, &params, &headers, None).await
                    })
                    .await;
                    match answer {
                        Ok((status, body)) => {
                            eprintln!("plex: {shown} -> {status}\n{}", hide_tokens(&body))
                        }
                        Err(err) => eprintln!("plex: {shown} -> {err}"),
                    }
                });
            });
        }
    }
    account_step(window);
    if let Ok(dialog) = std::env::var("GIRENS_DEBUG_OPEN") {
        window.debug_open(&dialog);
    }
    if let Ok(query) = std::env::var("GIRENS_DEBUG_SEARCH") {
        window.search(&query);
    }
    if let Some(row) = std::env::var("GIRENS_DEBUG_SIDEBAR_ROW")
        .ok()
        .and_then(|value| value.parse().ok())
    {
        window.debug_select_sidebar_row(row);
    }
}

/// `text` without what follows `token=` or `"…Token":` in it.
fn hide_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.to_ascii_lowercase().find("token") {
        let (before, after) = rest.split_at(at + 5);
        out.push_str(before);
        let skip = after
            .char_indices()
            .skip_while(|(_, c)| matches!(c, '"' | ':' | '=' | ' ' | '\\'))
            .find(|(_, c)| matches!(c, '"' | '&' | ' ' | ',' | '<' | '>'))
            .map_or(after.len(), |(index, _)| index);
        out.push_str("=<hidden>");
        rest = &after[skip..];
    }
    out.push_str(rest);
    out.chars().take(6000).collect()
}
