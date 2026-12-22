import AVFoundation
import Combine
import SwiftUI
import WebKit

// What the reader of the iPhone and the one of the Mac share: how a place in
// a book is written down, the files of a book for a web view, the scripts
// that run in a chapter and the sound of a book that is read aloud.

extension AppModel {
    /// Writes down where the user is in a book; the lists then show it.
    func readTo(_ reading: Reading, location: String, progress: Double) {
        change { try await bridge.setReadingProgress(item: reading.book.item.id, location: location, progress: progress) }
    }
}

/// The values of a position a reader wrote down as `<kind>;key=value;…`, when it is of this kind.
func written(_ location: String?, kind: String) -> [String: String]? {
    guard let location, location.hasPrefix(kind + ";") else { return nil }
    var values: [String: String] = [:]
    for part in location.dropFirst(kind.count + 1).split(separator: ";") {
        guard let at = part.firstIndex(of: "="), at != part.startIndex else { continue }
        values[String(part[..<at])] = String(part[part.index(after: at)...])
    }
    return values
}

func clamped(_ value: Double) -> Double {
    min(1, max(0, value))
}

// MARK: Comics

let comicKind = "ister-comic:v1"

/// The widths a page is asked in, so that what was fetched is found again.
func pageWidth(_ across: Int) -> UInt32 {
    UInt32([480, 720, 1080, 1440, 2160].first { $0 >= across } ?? 0)
}

// MARK: Epubs

let epubKind = "ister:v1"

/// The made-up place the files of the book are asked at; nothing else is let through.
let bookScheme = "girens-book"
let bookHost = "book"

/// What counts as a block of text, to name a place in a chapter by.
let blocks = "p,h1,h2,h3,h4,h5,h6,li,blockquote,pre,figure,table"

/// What a page of the book may fetch: the book, and nothing from anywhere else.
let bookPolicy = "default-src \(bookScheme): data: blob: 'unsafe-inline' 'unsafe-eval'"

/// How wide a chapter is laid out: as wide as the screen, and not to pinch.
let bookViewport = "width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no"

func mime(_ path: String) -> String {
    switch (path as NSString).pathExtension.lowercased() {
    case "xhtml", "xht": return "application/xhtml+xml"
    case "html", "htm": return "text/html"
    case "css": return "text/css"
    case "js": return "text/javascript"
    case "svg": return "image/svg+xml"
    case "jpg", "jpeg": return "image/jpeg"
    case "png": return "image/png"
    case "gif": return "image/gif"
    case "webp": return "image/webp"
    case "ttf": return "font/ttf"
    case "otf": return "font/otf"
    case "woff": return "font/woff"
    case "woff2": return "font/woff2"
    case "mp3": return "audio/mpeg"
    case "m4a", "mp4": return "audio/mp4"
    case "ncx", "opf", "xml", "smil": return "application/xml"
    default: return "application/octet-stream"
    }
}

let unreserved = CharacterSet(
    charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.~!*'()"
)

func encoded(_ text: String) -> String {
    text.addingPercentEncoding(withAllowedCharacters: unreserved) ?? text
}

/// The address a file of the book is asked at.
func address(_ path: String, fragment: String? = nil) -> URL? {
    let escaped = path.split(separator: "/", omittingEmptySubsequences: false)
        .map { encoded(String($0)) }
        .joined(separator: "/")
    return URL(string: "\(bookScheme)://\(bookHost)/\(escaped)" + (fragment.map { "#" + encoded($0) } ?? ""))
}

/// The path in the book an address asks for.
func bookPath(_ url: URL) -> String {
    var path = url.path
    while path.hasPrefix("/") {
        path.removeFirst()
    }
    return path
}

/// A text as a script can read it.
func quoted<T: Encodable>(_ value: T) -> String {
    (try? JSONEncoder().encode(value)).flatMap { String(data: $0, encoding: .utf8) } ?? "null"
}

/// Marks the sentence that is being read aloud, and brings it on the screen; nil marks none.
func markedScript(_ fragment: String?) -> String {
    var script = "(function(){var o=document.querySelectorAll('.girens-spoken');"
        + "for(var i=0;i<o.length;i++)o[i].classList.remove('girens-spoken');"
    if let fragment {
        script += "var e=document.getElementById(\(quoted(fragment)));if(e){e.classList.add('girens-spoken');"
            + "var r=e.getBoundingClientRect();"
            + "if(r.top<130||r.bottom>window.innerHeight-110)e.scrollIntoView({block:'center',behavior:'smooth'});}"
    }
    return script + "})()"
}

/// Which of the sentences that are read aloud is at a place on the screen; -1 for none.
func spokenAt(_ spoken: [EpubSpoken], _ x: CGFloat, _ y: CGFloat) -> String {
    "(function(){var ids=\(quoted(spoken.map(\.fragment)));"
        + "var e=document.elementFromPoint(\(Double(x)),\(Double(y)));"
        + "while(e){if(e.id){var i=ids.indexOf(e.id);if(i>=0)return i}e=e.parentElement}return -1})()"
}

/// Which of the sentences that are read aloud is the first on the screen.
func firstSpoken(_ spoken: [EpubSpoken]) -> String {
    "(function(){var ids=\(quoted(spoken.map(\.fragment)));for(var i=0;i<ids.length;i++){"
        + "var e=document.getElementById(ids[i]);"
        + "if(e&&e.getBoundingClientRect().bottom>130)return i;}return 0;})()"
}

/// The style of the reader; the colours as a style sheet writes them.
func styleOf(text: String, back: String, link: String, mark: String, onMark: String, percent: Int) -> String {
    "html{font-size:\(percent)% !important;-webkit-text-size-adjust:100% !important;"
        + "background:\(back) !important;scroll-padding-top:112px}"
        + "body{background:\(back) !important;color:\(text) !important;"
        + "margin:0 !important;padding:112px 20px 96px !important;line-height:1.55;overflow-wrap:break-word}"
        + "p,div,span,li,td,th,h1,h2,h3,h4,h5,h6,blockquote{color:\(text) !important;"
        + "background-color:transparent !important}"
        + "a,a *{color:\(link) !important}"
        + ".girens-spoken,.girens-spoken *{background-color:\(mark) !important;color:\(onMark) !important}"
        + "img,svg,video{max-width:100% !important;height:auto !important}"
}

/// Puts the style of the reader in a chapter before it is shown, so that it never shows without.
func styled(_ bytes: Data, style: String) -> Data {
    guard let text = String(data: bytes, encoding: .utf8),
          let at = text.range(of: "</head>", options: .caseInsensitive) else {
        return bytes
    }
    let added = "<meta name=\"viewport\" content=\"\(bookViewport)\"/><style id=\"girens-style\">\(style)</style>"
    return Data((text[..<at.lowerBound] + added + text[at.lowerBound...]).utf8)
}

func restyle(_ style: String) -> String {
    "(function(){var s=document.getElementById('girens-style');"
        + "if(!s){s=document.createElementNS('http://www.w3.org/1999/xhtml','style');s.id='girens-style';"
        + "(document.head||document.documentElement).appendChild(s);}"
        + "s.textContent='\(style.replacingOccurrences(of: "'", with: "\\'"))';})()"
}

/// Has a chapter that says nothing of it laid out as wide as the screen.
let viewportScript =
    "(function(){if(document.querySelector('meta[name=viewport]'))return;"
    + "var m=document.createElementNS('http://www.w3.org/1999/xhtml','meta');m.setAttribute('name','viewport');"
    + "m.setAttribute('content','\(bookViewport)');(document.head||document.documentElement).appendChild(m);})()"

let firstBlockScript =
    "(function(){var b=document.querySelectorAll('\(blocks)');"
    + "for(var i=0;i<b.length;i++){if(b[i].getBoundingClientRect().bottom>1)return i;}return 0;})()"

func toBlock(_ index: Int) -> String {
    "(function(){var b=document.querySelectorAll('\(blocks)');if(b[\(index)])b[\(index)].scrollIntoView();})()"
}

/// Fewer points than this to scroll is a chapter that fits on the screen: rounding leaves a few.
let slack: CGFloat = 24

/// Gives the web view the files of the book, each as the core reads it.
final class BookFiles: NSObject, WKURLSchemeHandler {
    let file: BookFile
    /// The style of the reader as it is now.
    var style: () -> String = { "" }
    /// What is being fetched and was not called off.
    private var going: Set<ObjectIdentifier> = []

    init(file: BookFile) {
        self.file = file
    }

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, url.host == bookHost else {
            task.didFailWithError(URLError(.badURL))
            return
        }
        let id = ObjectIdentifier(task)
        going.insert(id)
        let path = bookPath(url)
        let file = self.file
        Task { @MainActor [weak self] in
            let read = try? await bridge.epubResource(file: file.id, nodeUrl: file.nodeUrl, path: path)
            // A task that was called off may not be told anything any more.
            guard let self, self.going.remove(id) != nil else { return }
            guard var bytes = read else {
                task.didFailWithError(URLError(.fileDoesNotExist))
                return
            }
            let kind = mime(path)
            let page = kind == "application/xhtml+xml" || kind == "text/html"
            if page {
                bytes = styled(bytes, style: self.style())
            }
            let headers = [
                "Content-Type": page || kind.hasPrefix("text/") ? kind + "; charset=utf-8" : kind,
                "Content-Length": String(bytes.count),
                "Content-Security-Policy": bookPolicy,
                "Cache-Control": "no-store",
            ]
            guard let response = HTTPURLResponse(
                url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers
            ) else {
                task.didFailWithError(URLError(.unknown))
                return
            }
            task.didReceive(response)
            task.didReceive(bytes)
            task.didFinish()
        }
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {
        going.remove(ObjectIdentifier(task))
    }
}

/// The sound of a book that is read aloud. It plays from a place in a file
/// and is asked where it is; when to stop or go on is for whoever knows the
/// sentences.
@MainActor
final class Voice {
    private var player: AVPlayer?
    private var url: String?
    private var watching: [NSObjectProtocol] = []

    /// Whether the file was played to its end.
    private(set) var ended = false

    /// Where it is in the file, in milliseconds.
    var at: Int64 {
        guard let seconds = player?.currentTime().seconds, seconds.isFinite else { return 0 }
        return Int64(seconds * 1000)
    }

    /// Plays `from` from `begin` on; false when that cannot be played.
    func play(from: String, begin: Int64) async -> Bool {
        ended = false
        if let going = player, url == from {
            // The next sentence mostly starts where the last one stopped.
            if abs(at - begin) > 400 {
                await seek(going, to: begin)
            }
            if going.rate == 0 {
                going.play()
            }
            return true
        }
        release()
        // A book that is kept is a file, another is asked of the server.
        guard let address = from.hasPrefix("/") ? URL(fileURLWithPath: from) : URL(string: from) else {
            return false
        }
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .spokenAudio)
        try? session.setActive(true)
        #endif
        let item = AVPlayerItem(url: address)
        let made = AVPlayer(playerItem: item)
        var ready = false
        for await status in item.publisher(for: \.status).values {
            if status == .readyToPlay {
                ready = true
                break
            }
            if status == .failed {
                break
            }
        }
        if !ready || Task.isCancelled {
            return false
        }
        let center = NotificationCenter.default
        for name in [Notification.Name.AVPlayerItemDidPlayToEndTime, .AVPlayerItemFailedToPlayToEndTime] {
            watching.append(center.addObserver(forName: name, object: item, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.ended = true }
            })
        }
        player = made
        url = from
        if begin > 0 {
            await seek(made, to: begin)
        }
        made.play()
        return true
    }

    func seek(_ player: AVPlayer, to: Int64) async {
        _ = await player.seek(
            to: CMTime(value: to, timescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero
        )
    }

    func pause() {
        player?.pause()
    }

    func release() {
        player?.pause()
        for one in watching {
            NotificationCenter.default.removeObserver(one)
        }
        watching = []
        player = nil
        url = nil
    }
}
