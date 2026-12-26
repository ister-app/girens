import Foundation

/// Whether the watch has word of the phone.
public enum LinkStatus: Equatable, Sendable {
    /// Nothing was heard yet.
    case waiting
    /// The phone answers.
    case connected
    /// The phone cannot be reached; what shows is what it told last.
    case unreachable
    /// The app on the phone is not installed.
    case notInstalled
}

/// What the page of the watch shows in the place of a player.
public enum Notice: Equatable, Sendable {
    /// Still waiting for the first word.
    case waiting
    case unreachable
    case notInstalled
    /// The phone has no server to show.
    case signedOut
    /// One of the two apps is too old for the other.
    case update
    /// Nothing plays: there is something to choose instead.
    case nothingPlays
}

/// Something the watch told a player to do, shown as done until the phone
/// tells how it really is.
struct Expected: Equatable, Sendable {
    var session: String
    var paused: Bool?
    var positionMs: Int64?
    var volume: Int?
    /// When the place it is at was set, to count on from.
    var at: Double
    /// Until when what the phone tells is not believed over it.
    var until: Double
    /// Until when the place that was asked for shows, while the player has
    /// not told that it got there: 0 when no place is waited for.
    var seekUntil = 0.0

    /// Whether `told` says the player got to the place that was asked for:
    /// it is there, or as far beyond it as it can have played since.
    func landed(_ told: Session, at now: Double) -> Bool {
        guard let positionMs else { return true }
        let played = Int64(max(0, now - at) * 1000)
        return told.positionMs >= positionMs - seekSlackMs && told.positionMs <= positionMs + played + seekSlackMs
    }
}

/// How long the watch shows what it asked for over what the phone tells:
/// an answer that was on its way before the player did it would otherwise
/// put the button back for a moment.
let settleSeconds = 2.0

/// How long the place that was asked for shows while the player does not
/// tell that it is there: a player that has to fetch what is at that place
/// takes seconds, and the bar does not go back to where it was meanwhile.
let seekSeconds = 15.0

/// How far from the place that was asked for a player may say it is, to
/// have got there.
let seekSlackMs: Int64 = 3000

/// All the watch knows. A value, changed by what happens: no screen and no
/// clock are in it, the time is handed in.
public struct WatchState: Equatable, Sendable {
    public private(set) var link: LinkStatus = .waiting
    public private(set) var snapshot: Snapshot?
    /// When `snapshot` came, by the clock of the watch.
    public private(set) var receivedAt: Double?
    /// The session the user chose to control.
    public private(set) var chosen: String?
    /// Whether one of the two apps has to be updated.
    public private(set) var outdated = false
    /// A sentence for the user, and when it came.
    public private(set) var message: String?
    public private(set) var messageAt: Double?
    var expected: Expected?
    /// What the watch plays itself, of what it carries, and when that was
    /// so by the clock of the watch.
    public private(set) var own: Session?
    public private(set) var ownAt: Double?

    /// What the server knows the watch by, when the watch is a player to it
    /// as well. The phone then tells of the watch as of any other player,
    /// which the watch leaves out: it shows itself already.
    public var ownDevice: String?

    /// The session of the watch itself, as it is named among the others.
    public static let ownSession = "watch"

    public init() {}

    // MARK: What happens

    /// The phone told how things stand.
    public mutating func received(_ snapshot: Snapshot, at now: Double) {
        var snapshot = snapshot
        if let ownDevice {
            // A server may write the same name in other letters.
            let own = ownDevice.lowercased()
            snapshot.devices.removeAll { $0.id.lowercased() == own }
            snapshot.sessions.removeAll { $0.deviceId?.lowercased() == own }
        }
        self.snapshot = snapshot
        receivedAt = now
        link = .connected
        outdated = false
        if let chosen, chosen != Self.ownSession, !snapshot.sessions.contains(where: { $0.id == chosen }) {
            // What was chosen stopped: back to what the watch picks itself.
            self.chosen = nil
        }
        if let expected, expected.session != Self.ownSession {
            if let told = snapshot.sessions.first(where: { $0.id == expected.session }) {
                arrived(told, at: now)
            } else {
                self.expected = nil
            }
        }
    }

    /// A player told where it is: what was asked of it is forgotten once it
    /// has done it, or has had its time.
    private mutating func arrived(_ told: Session, at now: Double) {
        guard var expected, expected.session == told.id else { return }
        if expected.seekUntil > 0, expected.landed(told, at: now) {
            // It is where it was sent: from here it is believed.
            expected.seekUntil = 0
            expected.positionMs = nil
        }
        self.expected = max(expected.until, expected.seekUntil) <= now ? nil : expected
    }

    /// An answer of the phone, whatever it carries.
    public mutating func received(_ reply: Reply, at now: Double) {
        if let snapshot = reply.snapshot {
            received(snapshot, at: now)
        } else if reply.refusal != .update {
            // It answered: it is there.
            link = .connected
        }
        switch reply.refusal {
        case .update:
            outdated = true
        case .unknown:
            // An older phone: it will do it once it is updated.
            outdated = true
        case .failed, .other, nil:
            break
        }
        if let text = reply.message, !text.isEmpty {
            message = text
            messageAt = now
        }
    }

    /// A question got no answer, or the system says the phone is away.
    public mutating func lost() {
        if link != .notInstalled {
            link = .unreachable
        }
        expected = nil
    }

    /// The system says the phone is near again; what shows is still old.
    public mutating func found() {
        if link == .unreachable || link == .notInstalled {
            link = snapshot == nil ? .waiting : .connected
        }
    }

    public mutating func companionMissing() {
        link = .notInstalled
    }

    /// The watch itself plays this, or with `nil` nothing any more.
    public mutating func plays(_ session: Session?, at now: Double) {
        own = session
        ownAt = session == nil ? nil : now
        if expected?.session == Self.ownSession {
            if let session {
                arrived(session, at: now)
            } else {
                expected = nil
            }
        }
        if session == nil, chosen == Self.ownSession {
            chosen = nil
        }
    }

    /// The user chose which session to control; `nil` leaves it to the watch.
    public mutating func choose(_ session: String?) {
        chosen = session
    }

    /// Something the watch itself has to say.
    public mutating func say(_ text: String, at now: Double) {
        message = text
        messageAt = now
    }

    /// The message was read, or showed long enough.
    public mutating func clearMessage(at now: Double, after seconds: Double = 0) {
        if let messageAt, now - messageAt >= seconds {
            message = nil
            self.messageAt = nil
        }
    }

    /// The watch told a player to do something: it shows as done at once.
    public mutating func sent(_ control: Control, session id: String, value: Int64? = nil, at now: Double) {
        guard let session = sessions(at: now).first(where: { $0.id == id }) else { return }
        var expected = self.expected?.session == id ? self.expected! : Expected(session: id, at: now, until: now)
        expected.until = now + settleSeconds
        switch control {
        case .play:
            // From where it stands now: it does not jump when it starts.
            expected.positionMs = session.positionMs
            expected.at = now
            expected.paused = false
        case .pause:
            expected.positionMs = session.positionMs
            expected.at = now
            expected.paused = true
        case .seekBy:
            let to = session.positionMs + (value ?? 0) * 1000
            expected.positionMs = min(max(0, to), session.durationMs ?? .max)
            expected.at = now
            expected.seekUntil = now + seekSeconds
        case .seekTo:
            expected.positionMs = min(max(0, value ?? 0), session.durationMs ?? .max)
            expected.at = now
            expected.seekUntil = now + seekSeconds
        case .volume:
            expected.volume = Int(min(max(0, value ?? 0), 100))
        case .next, .previous:
            // What comes is not known here: the phone tells.
            return
        }
        self.expected = expected
    }

    // MARK: What shows

    /// The sessions as they are at `now`: each as far as it will have played
    /// since the phone told, and with what the watch just asked of it.
    public func sessions(at now: Double) -> [Session] {
        var first: [Session] = []
        if let own, let ownAt {
            first = [shown(own, toldAt: ownAt, at: now)]
        }
        guard let snapshot, let receivedAt else { return first }
        return first + snapshot.sessions.map { shown($0, toldAt: receivedAt, at: now) }
    }

    /// A session as it is at `now`: as far as it will have played since it
    /// was told at `toldAt`, and with what the watch just asked of it.
    private func shown(_ told: Session, toldAt: Double, at now: Double) -> Session {
        var session = told
        var since = toldAt
        var moves = true
        if let expected, expected.session == session.id {
            let settles = expected.until > now
            if settles, let paused = expected.paused {
                session.paused = paused
            }
            if settles, let volume = expected.volume, session.volume != nil {
                session.volume = volume
            }
            if let position = expected.positionMs {
                if expected.seekUntil > now {
                    // It is on its way there, and plays on once it arrives.
                    session.positionMs = position
                    moves = false
                } else if settles {
                    session.positionMs = position
                    since = expected.at
                }
            }
        }
        if moves, !session.paused, !session.loading {
            let passed = Int64(max(0, now - since) * 1000)
            session.positionMs = min(session.positionMs + passed, session.durationMs ?? .max)
        }
        return session
    }

    /// The session the page shows: the one that was chosen, or else what
    /// plays on the phone, or what the user plays elsewhere, or anything
    /// that can be controlled.
    public func current(at now: Double) -> Session? {
        let sessions = sessions(at: now)
        if let chosen, let session = sessions.first(where: { $0.id == chosen }) {
            return session
        }
        // What the watch plays is what its buttons are for.
        if let own = sessions.first(where: { $0.id == Self.ownSession }), !own.paused {
            return own
        }
        let ranked = sessions.filter { $0.here || $0.controllable }.enumerated().min { one, other in
            let left = Self.rank(one.element), right = Self.rank(other.element)
            return left != right ? left < right : one.offset < other.offset
        }
        return ranked?.element
    }

    /// Lower is shown first.
    private static func rank(_ session: Session) -> Int {
        if session.id == ownSession {
            return 2
        }
        switch (session.here, session.mine, session.paused) {
        case (true, _, false): return 0
        case (false, true, false): return 1
        case (true, _, true): return 2
        case (false, true, true): return 3
        case (false, false, false): return 4
        case (false, false, true): return 5
        }
    }

    /// The sessions there are to choose from, the one of the phone first.
    public func choices(at now: Double) -> [Session] {
        sessions(at: now).filter { $0.here || $0.controllable }.sorted { one, other in
            Self.place(one) < Self.place(other)
        }
    }

    /// The watch first, then the phone, then the others.
    private static func place(_ session: Session) -> Int {
        session.id == ownSession ? 0 : session.here ? 1 : 2
    }

    /// What shows when there is no player to show; `nil` when there is one.
    public func notice(at now: Double) -> Notice? {
        // What the watch plays itself needs no phone to show.
        if own != nil, current(at: now)?.id == Self.ownSession {
            return nil
        }
        if outdated {
            return .update
        }
        guard let snapshot else {
            switch link {
            case .waiting, .connected: return .waiting
            case .unreachable: return .unreachable
            case .notInstalled: return .notInstalled
            }
        }
        if link == .notInstalled {
            return .notInstalled
        }
        switch snapshot.stage {
        case .starting:
            return link == .unreachable ? .unreachable : .waiting
        case .signedOut:
            return .signedOut
        case .other:
            return .update
        case .ready:
            break
        }
        if current(at: now) == nil {
            // What it told last is of no use when it cannot be asked to play.
            return link == .unreachable ? .unreachable : .nothingPlays
        }
        return nil
    }

    /// Whether what shows may be old: the phone does not answer.
    public var stale: Bool {
        link == .unreachable && snapshot != nil
    }

    /// Whether the phone can be asked for something now.
    public var reachable: Bool {
        link == .connected && !outdated && snapshot?.stage == .ready
    }

    /// The players something can be started on, besides the phone.
    public var devices: [Device] {
        (snapshot?.devices ?? []).filter(\.online)
    }
}

// MARK: How it is written

/// A time as a player shows it: `3:07`, `1:02:45`.
public func clock(_ milliseconds: Int64) -> String {
    let seconds = max(0, milliseconds) / 1000
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60)
    func two(_ number: Int64) -> String { number < 10 ? "0\(number)" : "\(number)" }
    return hours > 0 ? "\(hours):\(two(minutes)):\(two(rest))" : "\(minutes):\(two(rest))"
}

extension Session {
    /// How far it is, from 0 to 1; `nil` where its player tells no length.
    public var progress: Double? {
        guard let durationMs, durationMs > 0 else { return nil }
        return min(1, max(0, Double(positionMs) / Double(durationMs)))
    }

    /// How much is left, written as a time; `nil` where no length is told.
    public var remaining: String? {
        guard let durationMs, durationMs > 0 else { return nil }
        return "-" + clock(max(0, durationMs - positionMs))
    }
}
