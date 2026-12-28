#if os(macOS) || os(iOS)
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import AVFoundation
import SwiftUI
#if os(iOS)
import WatchLink
#endif

/// Tries the app without hands, for whoever builds it: started with
/// `GIRENS_PROBE=<folder>` in its environment, the app does what is written
/// in `<folder>/command`, a line at a time, and then writes `<folder>/done`.
/// Without that variable none of this runs.
///
///     shot <name>        a picture of the window, as <folder>/<name>.png
///     state              what the app shows, as <folder>/state.txt
///     signin <address>   signs in to an Ister server; the page to sign in
///                        on is also written to <folder>/url.txt
///     tab <home|search|library|settings>
///     section <id>       the page of a library
///     open <item id>     the page of an item
///     play <item id>     plays it, from where it was left
///     player <open|close>
///     query <words>      searches
///     back               one page back
///     stop               stops what plays
///     photos, comics     those parts of the library
///     settings <part>    a page of the settings
///     read [<item id>]   opens a book, or without an id the first comic
///     unread             closes the book
///     setting <key> <value>
///     playlists          the page of the playlists
///     views              the views of the library that shows
///     arrows             shows the arrows of the rows without a pointer
///     silent             plays without sound from here on
///     remote             writes what plays where and the players there are
///     bring              has what plays elsewhere go on here
///     moveto <name>      has what plays here go on at that device
///     keep <id> <number|all|off>, kept [<show id>]
///     watch <question>   asks what the app on an Apple Watch would ask, and
///                        writes the answer to <folder>/watch.txt: `state`,
///                        `deck`, `queue <session>`, `skipto <session> <index>`,
///                        `control <session> <play|pause|next|previous|seekBy|
///                        seekTo|volume> [<value>]`, `play <item> [<device>]`,
///                        `cover <item> <picture> [<pixels>]` (the picture as
///                        watch-cover.jpg) or `raw <json>`. The session of
///                        the phone itself is `here`.
///     wait <seconds>
///
/// On an iPhone the folder is `probe` in the documents of the app, whatever
/// the variable says: that is where a computer can read and write.
@MainActor
enum MacProbe {
    private static var folder: URL?
    private static var timer: Timer?
    private static var working = false

    static func start(_ model: AppModel) {
        guard let path = ProcessInfo.processInfo.environment["GIRENS_PROBE"], !path.isEmpty else { return }
        #if os(macOS)
        let folder = URL(fileURLWithPath: path)
        #else
        let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("probe")
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // A phone that locks itself cannot be tried any further.
        UIApplication.shared.isIdleTimerDisabled = true
        #endif
        self.folder = folder
        // A check never makes a sound in the room, unless `loud` is asked.
        PlayerEngine.shared.silenced = true
        timer = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { _ in
            Task { @MainActor in await look(model) }
        }
    }

    /// Writes down the page the user would sign in on.
    static func asked(_ url: URL) {
        guard let folder else { return }
        try? url.absoluteString.write(to: folder.appendingPathComponent("url.txt"), atomically: true, encoding: .utf8)
    }

    #if os(iOS)
    /// What `playfile` plays, and where it shows.
    private static var trial: AVPlayer?
    private static var trialView: UIView?
    #endif

    private static func look(_ model: AppModel) async {
        guard let folder, !working else { return }
        let file = folder.appendingPathComponent("command")
        guard let text = try? String(contentsOf: file, encoding: .utf8) else { return }
        working = true
        try? FileManager.default.removeItem(at: file)
        var said: [String] = []
        for line in text.split(separator: "\n") {
            let words = line.split(separator: " ", maxSplits: 1).map(String.init)
            guard let what = words.first else { continue }
            let rest = words.count > 1 ? words[1] : ""
            do {
                try await run(what, rest, model, folder)
                said.append("ok \(line)")
            } catch {
                said.append("failed \(line): \(error)")
            }
        }
        try? said.joined(separator: "\n").write(
            to: folder.appendingPathComponent("done"), atomically: true, encoding: .utf8
        )
        working = false
    }

    private static func run(_ what: String, _ rest: String, _ model: AppModel, _ folder: URL) async throws {
        switch what {
        case "shot":
            try shot(to: folder.appendingPathComponent("\(rest.isEmpty ? "shot" : rest).png"))
        case "state":
            try await state(model).write(
                to: folder.appendingPathComponent("state.txt"), atomically: true, encoding: .utf8
            )
        case "signin":
            model.signInIster(rest)
        case "jellyfin":
            // `jellyfin <address> <name>:<password>`; without the pair, with a code.
            let parts = rest.split(separator: " ", maxSplits: 1).map(String.init)
            let pair = parts.count > 1 ? parts[1].split(separator: ":", maxSplits: 1).map(String.init) : []
            if pair.count == 2 {
                model.signInJellyfin(address: parts[0], name: pair[0], password: pair[1])
            } else if let address = parts.first {
                model.addServer()
                model.signInStep = .jellyfin
                model.signInJellyfinCode(address)
            }
        case "step":
            // The page to add a server of a kind on: `step jellyfin`.
            model.addServer()
            model.signInStep = ["plex": .plex, "ister": .ister, "jellyfin": .jellyfin][rest] ?? .choose
        case "tab":
            let tabs: [String: Tab] = ["home": .home, "search": .search, "library": .library, "settings": .settings]
            if let tab = tabs[rest] {
                model.select(tab)
            }
        case "section":
            if let section = model.sections.first(where: { $0.id == rest }) {
                model.open(.library(section: section))
            }
        case "open":
            model.open(.details(item: try await bridge.item(id: rest)))
        case "play":
            model.play(try await bridge.item(id: rest), start: .resume)
        case "account":
            // The first server of a kind: `account plex`, `account ister`, `account jellyfin`.
            let kinds: [String: AccountKind] = ["plex": .plex, "ister": .ister, "jellyfin": .jellyfin]
            // With a second word, the one that has it in its address: `account ister 192.168`.
            let words = rest.split(separator: " ", maxSplits: 1).map(String.init)
            let at = words.count > 1 ? words[1] : nil
            guard let account = model.accounts.first(where: { account in
                account.kind == kinds[words.first ?? ""]
                    && (at.map { (account.serverUrl ?? "").contains($0) } ?? true)
            }) else {
                throw ProbeError.unknown
            }
            model.openAccount(account)
        case "player":
            #if os(iOS)
            // `player queue` opens it with the sheet of its queue up.
            queueAtStart = rest == "queue"
            #endif
            model.playerOpen = rest == "open" || rest == "queue"
        #if os(iOS)
        case "playfile":
            // A list in a folder under the documents of the app, played by a
            // player of the check itself over the whole screen: what a server
            // gives, without a server the phone can reach. `playfile stop` ends it.
            trialView?.removeFromSuperview()
            trialView = nil
            trial?.pause()
            trial = nil
            guard rest != "stop" else { return }
            let words = rest.split(separator: " ").map(String.init)
            let list = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
                .appendingPathComponent(words[0])
            guard let served = CopyServer.shared.address(of: list),
                  let window = UIApplication.shared.connectedScenes
                      .compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first else {
                throw ProbeError.unknown
            }
            let player = AVPlayer(url: served)
            player.isMuted = true
            let view = VideoView(frame: window.bounds)
            view.backgroundColor = .black
            view.video.player = player
            window.addSubview(view)
            trial = player
            trialView = view
            if words.count > 1, let from = Double(words[1]) {
                await player.seek(to: CMTime(seconds: from, preferredTimescale: 600))
            }
            player.play()
        #endif
        case "query":
            model.select(.search)
            model.query = rest
        case "back":
            model.back()
        case "stop":
            model.stop()
        case "fetch":
            // What the server answers for what plays, without what gives access to it.
            // Of what failed nothing plays any more: then what was last asked.
            guard var url = (PlayerEngine.shared.player.currentItem?.asset as? AVURLAsset)?.url
                ?? PlayerEngine.shared.lastAsked else {
                throw ProbeError.unknown
            }
            // `fetch direct`: the same file as it is, of what plays converted.
            if rest == "direct", let other = URL(string: url.absoluteString.replacingOccurrences(
                of: "direct=false&transcode=true", with: "direct=true&transcode=false"
            )) {
                url = other
            }
            var asked = URLRequest(url: url)
            asked.timeoutInterval = 170
            let began = Date()
            let (data, answer) = try await URLSession.shared.data(for: asked)
            let text = String(decoding: data.prefix(3000), as: UTF8.self)
                .replacingOccurrences(of: #"(?i)(token|key|sig|auth)[A-Za-z_]*=[^&\s"]+"#, with: "$1=…", options: .regularExpression)
            let head = "after \(Int(Date().timeIntervalSince(began) * 1000)) ms status \((answer as? HTTPURLResponse)?.statusCode ?? 0) \(answer.mimeType ?? "") query \(url.query == nil ? "none" : "has")\n"
            var report = head + text
            // The lists the first one names, and the first piece of each.
            let hidden = #"(?i)(token|key|sig|auth)[A-Za-z_]*=[^&\s"]+"#
            let whole = String(decoding: data, as: UTF8.self)
            var lists: [String] = whole.split(separator: "\n").filter { !$0.hasPrefix("#") && !$0.isEmpty }.prefix(1).map(String.init)
            if let sound = whole.range(of: #"URI="([^"]+)""#, options: .regularExpression) {
                lists.append(String(whole[sound].dropFirst(5).dropLast()))
            }
            for name in lists {
                guard let list = URL(string: name, relativeTo: url) else { continue }
                var ask = URLRequest(url: list)
                ask.timeoutInterval = 60
                let start = Date()
                guard let (body, reply) = try? await URLSession.shared.data(for: ask) else {
                    report += "\n\n== \(list.lastPathComponent): no answer after \(Int(Date().timeIntervalSince(start) * 1000)) ms"
                    continue
                }
                let listed = String(decoding: body, as: UTF8.self)
                report += "\n\n== \(list.lastPathComponent) after \(Int(Date().timeIntervalSince(start) * 1000)) ms status "
                    + "\((reply as? HTTPURLResponse)?.statusCode ?? 0)\n"
                    + String(listed.prefix(900)).replacingOccurrences(of: hidden, with: "$1=…", options: .regularExpression)
                let pieces = listed.split(separator: "\n").filter { !$0.hasPrefix("#") && !$0.isEmpty }
                var first: [String] = pieces.prefix(1).map(String.init)
                if let map = listed.range(of: #"EXT-X-MAP:URI="([^"]+)""#, options: .regularExpression) {
                    first.insert(String(listed[map].dropFirst(15).dropLast()), at: 0)
                }
                for piece in first {
                    guard let at = URL(string: piece, relativeTo: list) else { continue }
                    var want = URLRequest(url: at)
                    want.timeoutInterval = 60
                    let from = Date()
                    if let (bytes, said) = try? await URLSession.shared.data(for: want) {
                        // The piece itself, to look into on a computer.
                        try? bytes.write(to: folder.appendingPathComponent("piece-" + at.lastPathComponent))
                        report += "\n-- \(at.lastPathComponent): \(bytes.count) bytes after "
                            + "\(Int(Date().timeIntervalSince(from) * 1000)) ms status \((said as? HTTPURLResponse)?.statusCode ?? 0) "
                            + "\(said.mimeType ?? "") starts \(bytes.prefix(12).map { String(format: "%02x", $0) }.joined())"
                    } else {
                        report += "\n-- \(at.lastPathComponent): no answer after \(Int(Date().timeIntervalSince(from) * 1000)) ms"
                    }
                }
            }
            try report.write(to: folder.appendingPathComponent("fetch.txt"), atomically: true, encoding: .utf8)
        case "photos":
            model.inPhotos = true
            model.inComics = nil
            model.select(.library)
        case "comics":
            model.inComics = model.comicLibraries.first
            model.inPhotos = false
            model.select(.library)
        case "settings":
            let parts: [String: SettingsPart] = [
                "playback": .playback, "sleep": .sleep, "language": .language, "sharing": .sharing,
                "downloads": .downloads, "nowPlaying": .nowPlaying, "devices": .devices, "about": .about,
                "server": .server, "users": .users, "activity": .activity,
                "diagnostics": .diagnostics, "failedWork": .failedWork, "incomplete": .incomplete,
                "upkeep": .upkeep, "nodeSettings": .nodeSettings, "fileOnServer": .fileOnServer(item: nil),
                "photoFolders": .photoFolders, "upload": .libraryUpload, "directoryCheck": .directoryCheck,
            ]
            model.select(.settings)
            if let part = parts[rest] {
                model.open(.settings(part: part))
            }
        case "views":
            // The views of the library that shows, or of the first.
            if let section = model.librarySection ?? model.sections.first {
                model.select(.library)
                model.open(.views(section: section))
            }
        case "read":
            // A book by its item, or the first volume of the first comic.
            if rest.isEmpty, let library = model.comicLibraries.first,
               let series = try await bridge.comicSeries(library: library.id, offset: 0, size: 1).series.first,
               let book = try await bridge.comicSeriesDetails(id: series.id).books.first {
                model.read(book)
            } else if let book = try await bridge.bookInfo(item: rest) {
                model.read(book)
            }
        case "unread":
            model.reading = nil
        case "setting":
            let both = rest.split(separator: " ", maxSplits: 1).map(String.init)
            if both.count == 2 {
                try await bridge.setSetting(key: both[0], value: both[1])
            }
        case "playlists":
            model.select(.home)
            model.aside = AppModel.Aside(tab: .home, page: .playlists)
        #if os(macOS)
        case "arrows":
            // As if the pointer were over every row.
            ShelfPointer.everywhere = true
        #endif
        case "soundcheck":
            // Plays some tracks from all over the library for a moment each,
            // without a sound, and notes how each of them went.
            PlayerEngine.shared.silenced = true
            notes = []
            guard let section = model.sections.first(where: { $0.id.hasPrefix("artist-") }) else {
                throw ProbeError.unknown
            }
            let count = UInt32(rest) ?? 8
            let all = try await bridge.sectionItems(section: section.id, of: .track, offset: 0, size: 1, sort: nil).total
            for index in 0..<count {
                let offset = UInt32(UInt64(all) * UInt64(index) / UInt64(count))
                guard let track = try await bridge.sectionItems(
                    section: section.id, of: .track, offset: offset, size: 1, sort: nil
                ).items.first else { continue }
                model.play(track)
                try await Task.sleep(nanoseconds: 9_000_000_000)
                let player = PlayerEngine.shared.player
                var line = "check \(track.id) \(track.title): "
                if let item = player.currentItem {
                    line += "status \(item.status.rawValue) at \(item.currentTime().seconds) error "
                        + "\((item.error as NSError?).map { "\($0.domain) \($0.code) \($0.localizedDescription)" } ?? "-")"
                    for event in item.errorLog()?.events.suffix(2) ?? [] {
                        line += " | log \(event.errorStatusCode) \(event.errorComment ?? "")"
                    }
                    if let url = (item.asset as? AVURLAsset)?.url,
                       let (data, answer) = try? await URLSession.shared.data(from: url) {
                        let text = String(decoding: data, as: UTF8.self)
                        let told = text.split(separator: "\n").filter { $0.contains("CODECS") || $0.contains("detail") }
                            .map { String($0.prefix(160)) }.joined(separator: " ")
                        line += " | list \((answer as? HTTPURLResponse)?.statusCode ?? 0) \(told)"
                            .replacingOccurrences(of: #"(?i)token=[^&"\s]*"#, with: "token=…", options: .regularExpression)
                    }
                } else {
                    line += "no stream"
                }
                line += " | message \(model.message?.text ?? "-")"
                notes.append(line)
                model.stop()
                try await Task.sleep(nanoseconds: 1_000_000_000)
            }
        case "look":
            // Light or dark for this app alone; the device keeps its own.
            #if os(macOS)
            NSApp.appearance = rest == "light" ? NSAppearance(named: .aqua)
                : rest == "dark" ? NSAppearance(named: .darkAqua) : nil
            #else
            for window in windows() {
                window.overrideUserInterfaceStyle = rest == "light" ? .light : rest == "dark" ? .dark : .unspecified
            }
            #endif
        case "find":
            // What a search finds, with the ids to open or play it by.
            notes = try await bridge.searchAll(query: rest, section: nil, limit: 12).map {
                "found \($0.id) \($0.kind) \($0.grandparentTitle ?? "") \($0.title)"
            }
            notes.append("direct \((try? await bridge.setting(key: "play-media-direct")) ?? "-")")
        #if os(macOS)
        case "window":
            // `window mini`, `window main`: opens it; `window close` closes the large one.
            if rest == "close" {
                NSApp.windows.first { $0.toolbar != nil && $0.isVisible }?.performClose(nil)
            } else {
                model.windowAsked = rest
            }
        case "windows":
            notes = NSApp.windows.filter(\.isVisible).map {
                "window \($0.title) \(Int($0.frame.width))x\(Int($0.frame.height)) bar \($0.toolbar != nil) level \($0.level.rawValue)"
            }
            let dock = (NSApp.delegate as? NSApplicationDelegate)?.applicationDockMenu?(NSApp)
            notes.append("dock " + (dock?.items.map { $0.isSeparatorItem ? "|" : $0.title + ($0.isEnabled ? "" : " (off)") }
                .joined(separator: ", ") ?? "-"))
        case "minishot":
            guard let window = NSApp.windows.first(where: { $0.isVisible && $0.toolbar == nil && $0.frame.width < 400 }),
                  let view = window.contentView?.superview ?? window.contentView,
                  let picture = view.bitmapImageRepForCachingDisplay(in: view.bounds) else {
                throw ProbeError.noWindow
            }
            view.cacheDisplay(in: view.bounds, to: picture)
            try picture.representation(using: .png, properties: [:])?
                .write(to: folder.appendingPathComponent("\(rest.isEmpty ? "mini" : rest).png"))
        #endif
        case "keep":
            // `keep <id> <number>`: the next so many; `keep <id> all`; `keep <id> off`.
            // A third word is the height of a converted copy: `keep <id> all 480`.
            let both = rest.split(separator: " ").map(String.init)
            guard both.count >= 2 else { throw ProbeError.unknown }
            let height = both.count > 2 ? UInt32(both[2]) : nil
            if both[1] == "off" {
                try await bridge.stopKeeping(id: both[0])
            } else {
                let next = UInt32(both[1])
                try await bridge.keep(kept: Kept(
                    id: both[0], converted: height != nil, onlyUnwatched: next != nil, maxItems: next, height: height
                ))
            }
            try await bridge.runDownloads()
        case "cache":
            // `cache <tracks> <megabytes>` turns the music cache on, `cache off` off, `cache clear` empties it.
            let both = rest.split(separator: " ").map(String.init)
            if rest == "clear" {
                try await bridge.clearMusicCache()
            } else {
                var cache = try await bridge.musicCache()
                cache.enabled = rest != "off"
                if both.count == 2, let tracks = UInt32(both[0]), let megabytes = UInt64(both[1]) {
                    cache.maxTracks = tracks
                    cache.maxBytes = megabytes * 1_000_000
                }
                try await bridge.setMusicCache(cache: cache)
                try await bridge.runDownloads()
            }
        case "watched":
            try await bridge.markWatched(id: rest)
        case "unwatched":
            try await bridge.markUnwatched(id: rest)
        case "kept":
            // What is kept, and of `kept <show id>` which episodes have a copy.
            notes = try await bridge.kept().map { "kept \($0.id) unwatched \($0.onlyUnwatched) max \($0.maxItems.map(String.init) ?? "-")" }
            notes.append("busy \(try await bridge.downloadsBusy())")
            notes.append("copies " + (try await bridge.offlineItems()).map { "\($0.id) \($0.title)" }.joined(separator: " | "))
            let cache = try await bridge.musicCache()
            let usage = try await bridge.musicCacheUsage()
            notes.append("cache on \(cache.enabled) tracks \(cache.maxTracks) bytes \(cache.maxBytes) holds \(usage.tracks) of \(usage.bytes) bytes: \(usage.ids.joined(separator: " "))")
            if !rest.isEmpty {
                for season in try await bridge.children(id: rest) {
                    for episode in try await bridge.children(id: season.id) {
                        let copy = try await bridge.isDownloaded(id: episode.id)
                        notes.append("\(copy ? "copy" : "    ") \(episode.id) \(season.title) \(episode.title) watched \(episode.watched) at \(episode.viewOffsetMs)")
                    }
                }
            }
        case "queued":
            // `queued move <from> <to>`, `queued remove <index>`, `queued undo`: what the list of the queue asks.
            let places = rest.split(separator: " ").compactMap { UInt32($0) }
            if rest.hasPrefix("move"), places.count == 2 {
                try await bridge.moveQueued(from: places[0], to: places[1])
            } else if rest.hasPrefix("remove"), places.count == 1 {
                try await bridge.removeQueued(index: places[0])
            } else if rest == "undo" {
                try await bridge.restoreQueued()
            } else {
                throw ProbeError.unknown
            }
        case "seekby":
            try await bridge.seekBy(seconds: Int32(rest) ?? 10)
        case "remote":
            // What plays where, and which players there are.
            let remote = try await bridge.remoteState()
            var lines = remote.sessions.map {
                "session \($0.id) own \($0.own) paused \($0.paused) at \($0.positionMs) \($0.deviceName ?? "-") \($0.title ?? "-")"
            }
            lines += remote.devices.map { "device \($0.id) own \($0.own) online \($0.online) \($0.name)" }
            lines += remote.targets.map { "target \($0.id) \($0.kind) chosen \($0.chosen) \($0.name) (\($0.detail))" }
            lines.append("steered \(remote.steered ?? "-") steers \(remote.steers) elsewhere \(model.elsewhere ?? "-")")
            try lines.joined(separator: "\n").write(
                to: folder.appendingPathComponent("remote.txt"), atomically: true, encoding: .utf8
            )
        case "bring":
            // Has what plays elsewhere go on here.
            if let session = try await bridge.remoteState().sessions.first(where: { !$0.own }) {
                try await bridge.fetch(sessionId: session.id)
            }
        case "moveto":
            // Has what plays here go on at the device of this name.
            if let device = try await bridge.remoteState().devices.first(where: { !$0.own && $0.online && $0.name == rest }) {
                try await bridge.moveTo(deviceId: device.id)
            }
        #if os(iOS)
        case "watch":
            try await watch(rest, into: folder)
        case "photo":
            // The photos of the newest month over the whole screen: `photo 3` shows the fourth.
            let filter = PhotoFilter(
                scope: .mine, albumId: nil, directoryId: nil, folder: nil, favorite: false, placeId: nil
            )
            if let month = try await bridge.photoMonths(filter: filter).first {
                let photos = try await bridge.photosOfMonth(filter: filter, month: month.month)
                model.viewer = PhotoViewer(photos: photos, index: min(Int(rest) ?? 0, max(0, photos.count - 1)))
            }
        case "turn":
            // Turns the screen as if the device were turned: `turn landscape`, `turn portrait`.
            guard let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first
            else { throw ProbeError.noWindow }
            scene.requestGeometryUpdate(.iOS(interfaceOrientations: rest == "landscape" ? .landscapeRight : .portrait))
            try await Task.sleep(nanoseconds: 1_200_000_000)
        #endif
        case "loud":
            PlayerEngine.shared.silenced = false
        case "silent":
            // Tried without a sound in the room.
            PlayerEngine.shared.silenced = true
        case "wait":
            try await Task.sleep(nanoseconds: UInt64((Double(rest) ?? 1) * 1_000_000_000))
        default:
            throw ProbeError.unknown
        }
    }

    private enum ProbeError: Error { case unknown, noWindow }

    #if os(iOS)
    /// Asks `WatchHost` what a watch would, through the same bytes, and
    /// writes what it answers so that it can be read.
    private static func watch(_ asked: String, into folder: URL) async throws {
        let words = asked.split(separator: " ").map(String.init)
        let sent: Data
        switch words.first {
        case "state": sent = Wire.encode(Request.state)
        case "deck": sent = Wire.encode(Request.deck)
        case "queue" where words.count == 2: sent = Wire.encode(Request.queue(session: words[1]))
        case "skipto" where words.count == 3:
            sent = Wire.encode(Request.skipTo(session: words[1], index: Int(words[2]) ?? 0))
        case "control" where words.count >= 3:
            guard let control = Control(rawValue: words[2]) else { throw ProbeError.unknown }
            sent = Wire.encode(Request.control(
                control, session: words[1], value: words.count > 3 ? Int64(words[3]) : nil
            ))
        case "play" where words.count >= 2:
            sent = Wire.encode(Request.play(item: words[1], device: words.count > 2 ? words[2] : nil))
        case "cover" where words.count >= 3:
            sent = Wire.encode(Request.cover(
                item: words[1], picture: words[2], pixels: words.count > 3 ? Int(words[3]) ?? 200 : 200
            ))
        case "shelf": sent = Wire.encode(Request.shelf)
        case "passport": sent = Wire.encode(Request.passport)
        case "browse": sent = Wire.encode(Request.browse(
            item: words.count > 1 ? words[1] : nil, offset: words.count > 2 ? Int(words[2]) ?? 0 : 0
        ))
        case "carry" where words.count == 2: sent = Wire.encode(Request.carry(item: words[1]))
        case "heard" where words.count >= 3:
            sent = Wire.encode(Request.heard([Mark(
                item: words[1], positionMs: Int64(words[2]) ?? 0, durationMs: words.count > 3 ? Int64(words[3]) : nil
            )]))
        case "pack" where words.count == 2:
            // The file a watch would get of an item the iPhone has a copy of,
            // left in `watch-pack` to fetch and listen to.
            let item = try await bridge.item(id: words[1])
            let began = Date()
            let packed = try await WatchCarrier.shared.pack(item)
            let kept = folder.appendingPathComponent("watch-pack.\(packed.ending)")
            try? FileManager.default.removeItem(at: kept)
            try FileManager.default.copyItem(at: packed.file, to: kept)
            // Whether the player of Apple, which a watch has too, takes it.
            let asset = AVURLAsset(url: kept)
            let plays = (try? await asset.load(.isPlayable)) ?? false
            let length = (try? await asset.load(.duration).seconds) ?? -1
            try [
                "the player: playable \(plays), \(Int(length * 1000)) ms",
                "packed \(words[1]) as \(packed.ending), \(packed.bytes) bytes, "
                    + "\(packed.durationMs.map(String.init) ?? "-") ms of \(item.durationMs.map(String.init) ?? "-"), "
                    + "made \(packed.made), took \(Int(Date().timeIntervalSince(began) * 1000)) ms",
            ].joined(separator: "\n").write(
                to: folder.appendingPathComponent("watch.txt"), atomically: true, encoding: .utf8
            )
            return
        case "raw": sent = Data(asked.dropFirst(4).utf8)
        default: throw ProbeError.unknown
        }
        let began = Date()
        let answered = await WatchHost.shared.answer(sent)
        let reply = Wire.reply(answered)
        var lines = [
            "asked \(asked)",
            "took \(Int(Date().timeIntervalSince(began) * 1000)) ms, \(answered.count) bytes of \(messageLimit)",
            "refusal \(reply.refusal.map { "\($0)" } ?? "-") message \(reply.message ?? "-")",
        ]
        if let snapshot = reply.snapshot {
            lines.append("stage \(snapshot.stage) server \(snapshot.server ?? "-")")
            for session in snapshot.sessions {
                lines.append(
                    "session \(session.id) here \(session.here) mine \(session.mine) paused \(session.paused) "
                        + "loading \(session.loading) at \(session.positionMs) of \(session.durationMs.map(String.init) ?? "-") "
                        + "volume \(session.volume.map(String.init) ?? "-") control \(session.controllable) "
                        + "next \(session.hasNext) previous \(session.hasPrevious) queue \(session.hasQueue) "
                        + "video \(session.video) item \(session.item ?? "-") picture \(session.picture ?? "-") "
                        + "on \(session.device ?? "-") of \(session.user ?? "-"): \(session.title) | \(session.subtitle ?? "-")"
                )
            }
            for device in snapshot.devices {
                lines.append("device \(device.id) online \(device.online) \(device.platform) \(device.name)")
            }
        }
        if let queue = reply.queue {
            lines.append("queue of \(queue.entries.count) from \(queue.offset ?? 0) playing \(queue.playing.map(String.init) ?? "-")")
            lines += queue.entries.enumerated().map { "  \(queue.place(of: $0.offset)) \($0.element.id) \($0.element.title) | \($0.element.subtitle ?? "-")" }
        }
        if let deck = reply.deck {
            lines.append("deck of \(deck.count)")
            lines += deck.map {
                "  \($0.id) video \($0.video) progress \($0.progress.map { String(format: "%.2f", $0) } ?? "-") "
                    + "picture \($0.picture ?? "-") \($0.title) | \($0.subtitle ?? "-")"
            }
        }
        if let passport = reply.passport {
            // What it is made of, not what is in it: those are the keys.
            lines.append(
                "passport settings \(passport.settings.keys.sorted().joined(separator: ",")) keys \(passport.keys.count)"
            )
            lines += passport.files.sorted { $0.key < $1.key }.map { "file \($0.key) \($0.value.count) bytes" }
        }
        if let found = reply.found {
            lines.append("found \(found.count) more \(reply.more == true)")
            lines += found.map {
                "found \($0.id) | \($0.title) | \($0.subtitle ?? "-") | opens \($0.opens == true) carries \($0.carries == true)"
            }
        }
        if let shelf = reply.shelf {
            lines.append("shelf of \(shelf.count)")
            lines += shelf.map {
                "  \($0.id) count \($0.count.map(String.init) ?? "-") progress "
                    + "\($0.progress.map { String(format: "%.2f", $0) } ?? "-") \($0.title) | \($0.subtitle ?? "-")"
            }
        }
        for state in reply.carrying ?? [] {
            lines.append(
                "carrying \(state.id) \(state.stage) \(state.done) of \(state.count) \(state.title) | \(state.message ?? "-")"
            )
        }
        if let image = reply.image {
            let size = UIImage(data: image)?.size ?? .zero
            lines.append("image \(image.count) bytes \(Int(size.width))x\(Int(size.height))")
            try image.write(to: folder.appendingPathComponent("watch-cover.jpg"))
        }
        try lines.joined(separator: "\n").write(
            to: folder.appendingPathComponent("watch.txt"), atomically: true, encoding: .utf8
        )
    }
    #endif

    #if os(iOS)
    private static func windows() -> [UIWindow] {
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
    }

    /// The window as the app draws it; a film in it stays black.
    private static func shot(to file: URL) throws {
        guard let window = windows().first(where: \.isKeyWindow) ?? windows().first else {
            throw ProbeError.noWindow
        }
        let picture = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        try picture.pngData()?.write(to: file)
    }
    #else
    /// The window as it is drawn, bar and all.
    private static func shot(to file: URL) throws {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil }),
              let content = window.contentView else {
            throw ProbeError.noWindow
        }
        let view = content.superview ?? content
        guard let picture = view.bitmapImageRepForCachingDisplay(in: view.bounds) else {
            throw ProbeError.noWindow
        }
        view.cacheDisplay(in: view.bounds, to: picture)
        try picture.representation(using: .png, properties: [:])?.write(to: file)
    }
    #endif

    /// What a check that takes a while found.
    private static var notes: [String] = []

    private static func state(_ model: AppModel) async -> String {
        var lines = ["stage \(model.stage)".prefix(300).description]
        lines.append(contentsOf: notes)
        lines.append("tab \(model.tab) pages \(model.stacks[model.tab]?.count ?? 0)")
        lines.append("message \(model.message?.text ?? "-")")
        if let playing = model.playing {
            lines.append(
                "playing \(playing.item.id) \(playing.item.title) at \(playing.positionMs) "
                    + "paused \(playing.paused) loading \(playing.loading) video \(playing.video)"
            )
        }
        if let player = model.player {
            lines.append("queued \(player.queueIndex): " + player.queue.map(\.title).joined(separator: " | "))
        }
        lines.append("player open \(model.playerOpen)")
        lines.append("last failure \(PlayerEngine.shared.lastFailure ?? "-")")
        #if os(iOS)
        let player = trial ?? PlayerEngine.shared.player
        #else
        let player = PlayerEngine.shared.player
        #endif
        if let item = player.currentItem {
            // Where it comes from, without what gives access to it.
            let from = (item.asset as? AVURLAsset).map { "\($0.url.host ?? "")\($0.url.path)" } ?? "-"
            lines.append("stream \(from)")
            // How it was asked for, without what gives access to it.
            let asked = (item.asset as? AVURLAsset)?.url.query?
                .replacingOccurrences(of: #"(?i)token=[^&]*"#, with: "token=…", options: .regularExpression)
            lines.append("stream asked \(asked ?? "-")")
            lines.append(
                "stream status \(item.status.rawValue) control \(player.timeControlStatus.rawValue) "
                    + "waits \(player.reasonForWaitingToPlay?.rawValue ?? "-") rate \(player.rate) "
                    + "at \(item.currentTime().seconds) likely \(item.isPlaybackLikelyToKeepUp) "
                    + "size \(item.presentationSize)"
            )
            lines.append("stream error \(String(describing: item.error))")
            // Which of the streams of the list plays, and what the picture is made of.
            if let event = item.accessLog()?.events.last {
                let list = event.uri.flatMap { URL(string: $0)?.lastPathComponent } ?? "-"
                lines.append(
                    "stream variant \(list) indicated \(Int(event.indicatedBitrate)) "
                        + "dropped \(event.numberOfDroppedVideoFrames) stalls \(event.numberOfStalls)"
                )
            }
            for track in item.tracks {
                guard let of = track.assetTrack, of.mediaType == .video || of.mediaType == .audio else { continue }
                var made: [String] = []
                for format in (try? await of.load(.formatDescriptions)) ?? [] {
                    let code = CMFormatDescriptionGetMediaSubType(format)
                    let name = String(bytes: [24, 16, 8, 0].map { UInt8((code >> $0) & 0xFF) }, encoding: .ascii) ?? "?"
                    let transfer = CMFormatDescriptionGetExtension(
                        format, extensionKey: kCMFormatDescriptionExtension_TransferFunction
                    ) as? String
                    // What comes with the format: `dvcC` or `dvvC` is Dolby Vision.
                    let atoms = (CMFormatDescriptionGetExtension(
                        format, extensionKey: kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms
                    ) as? [String: Any])?.keys.sorted().joined(separator: "+")
                    made.append(name + (transfer.map { " \($0)" } ?? "") + (atoms.map { " with \($0)" } ?? ""))
                }
                lines.append(
                    "stream track \(of.mediaType.rawValue) \(made.joined(separator: ", ")) "
                        + "frames \(track.currentVideoFrameRate) hdr \(((try? await of.load(.mediaCharacteristics)) ?? []).contains(.containsHDRVideo))"
                )
            }
            if let variants = try? await (item.asset as? AVURLAsset)?.load(.variants) {
                for variant in variants {
                    let video = variant.videoAttributes
                    let codecs = (video?.codecTypes ?? []).map { code in
                        String(bytes: [24, 16, 8, 0].map { UInt8((code >> $0) & 0xFF) }, encoding: .ascii) ?? "?"
                    }
                    lines.append(
                        "stream offers \(codecs.joined(separator: "+")) range \(video?.videoRange.rawValue ?? "-") "
                            + "size \(video?.presentationSize ?? .zero) rate \(video?.nominalFrameRate ?? 0)"
                    )
                }
            }
            #if os(iOS)
            let screen = UIScreen.main
            lines.append(
                "screen hdr \(AVPlayer.eligibleForHDRPlayback) headroom \(screen.currentEDRHeadroom) "
                    + "of \(screen.potentialEDRHeadroom) frames \(screen.maximumFramesPerSecond)"
            )
            #endif
            for event in item.errorLog()?.events.suffix(3) ?? [] {
                lines.append("stream log \(event.errorStatusCode) \(event.errorDomain) \(event.errorComment ?? "")")
            }
        }
        for section in model.sections {
            lines.append("section \(section.id) \(section.kind) \(section.title)")
            let items = (try? await bridge.sectionNewest(section: section.id, kind: section.kind, size: 3)) ?? []
            for item in items {
                lines.append("  item \(item.id) \(item.kind) \(item.title)")
            }
        }
        #if os(macOS)
        for window in NSApp.windows where window.isVisible {
            lines.append("window \(window.frame) \(window.title)")
        }
        #endif
        return lines.joined(separator: "\n")
    }
}
#endif
