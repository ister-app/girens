import Foundation

/// The version of what the watch and the phone say to each other. The two
/// apps come in one package, but the watch gets its half later than the
/// phone does: for a while one of them is newer.
///
/// What is added must be something the other half can do without (a field
/// that may be missing, a question that may be refused); the number goes up
/// only when that cannot be done, and the older half then says to update.
public let linkVersion = 1

// MARK: What the watch asks

/// What a player is told to do.
public enum Control: String, Codable, Sendable, CaseIterable {
    case play, pause, next, previous
    /// `value` seconds on from where it is, or back.
    case seekBy
    /// To `value` milliseconds.
    case seekTo
    /// `value` from 0 to 100.
    case volume
}

/// A question of the watch, or something it wants done. It is written as
/// plain fields, each of which may be missing, so that a phone that does
/// not know a question can still read which one it is and refuse it.
public struct Request: Codable, Equatable, Sendable {
    public var version: Int
    /// `state`, `control`, `queue`, `skipTo`, `deck`, `play`, `cover`,
    /// `shelf`, `carry`, `heard`, `browse` or `passport`.
    public var what: String
    /// The session it is about.
    public var session: String?
    /// One of `Control`.
    public var control: String?
    public var value: Int64?
    /// The item to play, or whose picture is asked.
    public var item: String?
    /// Which picture of the item.
    public var picture: String?
    /// The player to play on; the phone itself when missing.
    public var device: String?
    /// How many pixels wide and high the picture is shown.
    public var pixels: Int?
    /// How far the user got in what the watch carries.
    public var marks: [Mark]?

    public init(what: String) {
        version = linkVersion
        self.what = what
    }

    /// How things stand.
    public static var state: Request { Request(what: "state") }

    public static func control(_ control: Control, session: String, value: Int64? = nil) -> Request {
        var request = Request(what: "control")
        request.session = session
        request.control = control.rawValue
        request.value = value
        return request
    }

    /// What the player of a session has in its queue.
    public static func queue(session: String) -> Request {
        var request = Request(what: "queue")
        request.session = session
        return request
    }

    /// Has a session play the entry at `index` of its queue.
    public static func skipTo(session: String, index: Int) -> Request {
        var request = Request(what: "skipTo")
        request.session = session
        request.value = Int64(index)
        return request
    }

    /// What the user was watching or listening to, to go on with.
    public static var deck: Request { Request(what: "deck") }

    /// Plays an item on a player, or on the phone itself.
    public static func play(item: String, device: String? = nil) -> Request {
        var request = Request(what: "play")
        request.item = item
        request.device = device
        return request
    }

    public static func cover(item: String, picture: String, pixels: Int) -> Request {
        var request = Request(what: "cover")
        request.item = item
        request.picture = picture
        request.pixels = pixels
        return request
    }

    /// What there is to take along on the watch.
    public static var shelf: Request { Request(what: "shelf") }

    /// What the watch needs to reach the server by itself, as the user of
    /// the phone.
    public static var passport: Request { Request(what: "passport") }

    /// What is in something of the library: an album, a show, a list. The
    /// libraries themselves without `item`.
    /// From `offset` on, where there is more than one answer holds.
    public static func browse(item: String? = nil, offset: Int = 0) -> Request {
        var request = Request(what: "browse")
        request.item = item
        request.value = offset == 0 ? nil : Int64(offset)
        return request
    }

    /// Has the phone send something along: an album, a book, a list, or one
    /// item.
    public static func carry(item: String) -> Request {
        var request = Request(what: "carry")
        request.item = item
        return request
    }

    /// How far the user got in what the watch carries, while the phone was
    /// out of reach.
    public static func heard(_ marks: [Mark]) -> Request {
        var request = Request(what: "heard")
        request.marks = marks
        return request
    }
}

/// A request as the phone handles it; `nil` for one it does not know.
public enum Ask: Equatable, Sendable {
    case state
    case control(Control, session: String, value: Int64?)
    case queue(session: String)
    case skipTo(session: String, index: Int)
    case deck
    case play(item: String, device: String?)
    case cover(item: String, picture: String, pixels: Int)
    case shelf
    case browse(item: String?, offset: Int)
    case passport
    case carry(item: String)
    case heard([Mark])
}

extension Request {
    public var ask: Ask? {
        switch what {
        case "state":
            return .state
        case "control":
            guard let session, let control = control.flatMap(Control.init(rawValue:)) else { return nil }
            // What needs a number is nothing without one.
            if [.seekBy, .seekTo, .volume].contains(control), value == nil {
                return nil
            }
            return .control(control, session: session, value: value)
        case "queue":
            return session.map { .queue(session: $0) }
        case "skipTo":
            guard let session, let value, value >= 0 else { return nil }
            return .skipTo(session: session, index: Int(value))
        case "deck":
            return .deck
        case "play":
            return item.map { .play(item: $0, device: device) }
        case "cover":
            guard let item, let picture else { return nil }
            // A watch is some 200 points wide: no more than it can show.
            return .cover(item: item, picture: picture, pixels: min(max(pixels ?? 200, 40), 600))
        case "shelf":
            return .shelf
        case "passport":
            return .passport
        case "browse":
            return .browse(item: item, offset: Int(max(0, value ?? 0)))
        case "carry":
            return item.map { .carry(item: $0) }
        case "heard":
            return marks.map { .heard($0) }
        default:
            return nil
        }
    }
}

// MARK: What the phone tells

/// Where the app on the phone is.
public enum Stage: String, Codable, Sendable {
    /// Starting: it does not know yet.
    case starting
    /// No server is signed in, or none is chosen.
    case signedOut
    /// On a server.
    case ready
    /// Something a newer phone tells that this watch does not know.
    case other

    public init(from decoder: Decoder) throws {
        let written = try decoder.singleValueContainer().decode(String.self)
        self = Stage(rawValue: written) ?? .other
    }
}

/// Something that plays, on the phone or on another player.
public struct Session: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var title: String
    public var subtitle: String?
    /// The name of the player; none for the phone itself.
    public var device: String?
    /// What the server knows that player by, where the phone tells: a
    /// watch that is a player itself knows its own by it.
    public var deviceId: String?
    /// Whose it is, when it is someone else's.
    public var user: String?
    /// Whether it plays on the phone itself.
    public var here: Bool
    /// Whether it is of the user of the phone.
    public var mine: Bool
    public var paused: Bool
    /// Whether it is still being fetched.
    public var loading: Bool
    public var positionMs: Int64
    public var durationMs: Int64?
    /// 0–100, where the watch sets it; none where the buttons of the device do.
    public var volume: Int?
    /// Whether the user may control it.
    public var controllable: Bool
    public var hasNext: Bool
    public var hasPrevious: Bool
    /// Whether its queue can be asked for.
    public var hasQueue: Bool
    public var video: Bool
    /// The item it plays and which picture of it is its cover.
    public var item: String?
    public var picture: String?

    public init(
        id: String, title: String, subtitle: String? = nil, device: String? = nil, deviceId: String? = nil,
        user: String? = nil,
        here: Bool = false, mine: Bool = true, paused: Bool = false, loading: Bool = false,
        positionMs: Int64 = 0, durationMs: Int64? = nil, volume: Int? = nil, controllable: Bool = true,
        hasNext: Bool = true, hasPrevious: Bool = true, hasQueue: Bool = false, video: Bool = false,
        item: String? = nil, picture: String? = nil
    ) {
        self.id = id
        self.title = title
        self.subtitle = subtitle
        self.device = device
        self.deviceId = deviceId
        self.user = user
        self.here = here
        self.mine = mine
        self.paused = paused
        self.loading = loading
        self.positionMs = positionMs
        self.durationMs = durationMs
        self.volume = volume
        self.controllable = controllable
        self.hasNext = hasNext
        self.hasPrevious = hasPrevious
        self.hasQueue = hasQueue
        self.video = video
        self.item = item
        self.picture = picture
    }
}

/// A player something can be started on.
public struct Device: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var platform: String
    public var online: Bool

    public init(id: String, name: String, platform: String = "", online: Bool = true) {
        self.id = id
        self.name = name
        self.platform = platform
        self.online = online
    }
}

/// How things stand on the phone: all of it, each time, so that the watch
/// never has to piece it together.
public struct Snapshot: Codable, Equatable, Sendable {
    public var stage: Stage
    /// The name of the server.
    public var server: String?
    /// What plays; that of the phone itself is the one with `here`.
    public var sessions: [Session]
    /// The other players that are on.
    public var devices: [Device]

    public init(stage: Stage, server: String? = nil, sessions: [Session] = [], devices: [Device] = []) {
        self.stage = stage
        self.server = server
        self.sessions = sessions
        self.devices = devices
    }
}

/// An item in a list on the watch.
public struct Entry: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var title: String
    public var subtitle: String?
    public var picture: String?
    public var video: Bool
    /// How far the user is in it, from 0 to 1.
    public var progress: Double?
    /// How many pieces it holds, where it is more than one.
    public var count: Int?
    /// Whether there is something in it to look at: an album, a library.
    public var opens: Bool?
    /// Whether it can be taken along on the watch.
    public var carries: Bool?

    public init(
        id: String, title: String, subtitle: String? = nil, picture: String? = nil, video: Bool = false,
        progress: Double? = nil, count: Int? = nil, opens: Bool? = nil, carries: Bool? = nil
    ) {
        self.count = count
        self.opens = opens
        self.carries = carries
        self.id = id
        self.title = title
        self.subtitle = subtitle
        self.picture = picture
        self.video = video
        self.progress = progress
    }
}

/// What the phone knows of who the user is and which server they use, for
/// a watch that reaches the server by itself: it signs in as the phone
/// does, and is a device of its own to the server.
public struct Passport: Codable, Equatable, Sendable {
    /// What the core keeps in its settings of the account and the server.
    public var settings: [String: String]
    /// The tokens, by what the core looks them up with.
    public var keys: [String: String]
    /// The files in which the core keeps its accounts, by where they are
    /// in its folder.
    public var files: [String: Data]

    public init(settings: [String: String], keys: [String: String], files: [String: Data]) {
        self.settings = settings
        self.keys = keys
        self.files = files
    }

    /// The settings that tell one device from another: a watch keeps its
    /// own of these.
    public static let ownSettings: Set<String> = ["client-identifier", "name", "volume-level", "system-player"]
}

/// The queue of a player.
public struct QueueList: Codable, Equatable, Sendable {
    public var entries: [Entry]
    /// Which of them plays.
    public var playing: Int?
    /// Where the first of them is in the whole queue, when the queue is too
    /// long to tell all of: an entry is skipped to by where it is in the whole.
    public var offset: Int?

    public init(entries: [Entry], playing: Int? = nil, offset: Int? = nil) {
        self.entries = entries
        self.playing = playing
        self.offset = offset
    }

    /// What fits a message of the whole queue: `around` entries each way of
    /// the one that plays.
    public static func part(of entries: [Entry], playing: Int?, around: Int = 40) -> QueueList {
        guard entries.count > around * 2 else {
            return QueueList(entries: entries, playing: playing)
        }
        let centre = min(max(0, playing ?? 0), entries.count - 1)
        let first = min(max(0, centre - around), entries.count - around * 2)
        let shown = Array(entries[first..<first + around * 2])
        return QueueList(entries: shown, playing: playing.map { $0 - first }, offset: first)
    }

    /// Where the entry at `index` of `entries` is in the whole queue.
    public func place(of index: Int) -> Int {
        index + (offset ?? 0)
    }
}

/// Why the phone did not do what was asked.
public enum Refusal: String, Codable, Sendable {
    /// The question is one this phone does not know: it is older.
    case unknown
    /// The phone is newer than the watch can follow.
    case update
    /// It was tried and did not work; `message` says what.
    case failed
    case other

    public init(from decoder: Decoder) throws {
        let written = try decoder.singleValueContainer().decode(String.self)
        self = Refusal(rawValue: written) ?? .other
    }
}

/// What the phone answers, and what it tells by itself when things change.
/// How things stand is in every answer that can carry it.
public struct Reply: Codable, Equatable, Sendable {
    public var version: Int
    public var snapshot: Snapshot?
    public var queue: QueueList?
    public var deck: [Entry]?
    /// What there is to take along on the watch.
    public var shelf: [Entry]?
    /// What the phone is sending along, or just did.
    public var carrying: [Carrying]?
    /// What is in what was asked to browse.
    public var found: [Entry]?
    /// Whether there is more of it after these.
    public var more: Bool?
    /// What the watch needs to reach the server by itself.
    public var passport: Passport?
    /// A picture, as a JPEG.
    public var image: Data?
    public var refusal: Refusal?
    /// A sentence for the user.
    public var message: String?

    public init(
        snapshot: Snapshot? = nil, queue: QueueList? = nil, deck: [Entry]? = nil, image: Data? = nil,
        refusal: Refusal? = nil, message: String? = nil, shelf: [Entry]? = nil, carrying: [Carrying]? = nil,
        found: [Entry]? = nil, more: Bool? = nil, passport: Passport? = nil
    ) {
        self.passport = passport
        self.found = found
        self.more = more
        self.shelf = shelf
        self.carrying = carrying
        version = linkVersion
        self.snapshot = snapshot
        self.queue = queue
        self.deck = deck
        self.image = image
        self.refusal = refusal
        self.message = message
    }
}

// MARK: On the way

/// The most a message may weigh. The system refuses one that is too large,
/// and does not say how large that is; this is well under what it takes.
public let messageLimit = 60_000

public enum Wire {
    public static func encode(_ request: Request) -> Data {
        // A request is a few plain fields: writing it cannot fail.
        (try? JSONEncoder().encode(request)) ?? Data()
    }

    public static func encode(_ reply: Reply) -> Data {
        if let data = try? JSONEncoder().encode(reply), data.count <= messageLimit {
            return data
        }
        // Too much to send: without the picture, and then only that it failed.
        var smaller = reply
        smaller.image = nil
        if let data = try? JSONEncoder().encode(smaller), data.count <= messageLimit {
            return data
        }
        return (try? JSONEncoder().encode(Reply(refusal: .failed))) ?? Data()
    }

    /// What the watch sent; `nil` for what cannot be read at all.
    public static func request(_ data: Data) -> Request? {
        try? JSONDecoder().decode(Request.self, from: data)
    }

    /// What the phone sent. What a newer phone writes that this watch cannot
    /// read comes out as a refusal to update, not as nothing.
    public static func reply(_ data: Data) -> Reply {
        if let reply = try? JSONDecoder().decode(Reply.self, from: data) {
            if reply.version > linkVersion, reply.snapshot == nil, reply.refusal == nil,
               reply.queue == nil, reply.deck == nil, reply.image == nil, reply.shelf == nil,
               reply.carrying == nil, reply.found == nil, reply.passport == nil {
                return Reply(refusal: .update)
            }
            return reply
        }
        struct Versioned: Decodable { var version: Int }
        let version = (try? JSONDecoder().decode(Versioned.self, from: data))?.version ?? 0
        return Reply(refusal: version > linkVersion ? .update : .failed)
    }
}
