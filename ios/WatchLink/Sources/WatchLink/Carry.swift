import Foundation

// What the watch takes along: sound it plays by itself, with the iPhone
// out of reach. The iPhone fetches a copy as it does for itself, makes one
// file of it and hands that to the watch; the watch keeps the files, plays
// them, and tells the iPhone how far the user got when it sees it again.

/// A piece of sound on the watch: one file, of one item.
public struct Carried: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var title: String
    public var subtitle: String?
    /// What it was taken along as: an album, a book, a list, or itself.
    public var group: String
    public var groupTitle: String
    /// Where it is in the group.
    public var index: Int
    public var durationMs: Int64
    /// The name of its file on the watch.
    public var file: String
    public var bytes: Int64
    /// Where the user is in it.
    public var positionMs: Int64
    /// Whether it goes on where it was left: a chapter or a talk does, a
    /// song starts over.
    public var resumes: Bool

    public init(
        id: String, title: String, subtitle: String? = nil, group: String, groupTitle: String, index: Int = 0,
        durationMs: Int64, file: String, bytes: Int64 = 0, positionMs: Int64 = 0, resumes: Bool = false
    ) {
        self.id = id
        self.title = title
        self.subtitle = subtitle
        self.group = group
        self.groupTitle = groupTitle
        self.index = index
        self.durationMs = durationMs
        self.file = file
        self.bytes = bytes
        self.positionMs = positionMs
        self.resumes = resumes
    }
}

/// How far the user got in something on the watch, for the iPhone to note
/// and to tell the server.
public struct Mark: Codable, Equatable, Sendable {
    public var item: String
    public var positionMs: Int64
    public var durationMs: Int64?

    public init(item: String, positionMs: Int64, durationMs: Int64? = nil) {
        self.item = item
        self.positionMs = positionMs
        self.durationMs = durationMs
    }
}

/// How the iPhone is doing with something it was asked to send along.
public struct Carrying: Codable, Equatable, Sendable, Identifiable {
    public enum Stage: String, Codable, Sendable {
        /// The iPhone fetches its copy from the server.
        case fetching
        /// The copy is on its way to the watch.
        case sending
        /// All of it was handed over.
        case done
        case failed
        case other

        public init(from decoder: Decoder) throws {
            let written = try decoder.singleValueContainer().decode(String.self)
            self = Stage(rawValue: written) ?? .other
        }
    }

    /// The group it will be on the watch.
    public var id: String
    public var title: String
    public var stage: Stage
    /// How many pieces it is, and how many of them are handed over.
    public var count: Int
    public var done: Int
    /// Why it failed.
    public var message: String?

    public init(id: String, title: String, stage: Stage, count: Int = 0, done: Int = 0, message: String? = nil) {
        self.id = id
        self.title = title
        self.stage = stage
        self.count = count
        self.done = done
        self.message = message
    }
}

/// What goes with a file on its way to the watch.
public enum Parcel {
    /// What a file is sent with: which piece it is, and the picture of its
    /// group as a small JPEG.
    public static func label(_ piece: Carried, cover: Data?) -> [String: Any] {
        var label: [String: Any] = [:]
        if let data = try? JSONEncoder().encode(piece) {
            label["piece"] = data
        }
        if let cover {
            label["cover"] = cover
        }
        return label
    }

    public static func read(_ label: [String: Any]?) -> (piece: Carried, cover: Data?)? {
        guard let data = label?["piece"] as? Data,
              let piece = try? JSONDecoder().decode(Carried.self, from: data) else { return nil }
        return (piece, label?["cover"] as? Data)
    }
}

/// Some pieces that belong together on the watch.
public struct CarriedGroup: Equatable, Sendable, Identifiable {
    public var id: String
    public var title: String
    public var subtitle: String?
    public var pieces: [Carried]

    public var bytes: Int64 { pieces.reduce(0) { $0 + $1.bytes } }
    public var durationMs: Int64 { pieces.reduce(0) { $0 + $1.durationMs } }
    /// The piece to go on with: where the user was in something that goes
    /// on where it was left, the first one otherwise.
    public var next: Carried? {
        let resuming = pieces.filter(\.resumes)
        if let begun = resuming.last(where: { $0.positionMs > 0 }) {
            return begun
        }
        return pieces.first
    }

    /// How far the user is in all of it, from 0 to 1; `nil` for songs.
    public var progress: Double? {
        guard let begun = pieces.lastIndex(where: { $0.resumes && $0.positionMs > 0 }), durationMs > 0 else {
            return nil
        }
        let before = pieces[..<begun].reduce(Int64(0)) { $0 + $1.durationMs }
        return min(1, Double(before + pieces[begun].positionMs) / Double(durationMs))
    }
}

/// All the watch carries, and what it still has to tell the iPhone. A
/// value: the files themselves are someone else's care.
public struct Luggage: Codable, Equatable, Sendable {
    public private(set) var pieces: [Carried] = []
    /// What the iPhone was not told yet, the newest of each item.
    public private(set) var marks: [Mark] = []

    public init() {}

    public var isEmpty: Bool { pieces.isEmpty }
    public var bytes: Int64 { pieces.reduce(0) { $0 + $1.bytes } }

    /// The groups, in the order they came.
    public var groups: [CarriedGroup] {
        var order: [String] = []
        var found: [String: [Carried]] = [:]
        for piece in pieces {
            if found[piece.group] == nil {
                order.append(piece.group)
            }
            found[piece.group, default: []].append(piece)
        }
        return order.map { id in
            let sorted = (found[id] ?? []).sorted { $0.index < $1.index }
            let names = Set(sorted.compactMap(\.subtitle))
            return CarriedGroup(
                id: id, title: sorted.first?.groupTitle ?? "", subtitle: names.count == 1 ? names.first : nil,
                pieces: sorted
            )
        }
    }

    public func group(_ id: String) -> CarriedGroup? {
        groups.first { $0.id == id }
    }

    /// A file came. The file a piece had before is given back when it is
    /// another one, to throw away.
    @discardableResult
    public mutating func add(_ piece: Carried) -> String? {
        var piece = piece
        if let index = pieces.firstIndex(where: { $0.id == piece.id && $0.group == piece.group }) {
            let old = pieces[index]
            // Where the user was stays, when the watch knows it better.
            if old.positionMs > 0 {
                piece.positionMs = old.positionMs
            }
            pieces[index] = piece
            return old.file == piece.file ? nil : old.file
        }
        pieces.append(piece)
        return nil
    }

    /// Takes a group off the watch; gives back the files that go with it.
    public mutating func remove(group: String) -> [String] {
        let gone = pieces.filter { $0.group == group }.map(\.file)
        pieces.removeAll { $0.group == group }
        let kept = Set(pieces.map(\.file))
        return gone.filter { !kept.contains($0) }
    }

    /// The pieces of a group from the one that is asked for: what plays,
    /// and what plays after it.
    public func queue(group: String, from piece: String?) -> [Carried] {
        let all = self.group(group)?.pieces ?? []
        guard let piece, let index = all.firstIndex(where: { $0.id == piece }) else { return all }
        return Array(all[index...])
    }

    /// The user is at `positionMs` in a piece, or heard it to the `end`.
    public mutating func played(_ id: String, group: String, positionMs: Int64, ended: Bool) {
        guard let index = pieces.firstIndex(where: { $0.id == id && $0.group == group }) else { return }
        let piece = pieces[index]
        if piece.resumes {
            // Heard to the end: the next time it starts over.
            pieces[index].positionMs = ended ? 0 : positionMs
            note(Mark(item: id, positionMs: ended ? piece.durationMs : positionMs, durationMs: piece.durationMs))
        } else if ended {
            // A song counts once it was heard.
            note(Mark(item: id, positionMs: piece.durationMs, durationMs: piece.durationMs))
        }
    }

    private mutating func note(_ mark: Mark) {
        marks.removeAll { $0.item == mark.item }
        marks.append(mark)
    }

    /// The iPhone was told these: what was noted since stays.
    public mutating func told(_ sent: [Mark]) {
        marks.removeAll { sent.contains($0) }
    }
}
