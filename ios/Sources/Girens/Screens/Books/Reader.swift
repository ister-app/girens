#if os(iOS)
import AVFoundation
import Combine
import SwiftUI
import UIKit
import WebKit

/// A book that fills the screen: its text, or its pages as pictures.
struct ReaderScreen: View {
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
        // The screen stays on over a page that takes a while.
        .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
        .onDisappear { UIApplication.shared.isIdleTimerDisabled = false }
    }
}

/// What shows in place of a book that is being opened (no text) or cannot be.
private struct ReaderNotice: View {
    @EnvironmentObject private var model: AppModel
    let text: String?

    var body: some View {
        ZStack {
            Color(.systemBackground).ignoresSafeArea()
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
            Image(systemName: "xmark").font(.body.weight(.semibold)).frame(width: 44, height: 44)
        }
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

private struct ComicPages: View {
    @EnvironmentObject private var model: AppModel
    let reading: Reading
    let pages: Int
    private let start: Int

    @State private var current: Int
    /// Not every page that is leafed past is written down.
    @State private var saved: Int
    @State private var bars = true
    @State private var pager = ComicPagerHandle()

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
        self.start = start
        _current = State(initialValue: start)
        _saved = State(initialValue: start)
    }

    private var book: BookInfo { reading.book }

    private func save(_ page: Int) {
        let fraction = Double(page + 1) / Double(pages)
        model.readTo(
            reading,
            location: comicKind + String(format: ";page=%d;pct=%.6f", page, fraction),
            progress: fraction
        )
    }

    private func turn(_ by: Int) {
        pager.show(min(max(current + by, 0), pages - 1), animated: true)
    }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            ComicPager(
                file: reading.file,
                pages: pages,
                rightToLeft: book.rightToLeft,
                start: start,
                handle: pager,
                onPage: { current = $0 },
                onTap: { place in
                    // The sides turn the page, the middle shows the bars.
                    let forward = book.rightToLeft ? place < 0.3 : place > 0.7
                    let backward = book.rightToLeft ? place > 0.7 : place < 0.3
                    if forward {
                        turn(1)
                    } else if backward {
                        turn(-1)
                    } else {
                        bars.toggle()
                    }
                }
            )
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
        .statusBarHidden(!bars)
        .persistentSystemOverlays(bars ? .automatic : .hidden)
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
        .padding(.bottom, 4)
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
                            let page = book.rightToLeft ? pages - 1 - to : to
                            if page != current {
                                pager.show(page, animated: false)
                            }
                        }
                    ),
                    in: 0...Double(pages - 1),
                    step: 1
                )
            }
            Text(L("page_of", current + 1, pages)).font(.caption).monospacedDigit()
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
        .frame(maxWidth: .infinity)
        .background(Color.black.opacity(0.6))
    }
}

/// How the screen around the pages turns them.
private final class ComicPagerHandle {
    weak var coordinator: ComicPager.Coordinator?

    func show(_ page: Int, animated: Bool) {
        coordinator?.show(page, animated: animated)
    }
}

/// The pages of a comic next to each other, one on the screen at a time.
private struct ComicPager: UIViewControllerRepresentable {
    let file: BookFile
    let pages: Int
    let rightToLeft: Bool
    let start: Int
    let handle: ComicPagerHandle
    /// Tells which page shows.
    let onPage: (Int) -> Void
    /// Tells where across a page it was tapped, from 0 at the left to 1 at the right.
    let onTap: (CGFloat) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    func makeUIViewController(context: Context) -> UIPageViewController {
        let pager = UIPageViewController(
            transitionStyle: .scroll, navigationOrientation: .horizontal, options: [.interPageSpacing: 8]
        )
        pager.view.backgroundColor = .black
        pager.dataSource = context.coordinator
        pager.delegate = context.coordinator
        context.coordinator.pager = pager
        handle.coordinator = context.coordinator
        if let first = context.coordinator.page(start) {
            pager.setViewControllers([first], direction: .forward, animated: false)
        }
        return pager
    }

    func updateUIViewController(_ pager: UIPageViewController, context: Context) {
        context.coordinator.parent = self
        handle.coordinator = context.coordinator
    }

    final class Coordinator: NSObject, UIPageViewControllerDataSource, UIPageViewControllerDelegate {
        var parent: ComicPager
        weak var pager: UIPageViewController?
        /// Whether a page is being turned to: another turn waits for it.
        private var turning = false

        init(_ parent: ComicPager) {
            self.parent = parent
        }

        private var shown: ComicPage? {
            pager?.viewControllers?.first as? ComicPage
        }

        func page(_ index: Int) -> ComicPage? {
            guard index >= 0, index < parent.pages else { return nil }
            let page = ComicPage(file: parent.file, index: index)
            page.onTap = { [weak self] place in self?.parent.onTap(place) }
            page.onZoom = { [weak self, weak page] zoomed in
                // A drag moves a page that is zoomed in on, and not the row of pages.
                guard let self, let page, page === self.shown else { return }
                self.slides(!zoomed)
            }
            return page
        }

        /// Whether a drag goes to the next page.
        private func slides(_ slides: Bool) {
            for view in pager?.view.subviews ?? [] {
                (view as? UIScrollView)?.isScrollEnabled = slides
            }
        }

        // The page before is the one at the left, which is the next of a
        // book that reads from right to left.
        func pageViewController(
            _ pager: UIPageViewController, viewControllerBefore shown: UIViewController
        ) -> UIViewController? {
            guard let index = (shown as? ComicPage)?.index else { return nil }
            return page(parent.rightToLeft ? index + 1 : index - 1)
        }

        func pageViewController(
            _ pager: UIPageViewController, viewControllerAfter shown: UIViewController
        ) -> UIViewController? {
            guard let index = (shown as? ComicPage)?.index else { return nil }
            return page(parent.rightToLeft ? index - 1 : index + 1)
        }

        func pageViewController(
            _ pager: UIPageViewController,
            didFinishAnimating finished: Bool,
            previousViewControllers: [UIViewController],
            transitionCompleted completed: Bool
        ) {
            guard completed else { return }
            for left in previousViewControllers {
                (left as? ComicPage)?.fit()
            }
            slides(true)
            if let shown {
                parent.onPage(shown.index)
            }
        }

        func show(_ index: Int, animated: Bool) {
            guard let pager, let shown, index != shown.index, let next = page(index) else { return }
            if animated {
                if turning {
                    return
                }
                turning = true
            }
            // Forward comes in from the right.
            let forward = (index > shown.index) != parent.rightToLeft
            pager.setViewControllers([next], direction: forward ? .forward : .reverse, animated: animated) {
                [weak self] _ in
                if animated {
                    self?.turning = false
                }
            }
            slides(true)
            parent.onPage(index)
        }
    }
}

/// A page of a comic, to pinch and double tap into.
private final class ComicPage: UIViewController, UIScrollViewDelegate {
    let file: BookFile
    let index: Int
    var onTap: ((CGFloat) -> Void)?
    /// Tells whether the page is zoomed in on.
    var onZoom: ((Bool) -> Void)?

    private let scroll = UIScrollView()
    private let picture = UIImageView()
    private let waiting = UIActivityIndicatorView(style: .large)
    /// The size the picture was laid out for.
    private var laidOut = CGSize.zero
    /// The widths that were asked for; 0 is the whole picture.
    private var asked: Set<UInt32> = []
    /// The width of the picture that shows.
    private var best: UInt32?
    private var zoomed = false

    init(file: BookFile, index: Int) {
        self.file = file
        self.index = index
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("Not made from a file")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        scroll.frame = view.bounds
        scroll.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        scroll.delegate = self
        scroll.minimumZoomScale = 1
        scroll.maximumZoomScale = 6
        scroll.showsHorizontalScrollIndicator = false
        scroll.showsVerticalScrollIndicator = false
        scroll.contentInsetAdjustmentBehavior = .never
        view.addSubview(scroll)
        picture.contentMode = .scaleAspectFit
        scroll.addSubview(picture)
        waiting.color = .white
        waiting.hidesWhenStopped = true
        waiting.autoresizingMask = [
            .flexibleLeftMargin, .flexibleRightMargin, .flexibleTopMargin, .flexibleBottomMargin,
        ]
        view.addSubview(waiting)
        waiting.startAnimating()

        let twice = UITapGestureRecognizer(target: self, action: #selector(tappedTwice(_:)))
        twice.numberOfTapsRequired = 2
        scroll.addGestureRecognizer(twice)
        let once = UITapGestureRecognizer(target: self, action: #selector(tappedOnce(_:)))
        once.require(toFail: twice)
        scroll.addGestureRecognizer(once)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        waiting.center = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
        let size = scroll.bounds.size
        if size != laidOut, size.width > 0, size.height > 0 {
            laidOut = size
            scroll.zoomScale = 1
            picture.frame = CGRect(origin: .zero, size: size)
            scroll.contentSize = size
            load(whole: false)
        }
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // Once more for a picture that did not come.
        if laidOut != .zero, picture.image == nil {
            load(whole: false)
        }
    }

    /// Shows the whole page again.
    func fit() {
        if isViewLoaded, scroll.zoomScale != 1 {
            scroll.setZoomScale(1, animated: false)
        }
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? {
        picture
    }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        let now = scrollView.zoomScale > 1.01
        if now != zoomed {
            zoomed = now
            onZoom?(now)
            if now {
                // Zoomed in on, every dot of the page counts.
                load(whole: true)
            }
        }
    }

    @objc private func tappedOnce(_ tap: UITapGestureRecognizer) {
        if zoomed {
            onTap?(0.5)
        } else {
            onTap?(tap.location(in: view).x / max(view.bounds.width, 1))
        }
    }

    @objc private func tappedTwice(_ tap: UITapGestureRecognizer) {
        if scroll.zoomScale > 1.01 {
            scroll.setZoomScale(1, animated: true)
        } else {
            let at = tap.location(in: picture)
            let size = CGSize(width: scroll.bounds.width / 2.5, height: scroll.bounds.height / 2.5)
            scroll.zoom(
                to: CGRect(x: at.x - size.width / 2, y: at.y - size.height / 2, width: size.width, height: size.height),
                animated: true
            )
        }
    }

    private func load(whole: Bool) {
        let dots = view.window?.screen.scale ?? traitCollection.displayScale
        let across = Int(laidOut.width * max(dots, 1))
        guard across > 0 else { return }
        let width: UInt32 = whole ? 0 : pageWidth(across)
        guard !asked.contains(width) else { return }
        asked.insert(width)
        let file = self.file
        let index = self.index
        Task { @MainActor [weak self] in
            let path = try? await bridge.comicPage(
                file: file.id, nodeUrl: file.nodeUrl, index: UInt32(index), width: width
            )
            var image: UIImage?
            if let path {
                image = await Task.detached(priority: .userInitiated) {
                    UIImage(contentsOfFile: path)?.preparingForDisplay()
                }.value
            }
            guard let self else { return }
            guard let image else {
                self.asked.remove(width)
                if self.picture.image == nil, !whole {
                    self.waiting.stopAnimating()
                }
                return
            }
            // The whole picture does not make way for a smaller one.
            if let best = self.best, best == 0 || (width != 0 && width < best) {
                return
            }
            self.best = width
            self.picture.image = image
            self.waiting.stopAnimating()
        }
    }
}

// MARK: Epubs: the text of the book, a chapter at a time in a web view

private func parts(_ color: UIColor) -> (red: CGFloat, green: CGFloat, blue: CGFloat) {
    var red: CGFloat = 0
    var green: CGFloat = 0
    var blue: CGFloat = 0
    var alpha: CGFloat = 0
    color.getRed(&red, green: &green, blue: &blue, alpha: &alpha)
    return (min(1, max(0, red)), min(1, max(0, green)), min(1, max(0, blue)))
}

private func hex(_ color: UIColor) -> String {
    let (red, green, blue) = parts(color)
    return String(format: "#%02X%02X%02X", Int(red * 255 + 0.5), Int(green * 255 + 0.5), Int(blue * 255 + 0.5))
}

/// `color` laid over `back`, as thick as `part` says.
private func mixed(_ color: UIColor, over back: UIColor, _ part: CGFloat) -> UIColor {
    let (over, under) = (parts(color), parts(back))
    return UIColor(
        red: over.red * part + under.red * (1 - part),
        green: over.green * part + under.green * (1 - part),
        blue: over.blue * part + under.blue * (1 - part),
        alpha: 1
    )
}


/// The text of a book that is open: the web view the chapter shows in, where
/// the user is in it, and the reading aloud.
@MainActor
private final class EpubPages: NSObject, ObservableObject, WKNavigationDelegate, UIScrollViewDelegate,
    UIGestureRecognizerDelegate
{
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
    private let voice = Voice()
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
        settings.allowsInlineMediaPlayback = true
        settings.dataDetectorTypes = []
        settings.userContentController.addUserScript(
            WKUserScript(source: viewportScript, injectionTime: .atDocumentEnd, forMainFrameOnly: true)
        )
        web = WKWebView(frame: .zero, configuration: settings)
        super.init()
        files.style = { [weak self] in self?.style ?? "" }
        web.navigationDelegate = self
        web.scrollView.delegate = self
        web.isOpaque = false
        web.backgroundColor = .systemBackground
        web.scrollView.backgroundColor = .systemBackground
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.scrollView.showsHorizontalScrollIndicator = false
        web.allowsLinkPreview = false
        web.allowsBackForwardNavigationGestures = false
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        tap.delegate = self
        web.addGestureRecognizer(tap)
        // A book gets its own files and nothing from anywhere else.
        let rules = #"[{"trigger":{"url-filter":"^(https?|wss?|ftp)://"},"action":{"type":"block"}}]"#
        let controller = settings.userContentController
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

    /// How far down a chapter can be scrolled, in points.
    private var range: CGFloat {
        web.scrollView.contentSize.height - web.scrollView.bounds.height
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

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        // A chapter that is still being laid out has no length yet: where
        // the user is in it is found once it settled.
        let range = self.range
        guard range > slack else { return }
        let to = clamped(Double(scrollView.contentOffset.y / range))
        // Not every dot it moves is told to the screen around it.
        if abs(to - within) >= 0.0005 || ((to == 0 || to == 1) && to != within) {
            within = to
        }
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
        settle(8, of: opened)
    }

    /// Goes to where the user was, once the chapter is long enough for it.
    private func settle(_ tries: Int, of chapter: Int) {
        guard chapter == opened else { return }
        if wantedFragment != nil {
            wantedFragment = nil
            return
        }
        if let block = wantedBlock {
            wantedBlock = nil
            run(toBlock(block))
            return
        }
        let wanted = wantedWithin
        let range = self.range
        if range <= slack {
            // Not laid out yet, or a chapter that fits on the screen: that one is read as it shows.
            if tries > 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in
                    self?.settle(tries - 1, of: chapter)
                }
            } else if web.scrollView.contentSize.height > 0 {
                within = 1
            }
            return
        }
        if wanted <= 0 {
            return
        }
        wantedWithin = 0
        web.scrollView.setContentOffset(CGPoint(x: 0, y: CGFloat(wanted) * range), animated: false)
    }

    func gestureRecognizer(
        _ recognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
    ) -> Bool {
        true
    }

    @objc private func tapped(_ tap: UITapGestureRecognizer) {
        guard speaking, let lines = spoken, !lines.isEmpty else {
            bars.toggle()
            return
        }
        // While it reads aloud, a tap on a sentence goes on from there.
        let at = tap.location(in: web)
        Task { [weak self] in
            guard let self else { return }
            let index = await self.number(spokenAt(lines, at.x, at.y)) ?? -1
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
private struct EpubWeb: UIViewRepresentable {
    let pages: EpubPages

    func makeUIView(context: Context) -> WKWebView {
        pages.web
    }

    func updateUIView(_ web: WKWebView, context: Context) {}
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
        let traits = UITraitCollection(userInterfaceStyle: scheme == .dark ? .dark : .light)
        let back = UIColor.systemBackground.resolvedColor(with: traits)
        let text = UIColor.label.resolvedColor(with: traits)
        let link = UIColor(girensYellow).resolvedColor(with: traits)
        return styleOf(
            text: hex(text), back: hex(back), link: hex(link), mark: hex(mixed(link, over: back, 0.3)),
            onMark: hex(text), percent: min(max(percent, 70), 220)
        )
    }

    var body: some View {
        ZStack {
            Color(.systemBackground).ignoresSafeArea()
            // Under the bars and to the bottom of the screen, but not under
            // what is cut out of the top of it.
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
        .statusBarHidden(!pages.bars)
        .persistentSystemOverlays(pages.bars ? .automatic : .hidden)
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

    private func size(_ to: Int) {
        percent = min(max(to, 70), 220)
    }

    private func icon(_ name: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: name).frame(width: 40, height: 44)
        }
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
        NavigationStack {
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
            .navigationTitle(L("contents"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("close")) { contents = false }
                }
            }
        }
        .presentationDetents([.medium, .large])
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
