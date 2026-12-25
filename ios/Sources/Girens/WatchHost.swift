#if os(iOS)
import Combine
import ImageIO
import UIKit
import UniformTypeIdentifiers
import WatchConnectivity
import WatchLink

/// The app on the Apple Watch of the user: it shows what plays and asks
/// this app to pause it, to play something, or to tell what plays on the
/// other players. The watch knows no server; all it has is what is said
/// here, in the words of `WatchLink`.
///
/// The watch asks and this answers, each time with how everything stands.
/// A watch that shows its page asks again every few seconds, which also
/// wakes this app when it sleeps; what changes in between is told at once
/// when the watch can be reached.
@MainActor
final class WatchHost: NSObject {
    static let shared = WatchHost()

    /// The session of the phone itself, as the watch names it.
    private static let here = "here"

    private var model: AppModel?
    private var changes: AnyCancellable?
    /// What was told last, and when: what follows from it is not told again.
    private var told: (snapshot: Snapshot, at: Date)?
    /// What each session elsewhere plays, by the session and its title: it
    /// is asked of the server once, not with every answer.
    private var items: [String: Item] = [:]
    /// A made-up phone, in a simulator that has no server.
    private var fixture: (Fixture, Snapshot?)?

    func start(_ model: AppModel) {
        self.model = model
        #if targetEnvironment(simulator)
        if let name = UserDefaults.standard.string(forKey: "watch-fixture"), let fixture = Fixture(rawValue: name) {
            self.fixture = (fixture, fixture.snapshot)
        }
        #endif
        // An iPad has no watch.
        guard WCSession.isSupported() else { return }
        WCSession.default.delegate = self
        WCSession.default.activate()
        // What the pages show changed: the watch may have to hear of it. Not
        // more often than twice a second: how far it plays changes all the time.
        changes = model.objectWillChange
            .throttle(for: .milliseconds(500), scheduler: DispatchQueue.main, latest: true)
            .sink { [weak self] _ in
                Task { @MainActor in await self?.tell() }
            }
    }

    // MARK: Answering

    /// What to answer to what the watch sent.
    func answer(_ data: Data) async -> Data {
        guard let request = Wire.request(data) else {
            return Wire.encode(Reply(refusal: .failed))
        }
        return Wire.encode(await answer(request))
    }

    private func answer(_ request: Request) async -> Reply {
        if let (fixture, told) = fixture {
            var snapshot = told
            let reply = fixture.answer(request, snapshot: &snapshot)
            self.fixture = (fixture, snapshot)
            return reply ?? Reply(refusal: .failed)
        }
        guard let ask = request.ask else {
            // A newer watch asks something this app has yet to learn.
            return Reply(snapshot: await snapshot(), refusal: .unknown)
        }
        // An app that was woken to answer needs a moment to find its server.
        await settled()
        do {
            return try await done(ask)
        } catch {
            NSLog("girens: watch: %@", String(describing: error))
            return Reply(snapshot: await snapshot(), refusal: .failed, message: said(error))
        }
    }

    /// Waits until the app knows where it is, but not for long: the watch
    /// waits for the answer.
    private func settled() async {
        var waited = 0
        while model?.stage == .starting, waited < 40 {
            try? await Task.sleep(for: .milliseconds(150))
            waited += 1
        }
    }

    private func done(_ ask: Ask) async throws -> Reply {
        switch ask {
        case .state:
            // With how far what is sent along is, while there is something to tell.
            let carrying = WatchCarrier.shared.carrying
            return Reply(snapshot: await snapshot(), carrying: carrying.isEmpty ? nil : carrying)
        case .shelf:
            return Reply(
                snapshot: await snapshot(), shelf: await WatchCarrier.shared.shelf(),
                carrying: WatchCarrier.shared.carrying
            )
        case .browse(let item, let offset):
            let found = try await found(in: item, from: offset)
            return Reply(snapshot: await snapshot(), found: found.entries, more: found.more)
        case .carry(let item):
            try await WatchCarrier.shared.carry(item)
            return Reply(snapshot: await snapshot(), carrying: WatchCarrier.shared.carrying)
        case .heard(let marks):
            await WatchCarrier.shared.heard(marks)
            return Reply(snapshot: await snapshot())
        case .control(let control, let session, let value):
            if session == Self.here {
                try await controlHere(control, value: value)
                // A moment for the player to do it, so that the answer shows it.
                try? await Task.sleep(for: .milliseconds(200))
            } else {
                let asked = await remote(control, session: session, value: value)
                let before = try? await bridge.remoteState().sessions.first { $0.id == session }
                try await bridge.remoteControl(sessionId: session, control: asked)
                await shown(asked, by: session, since: before)
            }
            return Reply(snapshot: await snapshot())
        case .queue(let session):
            let queue: QueueList
            if session == Self.here {
                let player = try await bridge.playerState()
                queue = .part(
                    of: player.queue.map(entry), playing: player.current == nil ? nil : Int(player.queueIndex)
                )
            } else {
                let told = try await bridge.sessionQueue(sessionId: session)
                queue = .part(of: told.items.map(entry), playing: told.playing.map(Int.init))
            }
            return Reply(snapshot: await snapshot(), queue: queue)
        case .skipTo(let session, let index):
            if session == Self.here {
                try await bridge.playIndex(index: UInt32(index))
            } else {
                try await bridge.sessionSkipTo(sessionId: session, index: UInt32(index))
            }
            try? await Task.sleep(for: .milliseconds(200))
            return Reply(snapshot: await snapshot())
        case .deck:
            // What can be played: not a comic, which is read, nor an episode
            // the server has yet to fetch.
            let deck = try await bridge.onDeck()
                .filter { !$0.pending && ($0.isVideo || $0.kind == .track || ($0.durationMs ?? 0) > 0) }
                .prefix(20).map(entry)
            return Reply(snapshot: await snapshot(), deck: Array(deck))
        case .play(let item, let device):
            if let device {
                try await bridge.playOn(deviceId: device, itemId: item)
            } else {
                // From where it was left: nobody is at the phone to be asked.
                try await bridge.play(id: item, shuffle: false, start: .resume, shown: false)
            }
            // Until it shows as playing, but no longer than the watch waits.
            for _ in 0..<10 {
                try? await Task.sleep(for: .milliseconds(300))
                let now = await snapshot()
                if device == nil ? now.sessions.contains(where: \.here) : !now.sessions.filter({ !$0.here }).isEmpty {
                    return Reply(snapshot: now)
                }
            }
            return Reply(snapshot: await snapshot())
        case .cover(let item, let picture, let pixels):
            let file = try await bridge.cover(
                item: item, picture: picture, width: UInt32(pixels), height: UInt32(pixels)
            )
            return Reply(image: file.flatMap { Self.small($0, pixels: pixels) })
        }
    }

    private func controlHere(_ control: Control, value: Int64?) async throws {
        switch control {
        case .play: try await bridge.resume()
        case .pause: try await bridge.pause()
        case .next: try await bridge.next()
        case .previous: try await bridge.previous()
        case .seekBy: try await bridge.seekBy(seconds: Int32(clamping: value ?? 0))
        case .seekTo: try await bridge.seekTo(positionMs: UInt64(max(0, value ?? 0)))
        // How loud Girens plays, within what the buttons of the phone set.
        case .volume: try await bridge.setVolume(volume: Int32(min(max(0, value ?? 0), 100)))
        }
    }

    private func remote(_ control: Control, session: String, value: Int64?) async -> RemoteControl {
        switch control {
        case .play: return .play
        case .pause: return .pause
        case .next: return .next
        case .previous: return .previous
        case .seekTo: return .seek(positionMs: UInt64(max(0, value ?? 0)))
        case .seekBy:
            // Another player is told where to go, not how far.
            let there = try? await bridge.remoteState().sessions.first { $0.id == session }
            let from = Int64(there?.positionMs ?? 0)
            let most = there?.durationMs.map(Int64.init) ?? .max
            return .seek(positionMs: UInt64(min(max(0, from + (value ?? 0) * 1000), most)))
        case .volume: return .volume(volume: Int32(min(max(0, value ?? 0), 100)))
        }
    }

    /// Waits until a player elsewhere says it did what it was asked, but
    /// no longer than the watch waits: what is asked goes by the server,
    /// and an answer given before then would show how it was.
    private func shown(_ asked: RemoteControl, by session: String, since before: RemoteSession?) async {
        for _ in 0..<9 {
            try? await Task.sleep(for: .milliseconds(200))
            guard let now = try? await bridge.remoteState().sessions.first(where: { $0.id == session }) else {
                // It is gone, which is an answer too.
                return
            }
            let done: Bool
            switch asked {
            case .play: done = !now.paused
            case .pause: done = now.paused
            case .seek(let positionMs): done = abs(Int64(now.positionMs) - Int64(positionMs)) < 5000
            case .volume(let volume): done = now.volume == volume
            default: done = now.title != before?.title || now.positionMs < (before?.positionMs ?? 0)
            }
            if done {
                return
            }
        }
    }

    /// What is in something of the library, for the watch to walk through:
    /// the libraries and the lists first.
    private func found(in id: String?, from offset: Int) async throws -> (entries: [Entry], more: Bool) {
        guard let id else {
            let sections = try await bridge.sections().filter { $0.kind != .photo }
            return (sections.map { Entry(id: "section:" + $0.id, title: $0.title, opens: true) }
                + [Entry(id: "playlists", title: L("playlists"), opens: true)], false)
        }
        // As many as a watch shows without a long wait; the rest is asked for.
        let size = 60
        var items: [Item]
        var more = false
        if id == "playlists" {
            items = offset == 0 ? try await bridge.playlists() : []
        } else {
            let page: ItemPage
            if id.hasPrefix("section:") {
                page = try await bridge.sectionItems(
                    section: String(id.dropFirst("section:".count)), of: nil, offset: UInt32(offset),
                    size: UInt32(size), sort: nil
                )
            } else if try await bridge.item(id: id).kind == .playlist {
                page = try await bridge.playlistItems(id: id, offset: UInt32(offset), size: UInt32(size))
            } else {
                page = try await bridge.childrenPage(id: id, offset: UInt32(offset), size: UInt32(size))
            }
            items = page.items
            more = items.count >= size
        }
        let entries = items.filter { !$0.pending && $0.kind != .photo }.map { item -> Entry in
            var entry = entry(item)
            let piece = WatchCarrier.piece(item)
            let plays = piece || [.movie, .episode, .clip].contains(item.kind)
            entry.opens = !plays
            // A whole artist, show or podcast is too much for a watch.
            entry.carries = piece || item.kind == .album
                || (item.kind == .playlist && (item.playlistKind == nil || item.playlistKind == "audio"))
                || (!plays && !item.isVideo && item.kind == .other && !item.id.hasPrefix("podcast-"))
            return entry
        }
        return (entries, more)
    }

    private func entry(_ item: Item) -> Entry {
        let length = Double(item.durationMs ?? 0)
        let progress = length > 0 && item.viewOffsetMs > 0 ? min(1, Double(item.viewOffsetMs) / length) : nil
        return Entry(
            id: item.id, title: item.title, subtitle: item.subtitle, picture: item.cover, video: item.isVideo,
            progress: progress
        )
    }

    // MARK: How things stand

    /// How everything stands, as the watch is told.
    func snapshot() async -> Snapshot {
        if let fixture {
            return fixture.1 ?? Snapshot(stage: .starting)
        }
        guard let model else { return Snapshot(stage: .starting) }
        let server: String?
        switch model.stage {
        case .starting:
            return Snapshot(stage: .starting)
        case .connected(let info):
            server = info.name ?? info.host
        case .offline:
            // What is kept on the phone plays without a server.
            server = nil
        case .signIn, .waiting, .chooseServer, .servers:
            return Snapshot(stage: .signedOut)
        }

        var sessions: [Session] = []
        if let playing = model.playing {
            let player = model.player
            let volume = (try? await bridge.playerState()).map { $0.muted ? 0 : Int($0.volume) }
            sessions.append(Session(
                id: Self.here, title: playing.item.title, subtitle: playing.item.subtitle, here: true,
                paused: playing.paused, loading: playing.loading, positionMs: playing.positionMs,
                durationMs: playing.item.durationMs.map(Int64.init), volume: volume, hasNext: player?.hasNext ?? false,
                hasPrevious: player?.hasPrevious ?? false, hasQueue: (player?.queue.count ?? 0) > 1,
                video: playing.video || playing.item.isVideo, item: playing.item.id, picture: playing.item.cover
            ))
        }
        var devices: [WatchLink.Device] = []
        // A server that knows no other players says so by failing.
        if model.stage.isConnected, let remote = try? await bridge.remoteState(), remote.available {
            for session in remote.sessions where !session.own {
                let item = await item(of: session)
                sessions.append(Session(
                    id: session.id, title: session.title ?? item?.title ?? "", subtitle: item?.subtitle,
                    device: session.deviceName, user: session.ownUser ? nil : session.userName, here: false,
                    mine: session.ownUser, paused: session.paused, positionMs: Int64(session.positionMs),
                    durationMs: session.durationMs.map(Int64.init), volume: session.volume.map(Int.init),
                    controllable: session.controllable, hasQueue: item != nil, video: item?.isVideo ?? false,
                    item: item?.id, picture: item?.cover
                ))
            }
            // Those that are on: nothing can be started on the others.
            devices = remote.devices.filter { !$0.own && $0.online }.map {
                WatchLink.Device(id: $0.id, name: $0.name, platform: $0.platform, online: $0.online)
            }
            let known = Set(remote.sessions.map { "\($0.id)|\($0.title ?? "")" })
            items = items.filter { known.contains($0.key) }
        }
        return Snapshot(stage: .ready, server: server, sessions: sessions, devices: devices)
    }

    /// What a session elsewhere plays: the entry of the queue of its player
    /// that plays. Nothing where the server does not tell its queue.
    private func item(of session: RemoteSession) async -> Item? {
        let key = "\(session.id)|\(session.title ?? "")"
        if let item = items[key] {
            return item
        }
        guard let queue = try? await bridge.sessionQueue(sessionId: session.id),
              let playing = queue.playing, queue.items.indices.contains(Int(playing)) else { return nil }
        items[key] = queue.items[Int(playing)]
        return items[key]
    }

    /// Whether `now` says more than what follows from `before` by itself:
    /// that something plays on is no news.
    private static func news(_ now: Snapshot, since before: Snapshot, passed: TimeInterval) -> Bool {
        var expected = before
        for index in expected.sessions.indices where !expected.sessions[index].paused && !expected.sessions[index].loading {
            let same = now.sessions.first { $0.id == expected.sessions[index].id }
            let would = expected.sessions[index].positionMs + Int64(passed * 1000)
            if let same, abs(same.positionMs - would) < 3000 {
                expected.sessions[index].positionMs = same.positionMs
            }
        }
        return expected != now
    }

    /// Tells the watch how things stand, when that is news.
    private func tell() async {
        guard WCSession.isSupported() else { return }
        let session = WCSession.default
        guard session.activationState == .activated, session.isPaired, session.isWatchAppInstalled else { return }
        let now = await snapshot()
        if let told, !Self.news(now, since: told.snapshot, passed: Date().timeIntervalSince(told.at)) {
            return
        }
        // A watch that cannot be reached asks when it shows its page again.
        guard session.isReachable else { return }
        let data = Wire.encode(Reply(snapshot: now))
        session.sendMessageData(data, replyHandler: nil) { error in
            NSLog("girens: watch: %@", String(describing: error))
        }
        told = (now, Date())
    }

    // MARK: Pictures

    /// The picture in `file` as a JPEG small enough to send: no larger than
    /// `pixels` each way, and coarser until it fits a message.
    static func small(_ file: String, pixels: Int) -> Data? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: file) as CFURL, nil) else { return nil }
        // What is left of a message once a picture is written as text in it.
        let most = messageLimit * 2 / 3
        var side = pixels
        for quality in [0.7, 0.5, 0.35, 0.35, 0.35] {
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: side,
            ]
            guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
                return nil
            }
            let data = NSMutableData()
            guard let written = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil)
            else { return nil }
            CGImageDestinationAddImage(
                written, image, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary
            )
            guard CGImageDestinationFinalize(written) else { return nil }
            if data.length <= most {
                return data as Data
            }
            if quality <= 0.35 {
                side = side * 3 / 4
            }
        }
        return nil
    }
}

extension WatchHost: WCSessionDelegate {
    nonisolated func session(
        _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
    ) {
        if let error {
            NSLog("girens: watch: %@", String(describing: error))
        }
        Task { @MainActor in await self.tell() }
    }

    nonisolated func sessionDidBecomeInactive(_ session: WCSession) {}

    /// The user took another watch: the session is opened again for that one.
    nonisolated func sessionDidDeactivate(_ session: WCSession) {
        session.activate()
    }

    nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
        Task { @MainActor in
            // A watch that just opened its page is told again, whatever was told before.
            self.told = nil
            await self.tell()
        }
    }

    nonisolated func session(
        _ session: WCSession, didReceiveMessageData data: Data, replyHandler: @escaping (Data) -> Void
    ) {
        Task { @MainActor in
            replyHandler(await self.answer(data))
        }
    }

    /// A file for the watch got there, or the system gave up on it.
    nonisolated func session(_ session: WCSession, didFinish fileTransfer: WCSessionFileTransfer, error: Error?) {
        let file = fileTransfer.file.fileURL
        Task { @MainActor in
            WatchCarrier.shared.arrived(file, error: error)
        }
    }

    /// A question that waits for no answer.
    nonisolated func session(_ session: WCSession, didReceiveMessageData data: Data) {
        Task { @MainActor in
            _ = await self.answer(data)
        }
    }
}
#endif
