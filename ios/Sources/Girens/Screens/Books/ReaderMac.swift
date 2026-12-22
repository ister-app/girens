#if os(macOS)
import AppKit
import Combine
import SwiftUI
import WebKit

/// A book that fills the window: its text, or its pages as pictures.
struct ReaderScreen: View {
    @EnvironmentObject private var model: AppModel
    let reading: Reading

    var body: some View {
        Group {
            if reading.file.format == .epub {
                EpubReader(reading: reading)
            } else {
                ComicReader(reading: reading)
            }
        }
        .id(reading.file.id)
        .background(WindowEvents(
            onKey: { event in
                // Escape leaves the book, whatever of it shows.
                guard event.keyCode == Key.escape, plain(event) else { return false }
                model.reading = nil
                return true
            },
            onScroll: { _ in false }
        ))
        // The screen stays on over a page that takes a while.
        .onAppear { Awake.keep(true) }
        .onDisappear { Awake.keep(false) }
    }
}

/// The keys a book listens to, as the keyboard numbers them.
private enum Key {
    static let space: UInt16 = 49
    static let escape: UInt16 = 53
    static let home: UInt16 = 115
    static let pageUp: UInt16 = 116
    static let end: UInt16 = 119
    static let pageDown: UInt16 = 121
    static let left: UInt16 = 123
    static let right: UInt16 = 124
    static let down: UInt16 = 125
    static let up: UInt16 = 126
}

/// Whether a key was pressed by itself: with Command and the like it is for the menus.
private func plain(_ event: NSEvent) -> Bool {
    event.modifierFlags.intersection([.command, .control, .option]).isEmpty
}

/// Hears the keys and the scrolling of the window the book is in, wherever
/// in it the pointer is and whatever has the keyboard. Nothing is heard
/// while a sheet is over the window.
private struct WindowEvents: NSViewRepresentable {
    /// Each says whether it took what happened; what is not taken goes on to where it was going.
    let onKey: (NSEvent) -> Bool
    let onScroll: (NSEvent) -> Bool

    func makeNSView(context: Context) -> Listener {
        let view = Listener()
        view.onKey = onKey
        view.onScroll = onScroll
        return view
    }

    func updateNSView(_ view: Listener, context: Context) {
        view.onKey = onKey
        view.onScroll = onScroll
    }

    final class Listener: NSView {
        var onKey: (NSEvent) -> Bool = { _ in false }
        var onScroll: (NSEvent) -> Bool = { _ in false }
        private var monitor: Any?

        // It listens for as long as it is in a window, and to that window only.
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let monitor {
                NSEvent.removeMonitor(monitor)
            }
            monitor = nil
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .scrollWheel]) { [weak self] event in
                guard let self, let window = self.window, event.window === window, window.attachedSheet == nil
                else {
                    return event
                }
                let taken = event.type == .keyDown ? self.onKey(event) : self.onScroll(event)
                return taken ? nil : event
            }
        }
    }
}

/// What shows in place of a book that is being opened (no text) or cannot be.
private struct ReaderNotice: View {
    let text: String?

    var body: some View {
        ZStack {
            Color.pageBackground.ignoresSafeArea()
            if let text {
                Text(text).multilineTextAlignment(.center).padding(24)
            } else {
                ProgressView().controlSize(.large)
            }
        }
        .overlay(alignment: .topLeading) {
            CloseButton().padding(4)
        }
    }
}

/// Leaves the book.
private struct CloseButton: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Button {
            model.reading = nil
        } label: {
            Image(systemName: "xmark")
                .font(.body.weight(.semibold))
                .frame(width: 40, height: 40)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(L("close"))
        .accessibilityLabel(L("close"))
    }
}

// MARK: Comics: the pages as pictures, one at a time

private struct ComicReader: View {
    let reading: Reading
    @State private var counted: Int?

    var body: some View {
        let count = reading.file.pages.map { Int($0) } ?? counted
        Group {
            if let count {
                if count > 0 {
                    ComicPages(reading: reading, pages: count)
                } else {
                    ReaderNotice(text: L("cannot_read"))
                }
            } else {
                ReaderNotice(text: nil)
            }
        }
        .task {
            if reading.file.pages == nil {
                let file = reading.file
                counted = (try? await bridge.comicPages(file: file.id, nodeUrl: file.nodeUrl)).map { Int($0) } ?? 0
            }
        }
    }
}

/// What is kept of two fingers that slide over the trackpad, from one event to the next.
private final class Slide {
    /// How far the fingers went since they came down.
    var far: CGFloat = 0
    /// Whether this slide turned a page already: one slide turns one page.
    var turned = false
    /// When the wheel of a mouse last turned a page.
    var last = Date.distantPast
}

private struct ComicPages: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.displayScale) private var dots
    let reading: Reading
    let pages: Int

    @State private var current: Int
    /// Not every page that is leafed past is written down.
    @State private var saved: Int
    @State private var bars = true
    /// How many times its size the page shows, and how far from the middle.
    @State private var zoom: CGFloat = 1
    @State private var moved = CGSize.zero
    /// The zoom a pinch began at and the place a drag began at, while they go on.
    @State private var pinching: CGFloat?
    @State private var dragging: CGSize?
    @State private var slide = Slide()

    init(reading: Reading, pages: Int) {
        self.reading = reading
        self.pages = pages
        let book = reading.book
        var start = 0
        // A book that was read to the end starts over.
        if !book.finished {
            if let page = written(book.location, kind: comicKind)?["page"].flatMap({ Int($0) }) {
                start = page
            } else {
                start = Int((book.progress ?? 0) * Double(pages))
            }
        }
        start = min(max(start, 0), pages - 1)
        _current = State(initialValue: start)
        _saved = State(initialValue: start)
    }

    private var book: BookInfo { reading.book }

    private var zoomed: Bool { zoom > 1.01 }

    private func save(_ page: Int) {
        let fraction = Double(page + 1) / Double(pages)
        model.readTo(
            reading,
            location: comicKind + String(format: ";page=%d;pct=%.6f", page, fraction),
            progress: fraction
        )
    }

    private func show(_ page: Int) {
        let to = min(max(page, 0), pages - 1)
        guard to != current else { return }
        current = to
        // The next page shows whole.
        zoom = 1
        moved = .zero
    }

    /// Goes on, or back, the way the book reads.
    private func turn(_ by: Int) {
        show(current + by)
    }

    // The page at the left is the one before, which is the next of a book
    // that reads from right to left.
    private func side(right: Bool) {
        turn(right != book.rightToLeft ? 1 : -1)
    }

    /// How far from the middle a page of this zoom can be, so that none of the window is left empty.
    private func bounded(_ place: CGSize, zoom: CGFloat, in size: CGSize) -> CGSize {
        let across = size.width * (zoom - 1) / 2
        let down = size.height * (zoom - 1) / 2
        return CGSize(
            width: min(max(place.width, -across), across),
            height: min(max(place.height, -down), down)
        )
    }

    private func zoom(to wanted: CGFloat, in size: CGSize) {
        let to = min(max(wanted, 1), 6)
        // What was in the middle stays there.
        moved = bounded(
            CGSize(width: moved.width * to / zoom, height: moved.height * to / zoom), zoom: to, in: size
        )
        zoom = to
    }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            GeometryReader { box in
                page(box.size)
            }
            .ignoresSafeArea()
            if bars {
                VStack(spacing: 0) {
                    top
                    Spacer(minLength: 0)
                    bottom
                }
                .foregroundStyle(.white)
                .tint(.white)
                .environment(\.colorScheme, .dark)
                .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.2), value: bars)
        .task(id: current) {
            if current == saved {
                return
            }
            try? await Task.sleep(nanoseconds: 1_500_000_000)
            if Task.isCancelled {
                return
            }
            saved = current
            save(current)
        }
        .onDisappear {
            if current != saved {
                saved = current
                save(current)
            }
        }
    }

    private func page(_ size: CGSize) -> some View {
        let across = Int(size.width * max(dots, 1))
        return ComicPicture(file: reading.file, index: current, across: across, whole: zoomed)
            .id(current)
            .scaleEffect(zoom)
            .offset(moved)
            .frame(width: size.width, height: size.height)
            .clipped()
            .contentShape(Rectangle())
            .gesture(clicks(size))
            .simultaneousGesture(pinch(size))
            .simultaneousGesture(drag(size))
            .background(WindowEvents(onKey: { key($0) }, onScroll: { scrolled($0, in: size) }))
            // The pages next to this one are fetched before they are turned to.
            .task(id: [current, across]) {
                let file = reading.file
                for near in [current + 1, current - 1] where near >= 0 && near < pages && across > 0 {
                    _ = try? await bridge.comicPage(
                        file: file.id, nodeUrl: file.nodeUrl, index: UInt32(near), width: pageWidth(across)
                    )
                }
            }
    }

    private func clicks(_ size: CGSize) -> some Gesture {
        SpatialTapGesture(count: 2).exclusively(before: SpatialTapGesture(count: 1)).onEnded { click in
            switch click {
            case .first(let twice):
                withAnimation(.easeInOut(duration: 0.25)) {
                    if zoomed {
                        zoom = 1
                        moved = .zero
                    } else {
                        // What was clicked on comes to the middle.
                        let to: CGFloat = 2.5
                        let from = CGSize(
                            width: twice.location.x - size.width / 2, height: twice.location.y - size.height / 2
                        )
                        moved = bounded(
                            CGSize(width: -from.width * to, height: -from.height * to), zoom: to, in: size
                        )
                        zoom = to
                    }
                }
            case .second(let once):
                // The sides turn the page, the middle shows the bars.
                let place = zoomed ? 0.5 : once.location.x / max(size.width, 1)
                if place > 0.7 {
                    side(right: true)
                } else if place < 0.3 {
                    side(right: false)
                } else {
                    bars.toggle()
                }
            }
        }
    }

    private func pinch(_ size: CGSize) -> some Gesture {
        MagnifyGesture()
            .onChanged { value in
                let from = pinching ?? zoom
                pinching = from
                zoom(to: from * value.magnification, in: size)
            }
            .onEnded { _ in
                pinching = nil
                if !zoomed {
                    zoom = 1
                    moved = .zero
                }
            }
    }

    // A drag moves a page that is zoomed in on, and turns one that is not.
    private func drag(_ size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 10)
            .onChanged { value in
                guard zoomed else { return }
                let from = dragging ?? moved
                dragging = from
                moved = bounded(
                    CGSize(
                        width: from.width + value.translation.width,
                        height: from.height + value.translation.height
                    ),
                    zoom: zoom, in: size
                )
            }
            .onEnded { value in
                let began = dragging
                dragging = nil
                guard began == nil, !zoomed else { return }
                let far = value.translation.width
                if abs(far) > 60, abs(far) > abs(value.translation.height) {
                    // Dragged to the left, the page at the right comes in.
                    side(right: far < 0)
                }
            }
    }

    private func key(_ event: NSEvent) -> Bool {
        guard plain(event) else { return false }
        switch event.keyCode {
        case Key.left: side(right: false)
        case Key.right: side(right: true)
        case Key.space: turn(event.modifierFlags.contains(.shift) ? -1 : 1)
        case Key.down, Key.pageDown: turn(1)
        case Key.up, Key.pageUp: turn(-1)
        case Key.home: show(0)
        case Key.end: show(pages - 1)
        default: return false
        }
        return true
    }

    private func scrolled(_ event: NSEvent, in size: CGSize) -> Bool {
        let across = event.scrollingDeltaX
        let down = event.scrollingDeltaY
        if zoomed {
            moved = bounded(
                CGSize(width: moved.width + across, height: moved.height + down), zoom: zoom, in: size
            )
            return true
        }
        if event.phase.isEmpty, event.momentumPhase.isEmpty {
            // The wheel of a mouse: a page for every notch, but not faster than they can be seen.
            let now = Date()
            guard across != 0 || down != 0, now.timeIntervalSince(slide.last) > 0.2 else { return true }
            slide.last = now
            if abs(down) >= abs(across) {
                turn(down < 0 ? 1 : -1)
            } else {
                side(right: across < 0)
            }
            return true
        }
        // What the trackpad goes on telling after the fingers left it turns nothing.
        guard event.momentumPhase.isEmpty else { return true }
        if event.phase.contains(.began) {
            slide.far = 0
            slide.turned = false
        }
        slide.far += across
        if !slide.turned, abs(slide.far) > 60 {
            slide.turned = true
            // Slid to the left, the page at the right comes in.
            side(right: slide.far < 0)
        }
        return true
    }

    private var top: some View {
        HStack(spacing: 4) {
            CloseButton()
            VStack(alignment: .leading, spacing: 0) {
                Text(book.item.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                if let series = book.series {
                    Text(series).font(.caption2).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 4)
        .padding(.vertical, 4)
        .background(Color.black.opacity(0.6))
    }

    private var bottom: some View {
        VStack(spacing: 2) {
            if pages > 1 {
                // The slider runs the way the pages turn.
                Slider(
                    value: Binding(
                        get: { Double(book.rightToLeft ? pages - 1 - current : current) },
                        set: { value in
                            let to = min(max(Int(value.rounded()), 0), pages - 1)
                            show(book.rightToLeft ? pages - 1 - to : to)
                        }
                    ),
                    in: 0...Double(pages - 1)
                )
                .frame(maxWidth: 720)
            }
            Text(L("page_of", current + 1, pages)).font(.caption).monospacedDigit()
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
        .frame(maxWidth: .infinity)
        .background(Color.black.opacity(0.6))
    }
}

/// A page of a comic, as sharp as the window asks: the whole picture once it is zoomed in on.
private struct ComicPicture: View {
    let file: BookFile
    let index: Int
    /// How many dots wide the page shows.
    let across: Int
    let whole: Bool

    @State private var image: NSImage?
    /// The width of the picture that shows; 0 is the whole picture.
    @State private var best: UInt32?
    @State private var failed = false

    /// The width to ask the page in.
    private var width: UInt32 { whole ? 0 : pageWidth(across) }

    var body: some View {
        ZStack {
            if let image {
                Image(nsImage: image).resizable().interpolation(.high).aspectRatio(contentMode: .fit)
            } else if !failed {
                ProgressView().controlSize(.large).environment(\.colorScheme, .dark)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task(id: width) { await load(width) }
    }

    private func load(_ width: UInt32) async {
        // The whole picture does not make way for a smaller one.
        if let best, best == 0 || (width != 0 && width <= best) {
            return
        }
        guard across > 0 else { return }
        let path = try? await bridge.comicPage(
            file: file.id, nodeUrl: file.nodeUrl, index: UInt32(index), width: width
        )
        var read: NSImage?
        if let path {
            read = NSImage(contentsOfFile: path)
        }
        if Task.isCancelled {
            return
        }
        guard let read else {
            if image == nil, !whole {
                failed = true
            }
            return
        }
        best = width
        image = read
        failed = false
    }
}

// MARK: Epubs: the text of the book, a chapter at a time in a web view

/// The name a chapter tells the reader things under.
private let toldName = "girens"

/// Tells the reader how far down a chapter is scrolled, and where in it was
/// clicked: a web view of a Mac does not say so itself. A click on a link, and
/// one that ends selecting text, is not told.
private let tellScript =
    "(function(){var h=window.webkit.messageHandlers.\(toldName);var due=false;"
    + "function tell(){due=false;var e=document.scrollingElement||document.documentElement;"
    + "h.postMessage({scroll:window.scrollY,range:e.scrollHeight-window.innerHeight});}"
    + "function soon(){if(due)return;due=true;requestAnimationFrame(tell);}"
    + "window.addEventListener('scroll',soon,{passive:true});window.addEventListener('resize',soon);"
    + "document.addEventListener('click',function(c){var t=c.target;"
    + "while(t){if(t.localName==='a')return;t=t.parentElement;}"
    + "var s=window.getSelection();if(s&&!s.isCollapsed)return;"
    + "h.postMessage({x:c.clientX,y:c.clientY});});})()"

/// How far down a chapter can be scrolled and how long it is, in points.
private let sizesScript =
    "(function(){var e=document.scrollingElement||document.documentElement;"
    + "return [e.scrollHeight-window.innerHeight,e.scrollHeight];})()"

/// A column of text in the middle of a window, however wide that is, and room for the bars above and below it.
private let columnStyle =
    "html{scroll-padding-top:76px}"
    + "body{max-width:42em !important;margin:0 auto !important;padding:76px 24px 72px !important}"

private typealias Parts = (red: CGFloat, green: CGFloat, blue: CGFloat)

/// A colour as it looks now: call it where the appearance to look at is set.
private func parts(_ color: NSColor) -> Parts {
    guard let plain = color.usingColorSpace(.sRGB) else { return (0.5, 0.5, 0.5) }
    return (
        min(1, max(0, plain.redComponent)), min(1, max(0, plain.greenComponent)),
        min(1, max(0, plain.blueComponent))
    )
}

private func hex(_ color: Parts) -> String {
    String(
        format: "#%02X%02X%02X",
        Int(color.red * 255 + 0.5), Int(color.green * 255 + 0.5), Int(color.blue * 255 + 0.5)
    )
}

/// `color` laid over `back`, as thick as `part` says.
private func mixed(_ color: Parts, over back: Parts, _ part: CGFloat) -> Parts {
    (
        color.red * part + back.red * (1 - part),
        color.green * part + back.green * (1 - part),
        color.blue * part + back.blue * (1 - part)
    )
}

/// Passes on what a chapter tells, without the web view holding on to the reader.
private final class Told: NSObject, WKScriptMessageHandler {
    var heard: (([String: Any]) -> Void)?

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        if let body = message.body as? [String: Any] {
            heard?(body)
        }
    }
}

/// The text of a book that is open: the web view the chapter shows in, where
/// the user is in it, and the reading aloud.
@MainActor
private final class EpubPages: NSObject, ObservableObject, WKNavigationDelegate {
    private struct Place: Equatable {
        var chapter: Int
        var part: Int
    }

    let reading: Reading
    let book: EpubBook
    let web: WKWebView
    weak var model: AppModel?

    /// The chapter that shows.
    @Published private(set) var chapter: Int { didSet { moved() } }
    /// How far down the chapter the user is, from 0 to 1.
    @Published private(set) var within: Double { didSet { moved() } }
    @Published var bars = true
    /// The sentences of this chapter that come with sound; nil while that is being asked.
    @Published private(set) var spoken: [EpubSpoken]?
    /// Whether the book is being read aloud.
    @Published var speaking = false {
        didSet {
            if speaking != oldValue {
                speak()
            }
        }
    }

    /// The style of the reader, for the chapter that shows and the ones to come.
    var style = "" {
        didSet {
            if style != oldValue {
                run(restyle(style))
            }
        }
    }

    // Where to go in the chapter that is being opened: to a part of it, to
    // one of its blocks or to a place it names.
    private var wantedWithin: Double
    private var wantedBlock: Int?
    private var wantedFragment: String?
    /// Counts the chapters that were opened, for what waits on one of them.
    private var opened = 0
    /// The block that was at the top when it was last looked at.
    private var seen = 0
    /// The sentence that is being read aloud, to mark again in a chapter that just opened.
    private var marked: String?
    /// Which of `spoken` is being read; -1 before the first.
    private var sentence = -1
    /// What was last written down.
    private var saved: Place
    private var saving: Task<Void, Never>?
    private var asking: Task<Void, Never>?
    private var reader: Task<Void, Never>?
    private var settling: Task<Void, Never>?
    private let voice = Voice()
    private let told = Told()
    private var started = false

    private var chapters: [EpubChapter] { book.chapters }

    init(reading: Reading, book: EpubBook) {
        self.reading = reading
        self.book = book
        let chapters = book.chapters
        let kept = written(reading.book.location, kind: epubKind)
        let named = kept?["spine"].flatMap { $0.removingPercentEncoding }
            .flatMap { id in chapters.firstIndex { $0.id == id } }
        let count = Double(chapters.count)
        let whole = min(max((reading.book.progress ?? 0) * count, 0), count - 0.001)
        var chapter = 0
        var within = 0.0
        var block: Int?
        if reading.book.finished {
            // A book that was read to the end starts over.
        } else if let kept, let named {
            chapter = named
            if let scroll = kept["scroll"].flatMap({ Double($0) }) {
                within = scroll
            } else {
                block = kept["block"].flatMap { Int($0) }
            }
        } else {
            // Written down by another reader: the part of the book it was at.
            chapter = Int(whole)
            within = whole - Double(Int(whole))
        }
        self.chapter = chapter
        self.within = within
        wantedWithin = within
        wantedBlock = block
        saved = Place(chapter: chapter, part: Int((within * 200).rounded()))

        let files = BookFiles(file: reading.file)
        let settings = WKWebViewConfiguration()
        // The page of a book may move: a script of it reaches nothing but
        // the book itself.
        settings.setURLSchemeHandler(files, forURLScheme: bookScheme)
        // What the reader runs in a chapter is kept apart from the scripts
        // of the book, which so cannot tell the reader anything.
        let controller = settings.userContentController
        controller.addUserScript(WKUserScript(
            source: tellScript, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: .defaultClient
        ))
        controller.add(told, contentWorld: .defaultClient, name: toldName)
        web = WKWebView(frame: .zero, configuration: settings)
        super.init()
        files.style = { [weak self] in self?.style ?? "" }
        told.heard = { [weak self] body in self?.heard(body) }
        web.navigationDelegate = self
        web.underPageBackgroundColor = .windowBackgroundColor
        web.allowsLinkPreview = false
        web.allowsBackForwardNavigationGestures = false
        web.allowsMagnification = false
        // A book gets its own files and nothing from anywhere else.
        let rules = #"[{"trigger":{"url-filter":"^(https?|wss?|ftp)://"},"action":{"type":"block"}}]"#
        WKContentRuleListStore.default()?.compileContentRuleList(
            forIdentifier: "girens-book", encodedContentRuleList: rules
        ) { list, _ in
            if let list {
                controller.add(list)
            }
        }
    }

    /// Shows the chapter the user was in.
    func start() {
        if started {
            return
        }
        started = true
        load()
        askSpoken()
    }

    /// Writes down where the user is and lets go of the book.
    func close() {
        saving?.cancel()
        asking?.cancel()
        reader?.cancel()
        settling?.cancel()
        if now != saved {
            saved = now
            model?.readTo(reading, location: location(seen), progress: fraction)
        }
        voice.release()
        web.stopLoading()
    }

    /// How far in the book the user is, from 0 to 1.
    var fraction: Double {
        if chapter == chapters.count - 1, within >= 0.98 {
            return 1
        }
        return (Double(chapter) + clamped(within)) / Double(chapters.count)
    }

    private var now: Place {
        Place(chapter: chapter, part: Int((within * 200).rounded()))
    }

    private func location(_ block: Int) -> String {
        "\(epubKind);spine=\(encoded(chapters[chapter].id));block=\(block)"
            + String(format: ";pct=%.6f;scroll=%.4f", fraction, clamped(within))
    }

    /// Opens a chapter at its start, at a place in it or at a part of it.
    func open(_ index: Int, fragment: String? = nil, at: Double = 0) {
        let to = min(max(index, 0), chapters.count - 1)
        wantedWithin = at
        wantedBlock = nil
        wantedFragment = fragment
        within = at
        if to != chapter {
            chapter = to
            askSpoken()
        }
        load()
    }

    private func load() {
        opened += 1
        if let url = address(chapters[chapter].path, fragment: wantedFragment) {
            web.load(URLRequest(url: url))
        }
    }

    private func run(_ script: String) {
        web.evaluateJavaScript(script, completionHandler: nil)
    }

    /// The number a script answers.
    private func number(_ script: String) async -> Int? {
        await withCheckedContinuation { waiting in
            web.evaluateJavaScript(script) { answer, _ in
                waiting.resume(returning: (answer as? NSNumber)?.intValue)
            }
        }
    }

    /// How far down the chapter can be scrolled and how long it is, in points.
    private func sizes() async -> (range: Double, length: Double) {
        await withCheckedContinuation { waiting in
            web.evaluateJavaScript(sizesScript) { answer, _ in
                let numbers = (answer as? [NSNumber]) ?? []
                waiting.resume(
                    returning: numbers.count == 2 ? (numbers[0].doubleValue, numbers[1].doubleValue) : (0, 0)
                )
            }
        }
    }

    // Where the user is, written down a moment after they stopped scrolling.
    private func moved() {
        saving?.cancel()
        guard now != saved else { return }
        saving = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 1_500_000_000)
            guard let self, !Task.isCancelled else { return }
            let block = await self.number(firstBlockScript) ?? 0
            guard !Task.isCancelled else { return }
            self.seen = block
            self.saved = self.now
            self.model?.readTo(self.reading, location: self.location(block), progress: self.fraction)
        }
    }

    // MARK: The web view

    /// What the chapter told: how far it is scrolled, or where it was clicked.
    private func heard(_ body: [String: Any]) {
        if let x = (body["x"] as? NSNumber)?.doubleValue, let y = (body["y"] as? NSNumber)?.doubleValue {
            clicked(x, y)
            return
        }
        guard let scroll = (body["scroll"] as? NSNumber)?.doubleValue,
              let range = (body["range"] as? NSNumber)?.doubleValue else {
            return
        }
        // A chapter that is still being laid out has no length yet: where
        // the user is in it is found once it settled.
        guard range > Double(slack) else { return }
        let to = clamped(scroll / range)
        // Not every dot it moves is told to the screen around it.
        if abs(to - within) >= 0.0005 || ((to == 0 || to == 1) && to != within) {
            within = to
        }
    }

    /// Scrolls the chapter by a part of what the window shows of it.
    func scroll(by part: Double) {
        run("window.scrollBy({top:window.innerHeight*\(part),behavior:'smooth'})")
    }

    /// Scrolls the chapter to its start or to its end.
    func scroll(toEnd: Bool) {
        run("window.scrollTo(0,\(toEnd ? "(document.scrollingElement||document.documentElement).scrollHeight" : "0"))")
    }

    func webView(
        _ webView: WKWebView, decidePolicyFor action: WKNavigationAction
    ) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        let ofBook = url.scheme == bookScheme && url.host == bookHost
        if let frame = action.targetFrame, !frame.isMainFrame {
            return ofBook || url.scheme == "about" ? .allow : .cancel
        }
        // A link out of the book leads nowhere here.
        guard ofBook else { return .cancel }
        let path = bookPath(url)
        guard let index = chapters.firstIndex(where: { $0.path == path }) else { return .cancel }
        // Within the chapter the web view finds the place itself.
        if index == chapter {
            return .allow
        }
        let fragment = URLComponents(url: url, resolvingAgainstBaseURL: false)?.fragment
        DispatchQueue.main.async { [weak self] in
            self?.open(index, fragment: fragment)
        }
        return .cancel
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        run(restyle(style))
        if let marked {
            run(markedScript(marked))
        }
        settle(of: opened)
    }

    /// Goes to where the user was, once the chapter is long enough for it.
    private func settle(of chapter: Int) {
        settling?.cancel()
        settling = Task { [weak self] in
            var tries = 8
            while true {
                guard let self, !Task.isCancelled, chapter == self.opened else { return }
                if self.wantedFragment != nil {
                    self.wantedFragment = nil
                    return
                }
                if let block = self.wantedBlock {
                    self.wantedBlock = nil
                    self.run(toBlock(block))
                    return
                }
                let sizes = await self.sizes()
                guard !Task.isCancelled, chapter == self.opened else { return }
                if sizes.range <= Double(slack) {
                    // Not laid out yet, or a chapter that fits in the window: that one is read as it shows.
                    if tries > 0 {
                        tries -= 1
                        try? await Task.sleep(nanoseconds: 100_000_000)
                        continue
                    }
                    if sizes.length > 0 {
                        self.within = 1
                    }
                    return
                }
                let wanted = self.wantedWithin
                if wanted <= 0 {
                    return
                }
                self.wantedWithin = 0
                self.run("window.scrollTo(0,\(wanted * sizes.range))")
                return
            }
        }
    }

    private func clicked(_ x: Double, _ y: Double) {
        guard speaking, let lines = spoken, !lines.isEmpty else {
            bars.toggle()
            return
        }
        // While it reads aloud, a click on a sentence goes on from there.
        Task { [weak self] in
            guard let self else { return }
            let index = await self.number(spokenAt(lines, CGFloat(x), CGFloat(y))) ?? -1
            if lines.indices.contains(index), self.speaking {
                self.sentence = index
                self.speak()
            } else {
                self.bars.toggle()
            }
        }
    }

    // MARK: Reading aloud

    /// Whether this chapter has sentences to read aloud.
    var speaks: Bool {
        spoken?.isEmpty == false
    }

    private func askSpoken() {
        asking?.cancel()
        spoken = nil
        sentence = -1
        let path = chapters[chapter].readAloud
        let file = reading.file
        asking = Task { [weak self] in
            var lines: [EpubSpoken] = []
            if let path {
                lines = (try? await bridge.epubReadAloud(file: file.id, nodeUrl: file.nodeUrl, path: path)) ?? []
            }
            guard let self, !Task.isCancelled else { return }
            self.spoken = lines
            self.speak()
        }
        speak()
    }

    private func mark(_ fragment: String?) {
        marked = fragment
        run(markedScript(fragment))
    }

    /// Reads on, or stops reading, as things are now.
    private func speak() {
        reader?.cancel()
        reader = Task { [weak self] in
            await self?.read()
        }
    }

    private func read() async {
        if Task.isCancelled {
            return
        }
        guard speaking else {
            voice.pause()
            mark(nil)
            return
        }
        guard let lines = spoken else { return }
        if lines.isEmpty {
            // A chapter nobody reads: the reading stops at it.
            speaking = false
            return
        }
        // What else plays has to be quiet for it.
        model?.act { try await bridge.pause() }
        var index = sentence
        if !lines.indices.contains(index) {
            index = await number(firstSpoken(lines)) ?? 0
            if Task.isCancelled {
                return
            }
        }
        while index < lines.count {
            let line = lines[index]
            sentence = index
            mark(line.fragment)
            let plays = await voice.play(from: line.audioUrl, begin: Int64(line.beginMs))
            if Task.isCancelled {
                return
            }
            if !plays {
                speaking = false
                return
            }
            let end = Int64(line.endMs)
            while !voice.ended, end <= 0 || voice.at < end {
                do {
                    try await Task.sleep(nanoseconds: 40_000_000)
                } catch {
                    return
                }
            }
            index += 1
        }
        sentence = -1
        if chapter < chapters.count - 1 {
            open(chapter + 1)
        } else {
            speaking = false
        }
    }
}

/// The web view a chapter shows in.
private struct EpubWeb: NSViewRepresentable {
    let pages: EpubPages

    func makeNSView(context: Context) -> WKWebView {
        pages.web
    }

    func updateNSView(_ web: WKWebView, context: Context) {}
}

private struct EpubReader: View {
    let reading: Reading
    @State private var book: EpubBook?
    @State private var failed = false

    var body: some View {
        Group {
            if let book, !book.chapters.isEmpty {
                EpubText(reading: reading, book: book)
            } else if failed || book != nil {
                ReaderNotice(text: L("cannot_read"))
            } else {
                ReaderNotice(text: nil)
            }
        }
        .task {
            let file = reading.file
            do {
                book = try await bridge.epubOpen(file: file.id, nodeUrl: file.nodeUrl)
            } catch is CancellationError {
            } catch {
                failed = true
            }
        }
    }
}

private struct EpubText: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.colorScheme) private var scheme
    @Environment(\.scenePhase) private var phase
    @StateObject private var pages: EpubPages
    /// How large the text is, in parts of a hundred of what the book says.
    @AppStorage("reader.text") private var percent = 100
    @State private var contents = false

    let reading: Reading
    let book: EpubBook

    @MainActor
    init(reading: Reading, book: EpubBook) {
        self.reading = reading
        self.book = book
        _pages = StateObject(wrappedValue: EpubPages(reading: reading, book: book))
    }

    private var chapters: [EpubChapter] { book.chapters }

    private var style: String {
        var made = ""
        let size = min(max(percent, 70), 220)
        // The colours of the system are asked as the window shows them: light or dark.
        let look = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua) ?? NSApp.effectiveAppearance
        look.performAsCurrentDrawingAppearance {
            let back = parts(.windowBackgroundColor)
            let text = parts(.labelColor)
            let link = parts(.controlAccentColor)
            made = styleOf(
                text: hex(text), back: hex(back), link: hex(link), mark: hex(mixed(link, over: back, 0.3)),
                onMark: hex(text), percent: size
            )
        }
        return made + columnStyle
    }

    var body: some View {
        ZStack {
            Color.pageBackground.ignoresSafeArea()
            EpubWeb(pages: pages).ignoresSafeArea(.container, edges: .bottom)
            if pages.bars {
                VStack(spacing: 0) {
                    top
                    Spacer(minLength: 0)
                    bottom
                }
                .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.2), value: pages.bars)
        .background(WindowEvents(onKey: { key($0) }, onScroll: { _ in false }))
        .onAppear {
            pages.model = model
            pages.style = style
            pages.start()
        }
        .onDisappear { pages.close() }
        .onChange(of: style) { _, new in pages.style = new }
        // A book is read aloud to someone who looks at it.
        .onChange(of: phase) { _, new in
            if new == .background {
                pages.speaking = false
            }
        }
        .sheet(isPresented: $contents) { list }
    }

    // The keys scroll the chapter whatever in the window has the keyboard,
    // and the arrows to the sides go from chapter to chapter.
    private func key(_ event: NSEvent) -> Bool {
        guard plain(event) else { return false }
        switch event.keyCode {
        case Key.left:
            if pages.chapter > 0 {
                pages.open(pages.chapter - 1)
            }
        case Key.right:
            if pages.chapter < chapters.count - 1 {
                pages.open(pages.chapter + 1)
            }
        case Key.space: pages.scroll(by: event.modifierFlags.contains(.shift) ? -0.85 : 0.85)
        case Key.pageDown: pages.scroll(by: 0.85)
        case Key.pageUp: pages.scroll(by: -0.85)
        case Key.down: pages.scroll(by: 0.1)
        case Key.up: pages.scroll(by: -0.1)
        case Key.home: pages.scroll(toEnd: false)
        case Key.end: pages.scroll(toEnd: true)
        default: return false
        }
        return true
    }

    private func size(_ to: Int) {
        percent = min(max(to, 70), 220)
    }

    private func icon(_ name: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: name).frame(width: 36, height: 40).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(label)
    }

    private var top: some View {
        HStack(spacing: 0) {
            CloseButton()
            Text(book.title ?? reading.book.item.title)
                .font(.headline)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            if chapters.contains(where: { $0.readAloud != nil }) {
                icon(
                    pages.speaking ? "pause.fill" : "play.fill",
                    L(pages.speaking ? "pause_reading_aloud" : "read_aloud")
                ) {
                    pages.speaking.toggle()
                }
                .disabled(!pages.speaking && !pages.speaks)
            }
            icon("textformat.size.smaller", L("smaller_text")) { size(percent - 10) }
                .disabled(percent <= 70)
            icon("textformat.size.larger", L("larger_text")) { size(percent + 10) }
                .disabled(percent >= 220)
            icon("list.bullet", L("contents")) { contents = true }
        }
        .padding(.horizontal, 4)
        .background(.bar)
    }

    private var bottom: some View {
        HStack(spacing: 8) {
            Button(L("previous")) { pages.open(pages.chapter - 1) }
                .disabled(pages.chapter <= 0)
            Text(
                L("chapter_of", pages.chapter + 1, chapters.count) + " • "
                    + String(Int((pages.fraction * 100).rounded())) + "%"
            )
            .font(.caption)
            .monospacedDigit()
            .lineLimit(1)
            .frame(maxWidth: .infinity)
            Button(L("next")) { pages.open(pages.chapter + 1) }
                .disabled(pages.chapter >= chapters.count - 1)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.bar)
    }

    private var list: some View {
        VStack(spacing: 0) {
            Text(L("contents")).font(.headline).padding(12)
            Divider()
            List {
                if book.contents.isEmpty {
                    // A book that lists nothing still has its chapters.
                    ForEach(chapters.indices, id: \.self) { index in
                        line(L("chapter_number", index + 1), depth: 0, here: index == pages.chapter) {
                            pages.open(index)
                        }
                    }
                } else {
                    ForEach(Array(book.contents.enumerated()), id: \.offset) { _, entry in
                        let index = chapters.firstIndex { $0.path == entry.path }
                        line(
                            entry.title,
                            depth: Int(entry.depth),
                            here: index == pages.chapter && entry.fragment == nil
                        ) {
                            if let index {
                                pages.open(index, fragment: entry.fragment)
                            }
                        }
                    }
                }
            }
            .listStyle(.plain)
            Divider()
            HStack {
                Spacer()
                // Escape closes the list, and not the book under it.
                Button(L("close")) { contents = false }.keyboardShortcut(.cancelAction)
            }
            .padding(12)
        }
        .frame(minWidth: 420, idealWidth: 460, minHeight: 420, idealHeight: 560)
    }

    private func line(_ title: String, depth: Int, here: Bool, action: @escaping () -> Void) -> some View {
        Button {
            contents = false
            action()
        } label: {
            Text(title)
                .fontWeight(here ? .bold : .regular)
                .foregroundStyle(here ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                .lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, CGFloat(16 * min(max(depth, 0), 4)))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
#endif
