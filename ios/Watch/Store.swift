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

    private let phone: Phone
    private var asking: Task<Void, Never>?
    private var turning: Task<Void, Never>?
    private let pictures = NSCache<NSString, UIImage>()
    /// The picture that is being fetched: one at a time, as each is a
    /// question to the phone.
    private var fetching: Task<Void, Never>?

    /// The time, as `WatchState` is told it.
    var now: Double { Date().timeIntervalSince1970 }

    init(phone: Phone) {
        self.phone = phone
        phone.told = { [weak self] reply in self?.take(reply) }
        phone.reached = { [weak self] reach in self?.reached(reach) }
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
        state.received(reply, at: now)
        if let queue = reply.queue {
            self.queue = queue
        }
        if let deck = reply.deck {
            self.deck = deck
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
        state.sent(control, session: session.id, value: value, at: now)
        Task {
            takeAnswer(await phone.ask(.control(control, session: session.id, value: value)))
        }
    }

    /// The crown was turned: it shows at once, and the player is told once
    /// the crown rests.
    func turn(volume: Int, of session: Session) {
        state.sent(.volume, session: session.id, value: Int64(volume), at: now)
        turning?.cancel()
        turning = Task {
            try? await Task.sleep(nanoseconds: 250_000_000)
            guard !Task.isCancelled else { return }
            take(await phone.ask(.control(.volume, session: session.id, value: Int64(volume))))
        }
    }

    func loadQueue(of session: String) {
        if queueOf != session {
            queue = nil
        }
        queueOf = session
        Task {
            take(await phone.ask(.queue(session: session)))
        }
    }

    func skip(to index: Int, in session: String) {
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
    func play(_ entry: Entry, on device: Device?, done: @escaping () -> Void) {
        guard starting == nil else { return }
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

    /// The picture of an item, `pixels` wide; `nil` when there is none.
    func picture(item: String, picture: String, pixels: Int) async -> UIImage? {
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
