import SwiftUI
import WatchLink

/// What the watch knows and asks: `WatchState` with the phone behind it.
@MainActor
final class WatchStore: ObservableObject {
    @Published private(set) var state = WatchState()
    /// The queue that was asked for last, and of which session.
    @Published private(set) var queue: QueueList?
    @Published private(set) var queueOf: String?
    /// What there is to go on with; `nil` until the phone told.
    @Published private(set) var deck: [Entry]?
    /// The item that is being started.
    @Published private(set) var starting: String?
    /// What the watch carries, to play by itself.
    @Published private(set) var luggage: Luggage
    /// What there is to take along; `nil` until the phone told.
    @Published private(set) var shelf: [Entry]?
    /// What the phone is sending along, or just did.
    @Published private(set) var carrying: [Carrying] = []

    private let phone: Phone
    private let trunk: Trunk
    private let player: OwnPlayer
    /// What the phone is being told the user heard.
    private var telling = false
    private var asking: Task<Void, Never>?
    private var turning: Task<Void, Never>?
    private let pictures = NSCache<NSString, UIImage>()
    /// The picture that is being fetched: one at a time, as each is a
    /// question to the phone.
    private var fetching: Task<Void, Never>?

    /// The time, as `WatchState` is told it.
    var now: Double { Date().timeIntervalSince1970 }

    init(phone: Phone, trunk: Trunk, player: OwnPlayer) {
        self.phone = phone
        self.trunk = trunk
        self.player = player
        luggage = trunk.luggage
        phone.told = { [weak self] reply in self?.take(reply) }
        phone.reached = { [weak self] reach in self?.reached(reach) }
        phone.received = { [weak self] piece, cover in
            guard let self else { return }
            self.trunk.take(piece, cover: cover)
            self.luggage = self.trunk.luggage
            self.covers.removeObject(forKey: piece.group as NSString)
            // What was sent for to play plays once there is something of it.
            if self.wanted == piece.group {
                self.wanted = nil
                self.play(group: piece.group)
            }
        }
        player.changed = { [weak self] in self?.ownChanged() }
        player.heard = { [weak self] piece, position, ended in
            guard let self else { return }
            self.trunk.change { $0.played(piece.id, group: piece.group, positionMs: position, ended: ended) }
            self.luggage = self.trunk.luggage
            self.tellHeard()
        }
        player.failed = { [weak self] text in
            guard let self else { return }
            self.state.say(text, at: self.now)
        }
        phone.start()
    }

    /// The page shows, or no longer: while it shows the phone is asked how
    /// things stand every few seconds. That also wakes the app there.
    func shows(_ shown: Bool) {
        asking?.cancel()
        asking = nil
        guard shown else { return }
        asking = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refresh()
                try? await Task.sleep(nanoseconds: 3_000_000_000)
            }
        }
    }

    func refresh() async {
        take(await phone.ask(.state))
    }

    private func take(_ reply: Reply?) {
        guard let reply else {
            state.lost()
            return
        }
        state.ownDevice = phone.ownDevice
        state.received(reply, at: now)
        if let queue = reply.queue {
            self.queue = queue
        }
        if let deck = reply.deck {
            self.deck = deck
        }
        if let shelf = reply.shelf {
            self.shelf = shelf
        }
        if let carrying = reply.carrying, carrying != self.carrying {
            self.carrying = carrying
        }
        if reply.refusal == nil {
            tellHeard()
        }
    }

    /// The answer to something the user asked for: that none came is said.
    private func takeAnswer(_ reply: Reply?) {
        take(reply)
        if reply == nil {
            state.say(L("watch_no_answer"), at: now)
        }
    }

    private func reached(_ reach: Reach) {
        switch reach {
        case .near:
            state.found()
            Task { await refresh() }
        case .away:
            state.lost()
        case .notInstalled:
            state.companionMissing()
        }
    }

    // MARK: What the user does

    func choose(_ session: String?) {
        state.choose(session)
    }

    func clearMessage() {
        state.clearMessage(at: now)
    }

    func send(_ control: Control, to session: Session, value: Int64? = nil) {
        if session.id == WatchState.ownSession {
            if control == .seekTo || control == .seekBy {
                // The bar goes there at once; the player follows.
                let from = state.sessions(at: now).first { $0.id == session.id }?.positionMs ?? 0
                let to = control == .seekTo ? value ?? 0 : from + (value ?? 0) * 1000
                state.sent(.seekTo, session: session.id, value: to, at: now)
                player.seek(to: to)
                return
            }
            own(control, value: value)
            return
        }
        state.sent(control, session: session.id, value: value, at: now)
        Task {
            takeAnswer(await phone.ask(.control(control, session: session.id, value: value)))
        }
    }

    /// The crown was turned: it shows at once, and the player is told once
    /// the crown rests.
    func turn(volume: Int, of session: Session) {
        if session.id == WatchState.ownSession {
            player.volume = volume
            return
        }
        state.sent(.volume, session: session.id, value: Int64(volume), at: now)
        turning?.cancel()
        turning = Task {
            try? await Task.sleep(nanoseconds: 250_000_000)
            guard !Task.isCancelled else { return }
            take(await phone.ask(.control(.volume, session: session.id, value: Int64(volume))))
        }
    }

    func loadQueue(of session: String) {
        if session == WatchState.ownSession {
            queueOf = session
            queue = ownQueue
            return
        }
        if queueOf != session {
            queue = nil
        }
        queueOf = session
        Task {
            take(await phone.ask(.queue(session: session)))
        }
    }

    func skip(to index: Int, in session: String) {
        if session == WatchState.ownSession {
            player.skip(to: index)
            return
        }
        Task {
            takeAnswer(await phone.ask(.skipTo(session: session, index: index)))
            take(await phone.ask(.queue(session: session)))
        }
    }

    func loadDeck() {
        Task {
            take(await phone.ask(.deck))
        }
    }

    /// Plays an item on a player, or on the phone itself; `done` is told
    /// once it plays.
    func play(_ entry: Entry, on device: WatchLink.Device?, done: @escaping () -> Void) {
        guard starting == nil else { return }
        if device == nil, phone.alone, !entry.video {
            // There is no iPhone to play it: the watch does.
            if playCarried(entry) {
                done()
            } else {
                carry(entry, thenPlay: true, started: done)
            }
            return
        }
        starting = entry.id
        Task {
            let reply = await phone.ask(.play(item: entry.id, device: device?.id))
            starting = nil
            takeAnswer(reply)
            guard let sessions = reply?.snapshot?.sessions, reply?.refusal == nil else { return }
            // What was just started is what the watch shows.
            let started = device == nil
                ? sessions.first(where: \.here)
                : sessions.last { !$0.here && $0.device == device?.name }
            if let started {
                state.choose(started.id)
                done()
            }
        }
    }

    // MARK: What the watch carries

    /// The picture of something the watch carries, by this name among the
    /// pictures: it is on the watch, not asked of the phone.
    static let carriedPicture = "carried"

    private let covers = NSCache<NSString, UIImage>()

    private var ownQueue: QueueList? {
        player.playing.map { playing in
            QueueList(entries: playing.queue.map {
                Entry(id: $0.group, title: $0.title, subtitle: $0.subtitle, picture: Self.carriedPicture)
            }, playing: playing.index)
        }
    }

    /// What the player of the watch does is what the pages show.
    private func ownChanged() {
        let session = player.playing.map { playing in
            let piece = playing.piece
            return Session(
                id: WatchState.ownSession, title: piece.title,
                // A chapter says its book; a song who made it.
                subtitle: piece.resumes && piece.group != piece.id ? piece.groupTitle : piece.subtitle ?? piece.groupTitle,
                paused: playing.paused, loading: playing.loading, positionMs: playing.positionMs,
                durationMs: piece.durationMs, volume: player.volume, hasNext: playing.index + 1 < playing.queue.count,
                hasPrevious: true, hasQueue: playing.queue.count > 1,
                // A chapter or a talk is moved through by seconds, as a film is.
                video: piece.resumes, item: piece.group, picture: Self.carriedPicture
            )
        }
        state.plays(session, at: now)
        if queueOf == WatchState.ownSession {
            queue = ownQueue
        }
    }

    private func own(_ control: Control, value: Int64?) {
        switch control {
        case .play: player.resume()
        case .pause: player.pause()
        case .next: player.next()
        case .previous: player.previous()
        case .seekTo, .seekBy: break
        case .volume: player.volume = Int(value ?? 0)
        }
    }

    /// Plays a group the watch carries: from `piece`, or from where the
    /// user was in it.
    func play(group id: String, from piece: String? = nil) {
        guard let group = luggage.group(id), let start = piece ?? group.next?.id,
              let index = group.pieces.firstIndex(where: { $0.id == start }) else { return }
        let trunk = trunk
        player.play(group.pieces, at: index) { trunk.file(of: $0) }
        state.choose(WatchState.ownSession)
    }

    func remove(group: String) {
        if player.playing?.piece.group == group {
            player.stop()
        }
        trunk.remove(group: group)
        luggage = trunk.luggage
    }

    /// What was found in what was browsed, by what it was; the libraries
    /// under "".
    @Published private(set) var found: [String: [Entry]] = [:]
    /// Of which of them the phone has more to tell.
    @Published private(set) var hasMore: Set<String> = []
    private var browsing: Set<String> = []

    /// Asks what is in `item`; with `more`, what comes after what is known.
    func browse(_ item: String?, more: Bool = false) {
        let key = item ?? ""
        guard browsing.insert(key).inserted else { return }
        let known = more ? found[key] ?? [] : []
        Task {
            let reply = await phone.ask(.browse(item: item, offset: known.count))
            browsing.remove(key)
            takeAnswer(reply)
            if let entries = reply?.found {
                let ids = Set(known.map(\.id))
                found[key] = known + entries.filter { !ids.contains($0.id) }
                if reply?.more == true, !entries.isEmpty {
                    hasMore.insert(key)
                } else {
                    hasMore.remove(key)
                }
            } else if found[item ?? ""] == nil, reply != nil {
                // A phone that does not know the question, or could not tell.
                found[item ?? ""] = []
            }
        }
    }

    func loadShelf() {
        Task {
            take(await phone.ask(.shelf))
        }
    }

    /// What was sent for to play on the watch, and is not there yet.
    private var wanted: String?

    /// Whether the watch has it: as a group, or as a piece of one.
    func carries(_ entry: Entry) -> Bool {
        luggage.groups.contains { $0.id == entry.id || $0.pieces.contains { $0.id == entry.id } }
    }

    /// Plays what the watch has of `entry`; `false` when it has nothing of it.
    func playCarried(_ entry: Entry) -> Bool {
        if luggage.group(entry.id) != nil {
            play(group: entry.id)
            return true
        }
        guard let group = luggage.groups.first(where: { $0.pieces.contains { $0.id == entry.id } }) else {
            return false
        }
        play(group: group.id, from: entry.id)
        return true
    }

    /// Has the phone send something along; with `thenPlay` it plays on the
    /// watch once there is something of it. `started` is told when it plays
    /// at once, and `fetched` when it has to get to the watch first.
    func carry(
        _ entry: Entry, thenPlay: Bool = false, started: @escaping () -> Void = {},
        fetched: @escaping () -> Void = {}
    ) {
        if thenPlay, starting == nil {
            // A watch that reaches the server plays it at once, without a copy.
            starting = entry.id
            Task {
                let streams = await phone.stream(entry.id)
                starting = nil
                if streams {
                    state.choose(WatchState.ownSession)
                    started()
                } else {
                    fetch(entry, thenPlay: true)
                    fetched()
                }
            }
            return
        }
        fetch(entry, thenPlay: thenPlay)
        fetched()
    }

    private func fetch(_ entry: Entry, thenPlay: Bool) {
        if thenPlay {
            wanted = entry.id
        }
        // It shows at once, until the phone tells how far it is.
        if !carrying.contains(where: { $0.id == entry.id && $0.stage != .failed && $0.stage != .done }) {
            carrying.removeAll { $0.id == entry.id }
            carrying.append(Carrying(id: entry.id, title: entry.title, stage: .fetching, count: entry.count ?? 1))
        }
        state.say(L("watch_fetching"), at: now)
        Task {
            let reply = await phone.ask(.carry(item: entry.id))
            takeAnswer(reply)
            if reply == nil || reply?.refusal != nil {
                if wanted == entry.id {
                    wanted = nil
                }
                carrying.removeAll { $0.id == entry.id }
            }
        }
    }

    /// Tells the phone how far the user got in what the watch carries,
    /// when there is something to tell and the phone can be asked.
    private func tellHeard() {
        let marks = luggage.marks
        guard !marks.isEmpty, !telling, state.reachable else { return }
        telling = true
        Task {
            let reply = await phone.ask(.heard(marks))
            telling = false
            if let reply, reply.refusal == nil {
                trunk.change { $0.told(marks) }
                luggage = trunk.luggage
            }
        }
    }

    /// The picture of an item, `pixels` wide; `nil` when there is none.
    func picture(item: String, picture: String, pixels: Int) async -> UIImage? {
        if picture == Self.carriedPicture {
            if let known = covers.object(forKey: item as NSString) {
                return known
            }
            guard let image = trunk.cover(of: item) else { return nil }
            covers.setObject(image, forKey: item as NSString)
            return image
        }
        let key = "\(item)|\(picture)|\(pixels)" as NSString
        if let known = pictures.object(forKey: key) {
            return known
        }
        let before = fetching
        let fetch = Task { () -> UIImage? in
            await before?.value
            if let known = pictures.object(forKey: key) {
                return known
            }
            let reply = await phone.ask(.cover(item: item, picture: picture, pixels: pixels))
            guard let data = reply?.image, let image = UIImage(data: data) else { return nil }
            pictures.setObject(image, forKey: key)
            return image
        }
        fetching = Task { _ = await fetch.value }
        return await fetch.value
    }
}
