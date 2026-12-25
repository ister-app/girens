import Foundation

/// Made-up answers of a phone, by name: what the pages of the watch are
/// tried with where there is no phone, and what a phone in a simulator
/// answers where there is no server.
public enum Fixture: String, CaseIterable, Sendable {
    /// Music on the phone, with a queue.
    case playing
    /// The same, paused.
    case paused
    /// A film on a television, nothing on the phone.
    case elsewhere
    /// Music on the phone and a film on a television.
    case two
    /// A server, nothing plays.
    case idle
    /// A server that knows no other players, nothing plays.
    case alone
    /// No server is signed in.
    case signedOut
    /// The phone is still starting.
    case starting
    /// The phone does not answer.
    case unreachable
    /// A title and names that do not fit a line.
    case long
    /// The phone does not answer, and the watch carries a book and an album.
    case carried

    static let song = Session(
        id: "here", title: "Weather Systems", subtitle: "Marit Olsen", here: true, positionMs: 62_000,
        durationMs: 245_000, hasQueue: true, item: "track-2", picture: "cover"
    )
    static let film = Session(
        id: "queue-tv", title: "The Long Way Round", subtitle: "2019", device: "Living room",
        positionMs: 1_800_000, durationMs: 6_300_000, volume: 40, hasNext: false, hasPrevious: false,
        video: true, item: "movie-1", picture: "cover"
    )
    static let devices = [
        Device(id: "device-tv", name: "Living room", platform: "Android"),
        Device(id: "device-pad", name: "iPad", platform: "iPadOS"),
        Device(id: "device-old", name: "Old laptop", platform: "Linux", online: false),
    ]

    /// How things stand; `nil` where the phone does not answer.
    public var snapshot: Snapshot? {
        switch self {
        case .playing:
            return Snapshot(stage: .ready, server: "Home", sessions: [Self.song], devices: Self.devices)
        case .paused:
            var song = Self.song
            song.paused = true
            return Snapshot(stage: .ready, server: "Home", sessions: [song], devices: Self.devices)
        case .elsewhere:
            return Snapshot(stage: .ready, server: "Home", sessions: [Self.film], devices: Self.devices)
        case .two:
            var guest = Self.film
            guest.id = "queue-guest"
            guest.title = "Night Shift"
            guest.subtitle = "S2 · E4"
            guest.device = "Bedroom"
            guest.user = "Noor"
            guest.mine = false
            guest.controllable = false
            return Snapshot(
                stage: .ready, server: "Home", sessions: [guest, Self.film, Self.song], devices: Self.devices
            )
        case .idle:
            return Snapshot(stage: .ready, server: "Home", devices: Self.devices)
        case .alone:
            return Snapshot(stage: .ready, server: "Home")
        case .signedOut:
            return Snapshot(stage: .signedOut)
        case .starting:
            return Snapshot(stage: .starting)
        case .unreachable, .carried:
            return nil
        case .long:
            var song = Self.song
            song.title = "Symphony No. 9 in D minor, Op. 125 “Choral”: IV. Presto – Allegro assai"
            song.subtitle = "Rotterdams Philharmonisch Orkest & Groot Omroepkoor"
            song.durationMs = 4_500_000
            song.positionMs = 3_725_000
            return Snapshot(
                stage: .ready, server: "Home", sessions: [song],
                devices: [Device(id: "device-long", name: "Televisie in de woonkamer beneden", platform: "tvOS")]
            )
        }
    }

    public var queue: QueueList {
        QueueList(entries: [
            Entry(id: "track-1", title: "Low Tide", subtitle: "Marit Olsen", picture: "cover"),
            Entry(id: "track-2", title: "Weather Systems", subtitle: "Marit Olsen", picture: "cover"),
            Entry(id: "track-3", title: "Harbour Lights", subtitle: "Marit Olsen", picture: "cover"),
            Entry(id: "track-4", title: "Northbound", subtitle: "Marit Olsen", picture: "cover"),
            Entry(id: "track-5", title: "Paper Boats", subtitle: "Marit Olsen", picture: "cover"),
        ], playing: 1)
    }

    public var deck: [Entry] {
        if self == .alone {
            return []
        }
        return [
            Entry(
                id: "episode-7", title: "The Crossing", subtitle: "Night Shift · S2 · E5", picture: "cover",
                video: true, progress: 0.4
            ),
            Entry(id: "book-3", title: "A Year of Tides", subtitle: "Chapter 12", picture: "cover", progress: 0.72),
            Entry(id: "movie-1", title: "The Long Way Round", subtitle: "2019", picture: "cover", video: true,
                  progress: 0.28),
        ]
    }

    /// What there is to take along.
    public var shelf: [Entry] {
        [
            Entry(id: "book-3", title: "A Year of Tides", subtitle: "Ines Varga", picture: "cover", progress: 0.72,
                  count: 3),
            Entry(id: "album-1", title: "Weather Systems", subtitle: "Marit Olsen", picture: "cover", count: 5),
            Entry(id: "talk-9", title: "The Lighthouse Keepers", subtitle: "Shorelines", picture: "cover"),
        ]
    }

    /// Anything there is to play or to take along, by what it is called.
    public func known(_ id: String) -> Entry? {
        let inside = [nil, "section:music", "section:books", "album-1"].flatMap { found(in: $0) }
        return (shelf + inside + deck).first { $0.id == id }
    }

    /// What is in the made-up library.
    public func found(in item: String?) -> [Entry] {
        switch item {
        case nil:
            return [
                Entry(id: "section:music", title: "Music", opens: true),
                Entry(id: "section:books", title: "Audiobooks", opens: true),
                Entry(id: "playlists", title: "Playlists", opens: true),
            ]
        case "section:music":
            return [
                Entry(id: "album-1", title: "Weather Systems", subtitle: "Marit Olsen", picture: "cover", count: 5,
                      opens: true, carries: true),
            ]
        case "section:books":
            return [
                Entry(id: "book-3", title: "A Year of Tides", subtitle: "Ines Varga", picture: "cover", count: 3,
                      opens: true, carries: true),
            ]
        case "album-1":
            return ["Low Tide", "Cold Front", "Isobars"].enumerated().map {
                Entry(id: "song-\($0.offset + 1)", title: $0.element, subtitle: "Marit Olsen", carries: true)
            }
        default:
            return []
        }
    }

    /// What a watch carries that was given `carried`: a book the user is
    /// in the middle of, and an album.
    public var luggage: Luggage {
        var luggage = Luggage()
        guard self == .carried else { return luggage }
        for (index, minutes) in [31, 28, 34].enumerated() {
            luggage.add(Carried(
                id: "chapter-\(index + 1)", title: "Chapter \(index + 11)", subtitle: "Ines Varga", group: "book-3",
                groupTitle: "A Year of Tides", index: index, durationMs: Int64(minutes) * 60_000,
                file: "chapter-\(index + 1).m4a", bytes: Int64(minutes) * 900_000,
                positionMs: index == 1 ? 540_000 : 0, resumes: true
            ))
        }
        for (index, entry) in queue.entries.enumerated() {
            luggage.add(Carried(
                id: entry.id, title: entry.title, subtitle: entry.subtitle, group: "album-1",
                groupTitle: "Weather Systems", index: index, durationMs: 245_000, file: "\(entry.id).m4a",
                bytes: 5_900_000
            ))
        }
        return luggage
    }

    /// What a phone that stands like this answers, and how it stands after:
    /// a control is done, as a real player would.
    public func answer(_ request: Request, snapshot: inout Snapshot?) -> Reply? {
        guard var now = snapshot else { return nil }
        guard request.version <= linkVersion, let ask = request.ask else {
            return Reply(snapshot: now, refusal: .unknown)
        }
        switch ask {
        case .state:
            return Reply(snapshot: now)
        case .control(let control, let id, let value):
            guard let index = now.sessions.firstIndex(where: { $0.id == id }) else {
                return Reply(snapshot: now, refusal: .failed, message: "Nothing plays there any more.")
            }
            var session = now.sessions[index]
            switch control {
            case .play: session.paused = false
            case .pause: session.paused = true
            case .seekBy:
                session.positionMs = min(max(0, session.positionMs + (value ?? 0) * 1000), session.durationMs ?? .max)
            case .seekTo: session.positionMs = min(max(0, value ?? 0), session.durationMs ?? .max)
            case .volume: session.volume = session.volume == nil ? nil : Int(value ?? 0)
            case .next, .previous:
                let entries = queue.entries
                let at = entries.firstIndex { $0.title == session.title } ?? 0
                let to = min(max(0, at + (control == .next ? 1 : -1)), entries.count - 1)
                session.title = entries[to].title
                session.item = entries[to].id
                session.positionMs = 0
            }
            now.sessions[index] = session
            snapshot = now
            return Reply(snapshot: now)
        case .queue(let id):
            var list = queue
            let title = now.sessions.first { $0.id == id }?.title
            list.playing = list.entries.firstIndex { $0.title == title }
            return Reply(snapshot: now, queue: list)
        case .skipTo(let id, let to):
            guard let index = now.sessions.firstIndex(where: { $0.id == id }), queue.entries.indices.contains(to) else {
                return Reply(snapshot: now, refusal: .failed)
            }
            now.sessions[index].title = queue.entries[to].title
            now.sessions[index].item = queue.entries[to].id
            now.sessions[index].positionMs = 0
            now.sessions[index].paused = false
            snapshot = now
            return Reply(snapshot: now)
        case .deck:
            return Reply(snapshot: now, deck: deck)
        case .play(let item, let device):
            guard let entry = known(item) else {
                return Reply(snapshot: now, refusal: .failed)
            }
            let player = device.flatMap { id in now.devices.first { $0.id == id } }
            let session = Session(
                id: player.map { "queue-\($0.id)" } ?? "here", title: entry.title, subtitle: entry.subtitle,
                device: player?.name, here: player == nil, positionMs: 0, durationMs: 1_500_000,
                volume: player == nil ? nil : 50, hasQueue: player == nil, video: entry.video, item: entry.id,
                picture: entry.picture
            )
            now.sessions.removeAll { $0.id == session.id }
            now.sessions.append(session)
            snapshot = now
            return Reply(snapshot: now)
        case .cover:
            // No picture: the page shows what it shows without one.
            return Reply(snapshot: now)
        case .shelf:
            return Reply(snapshot: now, shelf: shelf)
        case .passport:
            // A made-up phone has no account to hand on.
            return Reply(snapshot: now, refusal: .failed)
        case .browse(let item, let offset):
            return Reply(snapshot: now, found: offset == 0 ? found(in: item) : [], more: false)
        case .carry(let item):
            guard let entry = known(item) else {
                return Reply(snapshot: now, refusal: .failed)
            }
            let count = entry.count ?? 1
            return Reply(snapshot: now, carrying: [
                Carrying(id: entry.id, title: entry.title, stage: .sending, count: count, done: 0),
            ])
        case .heard:
            return Reply(snapshot: now)
        }
    }
}
