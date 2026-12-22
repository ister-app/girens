//! The reader of an e-book: a chapter at a time as a page that scrolls,
//! in a web view that is handed the files of the book by the server.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use girens_ister::books::{Book, File};
use girens_ister::epub::{Chapter, Entry};
use girens_ister::IsterServer;
use gtk::{gdk, gio, glib};
use webkit::prelude::*;

use super::reading::{position, value};
use crate::i18n::{gettext, gettext_f};
use crate::runtime;

/// The addresses the files of a book have in the web view:
/// `girens-epub://<file>/<path in the book>`.
const SCHEME: &str = "girens-epub";
/// How a reader of e-books writes down where the user is; the other
/// players of Ister read and write the same.
const EPUB: &str = "ister:v1";
/// What counts as a piece of text, to name a place in a chapter by.
const BLOCKS: &str = "p,h1,h2,h3,h4,h5,h6,li,blockquote,pre,figure,table";
/// The sizes the text can have, as parts of the usual one.
const ZOOMS: [f64; 9] = [0.7, 0.8, 0.9, 1.0, 1.15, 1.3, 1.5, 1.75, 2.0];

thread_local! {
    static CONTEXT: OnceCell<webkit::WebContext> = const { OnceCell::new() };
    /// The books that are open, by the id of their file: who hands out
    /// what is in them.
    static OPEN: RefCell<HashMap<String, (Option<IsterServer>, String)>> = RefCell::new(HashMap::new());
    /// The size of the text the user chose last.
    static ZOOM: Cell<usize> = const { Cell::new(3) };
}

/// What kind of file a path in a book is.
fn kind_of(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "xhtml" | "xht" => "application/xhtml+xml",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "m4a" | "mp4" => "audio/mp4",
        _ => "application/octet-stream",
    }
}

/// The file and the path in it that an address names.
fn parts(uri: &str) -> Option<(String, String)> {
    let rest = uri.strip_prefix(SCHEME)?.strip_prefix("://")?;
    let rest = rest.split(['#', '?']).next()?;
    let (file, path) = rest.split_once('/')?;
    let path = glib::uri_unescape_string(path, None::<&str>)?;
    Some((file.to_owned(), path.to_string()))
}

/// The address of a path in the book of `file`.
fn address(file: &str, path: &str, fragment: Option<&str>) -> String {
    let path = glib::uri_escape_string(path, Some("/"), true);
    match fragment {
        Some(fragment) => format!("{SCHEME}://{file}/{path}#{fragment}"),
        None => format!("{SCHEME}://{file}/{path}"),
    }
}

/// Hands the web view a file of a book.
fn serve(request: &webkit::URISchemeRequest) {
    let asked = request.uri().and_then(|uri| parts(&uri));
    let known = asked.and_then(|(file, path)| {
        let (server, node) = OPEN.with_borrow(|open| open.get(&file).cloned())?;
        Some((server, node, file, path))
    });
    let Some((server, node, file, path)) = known else {
        request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "not of an open book"));
        return;
    };
    // A book that is kept on this device is read from there.
    if let Some(bytes) = girens_core::shelf::read(&file, &path) {
        let length = bytes.len() as i64;
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
        request.finish(&stream, length, Some(kind_of(&path)));
        return;
    }
    let Some(server) = server else {
        request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "not kept on this device"));
        return;
    };
    let request = request.clone();
    glib::spawn_future_local(async move {
        let kind = kind_of(&path);
        let read =
            runtime::run(async move { server.epub_resource(&node, &file, &path).await }).await;
        match read {
            Ok(bytes) => {
                let length = bytes.len() as i64;
                let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
                request.finish(&stream, length, Some(kind));
            }
            Err(err) => {
                request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::Failed, &err.to_string()));
            }
        }
    });
}

/// The context all readers share: it knows where the files of a book
/// come from.
fn context() -> webkit::WebContext {
    CONTEXT.with(|context| {
        context
            .get_or_init(|| {
                let context = webkit::WebContext::new();
                context.register_uri_scheme(SCHEME, serve);
                context
            })
            .clone()
    })
}

/// How the text looks: the colours of the app, a column that reads well.
fn style(dark: bool) -> String {
    let (back, text, link) = if dark {
        ("#222226", "#ffffff", "#f8e45c")
    } else {
        ("#fafafb", "#2e2e32", "#986a00")
    };
    let mut css = format!(
        "html{{background:{back} !important;color:{text} !important;}}\
         body{{max-width:40em !important;margin:0 auto !important;\
         padding:24px 28px 96px !important;line-height:1.6;background:transparent !important;\
         color:{text} !important;}}\
         a:link,a:visited{{color:{link} !important;}}\
         img,svg,video{{max-width:100% !important;height:auto !important;}}\
         .girens-spoken{{background:{link}33 !important;border-radius:4px;}}"
    );
    if dark {
        // A book that names its own colours is written for white paper.
        css.push_str("body *{color:inherit !important;background-color:transparent !important;}");
    }
    css
}

/// What is to be done once a chapter is loaded.
#[derive(Clone, Copy)]
enum Place {
    /// How far down, 0 to 1.
    Within(f64),
    /// The n-th piece of text.
    Block(u32),
    /// Where the address says, or the start.
    AsLoaded,
}

struct Reader {
    server: Option<IsterServer>,
    book: Book,
    file: File,
    chapters: Vec<Chapter>,
    web: webkit::WebView,
    status: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    chapter: Cell<usize>,
    /// How far down the chapter the user is, 0 to 1.
    within: Cell<f64>,
    /// The piece of text at the top.
    block: Cell<u32>,
    place: Cell<Place>,
    /// What was written down last: the chapter and how far, in steps.
    saved: Cell<(usize, i64)>,
}

impl Reader {
    fn fraction(&self) -> f64 {
        let chapters = self.chapters.len().max(1);
        let within = self.within.get().clamp(0.0, 1.0);
        if self.chapter.get() + 1 == chapters && within >= 0.98 {
            1.0
        } else {
            (self.chapter.get() as f64 + within) / chapters as f64
        }
    }

    fn steps(&self) -> (usize, i64) {
        (self.chapter.get(), (self.within.get() * 200.0).round() as i64)
    }

    fn show_status(&self) {
        let chapter = self.chapter.get();
        self.status.set_label(&gettext_f(
            "Chapter {0} of {1} · {2}%",
            &[
                &(chapter + 1).to_string(),
                &self.chapters.len().to_string(),
                &format!("{:.0}", self.fraction() * 100.0),
            ],
        ));
        self.previous.set_sensitive(chapter > 0);
        self.next.set_sensitive(chapter + 1 < self.chapters.len());
    }

    /// Opens a chapter: at a place in it, or where `fragment` points.
    fn open(&self, index: usize, fragment: Option<&str>, place: Place) {
        let index = index.min(self.chapters.len().saturating_sub(1));
        self.chapter.set(index);
        self.within.set(match place {
            Place::Within(at) => at,
            _ => 0.0,
        });
        self.place.set(place);
        self.show_status();
        if let Some(chapter) = self.chapters.get(index) {
            self.web
                .load_uri(&address(&self.file.id, &chapter.path, fragment));
        }
    }

    /// Opens the chapter that the document at `path` is.
    fn open_path(&self, path: &str, fragment: Option<&str>) {
        if let Some(index) = self.chapters.iter().position(|chapter| chapter.path == path) {
            self.open(index, fragment, Place::AsLoaded);
        }
    }

    fn turn(&self, by: i64) {
        let index = self.chapter.get() as i64 + by;
        if index >= 0 && (index as usize) < self.chapters.len() {
            self.open(index as usize, None, Place::AsLoaded);
        }
    }

    /// Puts the chapter that just loaded where the user was.
    fn settle(&self) {
        let script = match self.place.replace(Place::AsLoaded) {
            Place::Within(at) if at > 0.0 => format!(
                "(function(){{var d=document.documentElement;\
                 window.scrollTo(0,{at}*(d.scrollHeight-window.innerHeight));}})()"
            ),
            Place::Block(block) => format!(
                "(function(){{var b=document.querySelectorAll('{BLOCKS}');\
                 if(b[{block}])b[{block}].scrollIntoView();}})()"
            ),
            _ => return,
        };
        self.web
            .evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
    }

    /// Asks the page how far down the user is, and writes that down when
    /// they moved.
    fn look(self: &Rc<Self>) {
        // Fewer pixels than this to scroll is a chapter that fits the window.
        let script = format!(
            "(function(){{var d=document.documentElement;var r=d.scrollHeight-window.innerHeight;\
             var b=document.querySelectorAll('{BLOCKS}');var i=0;\
             for(;i<b.length;i++){{if(b[i].getBoundingClientRect().bottom>0)break;}}\
             return (r>8?window.scrollY/r:1)+'|'+i;}})()"
        );
        let reader = self.clone();
        let chapter = self.chapter.get();
        self.web.evaluate_javascript(
            &script,
            None,
            None,
            gio::Cancellable::NONE,
            move |answer| {
                let Ok(answer) = answer else {
                    return;
                };
                let text = answer.to_str();
                let Some((within, block)) = text.split_once('|') else {
                    return;
                };
                // The answer of a chapter that was left says nothing.
                if reader.chapter.get() != chapter || reader.web.is_loading() {
                    return;
                }
                reader.within.set(within.parse().unwrap_or(0.0));
                reader.block.set(block.parse().unwrap_or(0));
                reader.show_status();
                if reader.steps() != reader.saved.get() {
                    reader.save();
                }
            },
        );
    }

    fn save(&self) {
        self.saved.set(self.steps());
        let Some(chapter) = self.chapters.get(self.chapter.get()) else {
            return;
        };
        let fraction = self.fraction();
        let location = format!(
            "{EPUB};spine={};block={};pct={:.6};scroll={:.4}",
            glib::uri_escape_string(&chapter.id, None::<&str>, true),
            self.block.get(),
            fraction,
            self.within.get().clamp(0.0, 1.0),
        );
        super::reading::save_position(
            self.server.clone(),
            self.book.item.rating_key,
            location,
            fraction,
        );
    }

    /// Where the book opens: where the user was.
    fn start(&self) {
        let chapters = self.chapters.len();
        let written = position(self.book.location.as_deref(), EPUB);
        let named = written.as_ref().and_then(|written| {
            let id = glib::uri_unescape_string(value(written, "spine")?, None::<&str>)?;
            self.chapters.iter().position(|chapter| chapter.id == id.as_str())
        });
        match (self.book.finished, written, named) {
            // A book that was read to the end starts over.
            (true, _, _) => self.open(0, None, Place::AsLoaded),
            (false, Some(written), Some(chapter)) => {
                let scroll = value(&written, "scroll").and_then(|text| text.parse::<f64>().ok());
                let block = value(&written, "block").and_then(|text| text.parse::<u32>().ok());
                let place = match (scroll, block) {
                    (Some(scroll), _) => Place::Within(scroll),
                    (None, Some(block)) => Place::Block(block),
                    _ => Place::AsLoaded,
                };
                self.open(chapter, None, place);
            }
            _ => {
                // Written down by another reader: the part of the book it was at.
                let whole = (self.book.fraction.unwrap_or(0.0) * chapters as f64)
                    .clamp(0.0, chapters as f64 - 0.001);
                self.open(whole as usize, None, Place::Within(whole.fract()));
            }
        }
    }
}

fn notice(text: &str) -> gtk::Widget {
    adw::StatusPage::builder()
        .icon_name("girens-book-symbolic")
        .title(gettext("Nothing to Read"))
        .description(text)
        .build()
        .upcast()
}

/// The list of what is in the book, in a popover.
fn contents(entries: &[Entry], reader: &Rc<Reader>) -> gtk::MenuButton {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["navigation-sidebar"])
        .build();
    for entry in entries {
        let label = gtk::Label::builder()
            .label(&entry.title)
            .xalign(0.0)
            .wrap(true)
            .max_width_chars(36)
            .margin_start(12 * entry.depth.min(4) as i32)
            .build();
        list.append(&label);
    }
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .max_content_height(480)
        .propagate_natural_height(true)
        .min_content_width(300)
        .child(&list)
        .build();
    let popover = gtk::Popover::builder().child(&scrolled).build();
    let entries = entries.to_vec();
    list.connect_row_activated(glib::clone!(
        #[strong]
        reader,
        #[weak]
        popover,
        move |_, row| {
            if let Some(entry) = entries.get(row.index() as usize) {
                reader.open_path(&entry.path, entry.fragment.as_deref());
            }
            popover.popdown();
        }
    ));
    gtk::MenuButton::builder()
        .icon_name("view-list-bullet-symbolic")
        .tooltip_text(gettext("Contents"))
        .popover(&popover)
        .build()
}

/// The reader of the e-book in `file` of `book`; `tools` gets what goes
/// in the header bar.
pub async fn reader(
    server: Option<IsterServer>,
    book: Book,
    file: File,
    tools: &gtk::Box,
) -> gtk::Widget {
    // A book that is kept on this device needs no server.
    let opened = match (girens_core::shelf::open(&file.id), server.clone()) {
        (Some(kept), _) => Ok(kept),
        (None, Some(server)) => {
            let (node, id) = (file.node_url.clone(), file.id.clone());
            runtime::run(async move { server.epub_package(&node, &id).await }).await
        }
        (None, None) => Err(girens_model::Error::Server(
            "the book is not kept on this device".into(),
        )),
    };
    let (package, entries) = match opened {
        Ok(opened) => opened,
        Err(err) => {
            crate::notify::failure(&gettext("Could not open the book"), &err);
            return notice(&gettext("The book could not be opened."));
        }
    };
    if package.chapters.is_empty() {
        return notice(&gettext("The server found no text in this book."));
    }
    OPEN.with_borrow_mut(|open| {
        open.insert(file.id.clone(), (server.clone(), file.node_url.clone()));
    });

    let settings = webkit::Settings::new();
    // What a book brings along is shown, not run.
    settings.set_enable_javascript_markup(false);
    settings.set_default_font_family("serif");
    settings.set_default_font_size(18);
    let content = webkit::UserContentManager::new();
    let web = webkit::WebView::builder()
        .web_context(&context())
        .user_content_manager(&content)
        .settings(&settings)
        .hexpand(true)
        .vexpand(true)
        .build();
    // The size the user read in last.
    let settings = gtk::gio::Settings::new(crate::config::APP_ID);
    ZOOM.set((settings.int("reader-text-size").max(0) as usize).min(ZOOMS.len() - 1));
    web.set_zoom_level(ZOOMS[ZOOM.get()]);

    // The colours follow those of the app.
    let manager = adw::StyleManager::default();
    let dress = glib::clone!(
        #[weak]
        web,
        #[weak]
        content,
        move |dark: bool| {
            content.remove_all_style_sheets();
            content.add_style_sheet(&webkit::UserStyleSheet::new(
                &style(dark),
                webkit::UserContentInjectedFrames::AllFrames,
                webkit::UserStyleLevel::User,
                &[],
                &[],
            ));
            let back = if dark { "#222226" } else { "#fafafb" };
            if let Ok(colour) = gdk::RGBA::parse(back) {
                web.set_background_color(&colour);
            }
        }
    );
    dress(manager.is_dark());
    let dark_changed = manager.connect_dark_notify(move |manager| dress(manager.is_dark()));

    let status = gtk::Label::builder()
        .hexpand(true)
        .css_classes(["dim-label", "numeric"])
        .build();
    let previous = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(gettext("Previous chapter"))
        .css_classes(["flat"])
        .build();
    let next = gtk::Button::builder()
        .icon_name("go-next-symbolic")
        .tooltip_text(gettext("Next chapter"))
        .css_classes(["flat"])
        .build();
    let state = Rc::new(Reader {
        server,
        book,
        file,
        chapters: package.chapters,
        web: web.clone(),
        status: status.clone(),
        previous: previous.clone(),
        next: next.clone(),
        chapter: Cell::new(0),
        within: Cell::new(0.0),
        block: Cell::new(0),
        place: Cell::new(Place::AsLoaded),
        saved: Cell::new((usize::MAX, 0)),
    });

    previous.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |_| state.turn(-1)
    ));
    next.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |_| state.turn(1)
    ));
    let bar = gtk::Box::builder()
        .spacing(6)
        .margin_start(12)
        .margin_end(12)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    bar.append(&previous);
    bar.append(&status);
    bar.append(&next);

    // In the header bar: what is in the book, and the size of the text.
    if !entries.is_empty() {
        tools.append(&contents(&entries, &state));
    }
    let smaller = gtk::Button::builder()
        .icon_name("zoom-out-symbolic")
        .tooltip_text(gettext("Smaller text"))
        .build();
    let larger = gtk::Button::builder()
        .icon_name("zoom-in-symbolic")
        .tooltip_text(gettext("Larger text"))
        .build();
    let resize = |button: &gtk::Button, by: i64| {
        button.connect_clicked(glib::clone!(
            #[weak]
            web,
            #[weak]
            smaller,
            #[weak]
            larger,
            move |_| {
                let size = (ZOOM.get() as i64 + by).clamp(0, ZOOMS.len() as i64 - 1) as usize;
                ZOOM.set(size);
                let settings = gtk::gio::Settings::new(crate::config::APP_ID);
                if let Err(err) = settings.set_int("reader-text-size", size as i32) {
                    log::warn!("Could not keep the text size: {err}");
                }
                web.set_zoom_level(ZOOMS[size]);
                smaller.set_sensitive(size > 0);
                larger.set_sensitive(size + 1 < ZOOMS.len());
            }
        ));
    };
    resize(&smaller, -1);
    resize(&larger, 1);
    let sizes = gtk::Box::builder().css_classes(["linked"]).build();
    sizes.append(&smaller);
    sizes.append(&larger);
    tools.append(&sizes);

    // A link in the text leads to a place in the book; one that leads
    // elsewhere opens in the browser.
    web.connect_decide_policy(glib::clone!(
        #[strong]
        state,
        move |_, decision, kind| {
            if kind != webkit::PolicyDecisionType::NavigationAction {
                return false;
            }
            let Some(decision) = decision.downcast_ref::<webkit::NavigationPolicyDecision>() else {
                return false;
            };
            let Some(action) = decision.navigation_action() else {
                return false;
            };
            let uri = action
                .request()
                .and_then(|request| request.uri())
                .map(|uri| uri.to_string())
                .unwrap_or_default();
            if !action.is_user_gesture() {
                return false;
            }
            match parts(&uri) {
                Some((_, path)) => {
                    let fragment = uri.split_once('#').map(|(_, fragment)| fragment.to_owned());
                    let index = state.chapters.iter().position(|chapter| chapter.path == path);
                    match index {
                        // Within the chapter the page moves by itself.
                        Some(index) if index == state.chapter.get() => return false,
                        Some(_) => state.open_path(&path, fragment.as_deref()),
                        None => {}
                    }
                }
                None => {
                    gtk::UriLauncher::new(&uri).launch(
                        gtk::Window::NONE,
                        gio::Cancellable::NONE,
                        |_| {},
                    );
                }
            }
            decision.ignore();
            true
        }
    ));
    web.connect_load_changed(glib::clone!(
        #[strong]
        state,
        move |_, event| {
            if event == webkit::LoadEvent::Finished {
                state.settle();
            }
        }
    ));

    // Arrows to the side turn the chapter; the rest scrolls the page.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        state,
        move |_, key, _, modifiers| {
            if !modifiers.is_empty() {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::Right => state.turn(1),
                gdk::Key::Left => state.turn(-1),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    web.add_controller(keys);

    let view = gtk::Box::new(gtk::Orientation::Vertical, 0);
    view.append(&web);
    view.append(&bar);

    // Where the user is, looked at every second while the page is in view.
    let watch = glib::timeout_add_local(
        std::time::Duration::from_millis(1000),
        glib::clone!(
            #[strong]
            state,
            #[weak]
            view,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if view.is_mapped() && !state.web.is_loading() {
                    state.look();
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    let watch = RefCell::new(Some(watch));
    let dark_changed = RefCell::new(Some(dark_changed));
    view.connect_destroy(glib::clone!(
        #[strong]
        state,
        move |_| {
            if let Some(watch) = watch.take() {
                watch.remove();
            }
            if let Some(handler) = dark_changed.take() {
                adw::StyleManager::default().disconnect(handler);
            }
            if state.steps() != state.saved.get() && state.saved.get().0 != usize::MAX {
                state.save();
            }
            // When the app ends there is nothing left to tidy.
            let _ = OPEN.try_with(|open| open.borrow_mut().remove(&state.file.id));
        }
    ));
    view.connect_map(glib::clone!(
        #[weak]
        web,
        move |_| {
            web.grab_focus();
        }
    ));

    state.start();
    view.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_names_a_file_and_a_path_in_it() {
        let made = address("abc-1", "OEBPS/Text/chapter 1.xhtml", Some("p4"));
        assert_eq!(made, "girens-epub://abc-1/OEBPS/Text/chapter%201.xhtml#p4");
        assert_eq!(
            parts(&made),
            Some(("abc-1".to_owned(), "OEBPS/Text/chapter 1.xhtml".to_owned()))
        );
        assert_eq!(parts("https://example.org/a"), None);
    }

    #[test]
    fn a_file_is_told_by_its_ending() {
        assert_eq!(kind_of("a/b.XHTML"), "application/xhtml+xml");
        assert_eq!(kind_of("style.css"), "text/css");
        assert_eq!(kind_of("unknown"), "application/octet-stream");
    }
}
