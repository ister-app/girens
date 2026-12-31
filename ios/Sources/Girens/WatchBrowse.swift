// Not on a Mac: it has no watch.
#if os(iOS) || os(watchOS)
import Foundation
import WatchLink

/// The library as a watch walks through it: asked of the core, on the
/// iPhone for a watch that asks the iPhone, and on a watch that reaches
/// the server by itself.
enum WatchBrowse {
    static func video(_ item: Item) -> Bool {
        item.kind == .movie || item.kind == .episode || item.kind == .clip
    }

    /// Something with sound that plays by itself: a song, a chapter, a talk.
    static func piece(_ item: Item) -> Bool {
        guard !video(item), !item.pending else { return false }
        switch item.kind {
        case .track: return true
        case .album, .artist, .playlist, .show, .season, .photo: return false
        default: return (item.durationMs ?? 0) > 0
        }
    }

    /// What to write under the title in a list.
    static func subtitle(of item: Item) -> String? {
        #if CORE
        // On the watch itself, which has no room for more.
        switch item.kind {
        case .episode, .track: return item.performers ?? item.grandparentTitle ?? item.parentTitle
        case .album, .season: return item.parentTitle
        default: return item.year.map { String($0) }
        }
        #else
        return item.subtitle
        #endif
    }

    static func entry(_ item: Item) -> Entry {
        let length = Double(item.durationMs ?? 0)
        let progress = length > 0 && item.viewOffsetMs > 0 ? min(1, Double(item.viewOffsetMs) / length) : nil
        return Entry(
            id: item.id, title: item.title, subtitle: subtitle(of: item), picture: item.cover, video: video(item),
            progress: progress
        )
    }

    /// What is in `id`, from `offset` on: the libraries and the lists
    /// (called `lists`) without one.
    static func found(
        _ bridge: Bridge, in id: String?, from offset: Int, lists: String
    ) async throws -> (entries: [Entry], more: Bool) {
        guard let id else {
            let sections = try await bridge.sections().filter { $0.kind != .photo }
            return (sections.map { Entry(id: "section:" + $0.id, title: $0.title, opens: true) }
                + [Entry(id: "playlists", title: lists, opens: true)], false)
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
            let piece = piece(item)
            let plays = piece || [.movie, .episode, .clip].contains(item.kind)
            entry.opens = !plays
            // A whole artist, show or podcast is too much for a watch.
            entry.carries = piece || item.kind == .album
                || (item.kind == .playlist && (item.playlistKind == nil || item.playlistKind == "audio"))
                || (!plays && !video(item) && item.kind == .other && !item.id.hasPrefix("podcast-"))
            return entry
        }
        return (entries, more)
    }

    // MARK: Sound to take along

    /// Why something is not taken along.
    enum Trouble: LocalizedError {
        case cannotCarry, noCopy

        var errorDescription: String? {
            switch self {
            case .cannotCarry: return L("watch_cannot_carry")
            case .noCopy: return L("watch_no_copy")
            }
        }
    }

    /// What a piece is taken along as: the album or the book it is of, or
    /// itself where that would be far too much, as with a talk of a podcast.
    static func group(of item: Item) -> (id: String, title: String, subtitle: String?) {
        if !item.id.hasPrefix("podcastepisode-"), let parent = item.parentId {
            return (parent, item.parentTitle ?? item.title, item.grandparentTitle)
        }
        return (item.id, item.title, item.parentTitle)
    }

    /// Whether a piece goes on where it was left: a chapter or a talk does,
    /// a song starts over.
    static func resumes(_ item: Item) -> Bool {
        item.kind != .track || item.id.hasPrefix("chapter-") || item.id.hasPrefix("podcastepisode-")
            || (item.durationMs ?? 0) > 20 * 60_000
    }

    /// A name for a file that is safe whatever the server calls the item.
    static func name(_ id: String) -> String {
        String(id.map { $0.isLetter || $0.isNumber || $0 == "-" ? $0 : "_" })
    }

    /// The pieces of what is asked for, and what it is called.
    static func pieces(_ bridge: Bridge, of id: String) async throws -> (title: String, items: [Item]) {
        if let item = try? await bridge.item(id: id) {
            if piece(item) {
                return (item.title, [item])
            }
            let inside = item.kind == .playlist
                ? try await bridge.playlistItems(id: id, offset: 0, size: 300).items
                : try await bridge.children(id: id)
            return (item.title, inside.filter(piece))
        }
        // Without the server: what is kept of it.
        let kept = ((try? await bridge.offlineItems()) ?? []).filter { piece($0) && group(of: $0).id == id }
        return (kept.first.map { group(of: $0).title } ?? "", kept)
    }

    /// Has the core keep a copy of `items`, which are `group` or in it,
    /// where it has none of them yet.
    static func fetch(_ bridge: Bridge, _ items: [Item], as group: String) async throws {
        for item in items where !(try await bridge.isDownloaded(id: item.id)) {
            try await bridge.keep(kept: Kept(
                id: group, converted: false, onlyUnwatched: false, maxItems: nil, height: nil
            ))
            try await bridge.runDownloads()
            return
        }
    }

    /// Waits until the core has its copy of `item`.
    static func copied(_ bridge: Bridge, _ item: Item) async throws {
        var idle = 0
        while !(try await bridge.isDownloaded(id: item.id)) {
            try await Task.sleep(nanoseconds: 1_000_000_000)
            if try await bridge.downloadsBusy() {
                idle = 0
                continue
            }
            idle += 1
            // A run that ended without it: once more, and then it is not to be had.
            if idle == 5 {
                try await bridge.runDownloads()
            }
            if idle > 40 {
                throw Trouble.noCopy
            }
        }
    }

    /// One file with the sound of the copy of `item`: the copy itself where
    /// it is a file a watch plays, or made in `folder` of the pieces of a
    /// stream.
    static func pack(
        _ bridge: Bridge, _ item: Item, in folder: URL
    ) async throws -> (file: URL, ending: String, bytes: Int64, durationMs: Int64?, made: Bool) {
        guard let path = try await bridge.copyPath(id: item.id) else {
            throw Trouble.noCopy
        }
        let copy = URL(fileURLWithPath: path)
        let target = folder.appendingPathComponent(name(item.id))
        return try await Task.detached(priority: .utility) {
            var directory: ObjCBool = false
            FileManager.default.fileExists(atPath: copy.path, isDirectory: &directory)
            if directory.boolValue {
                guard let master = try? String(contentsOf: copy.appendingPathComponent("master.m3u8"), encoding: .utf8)
                else { throw Trouble.cannotCarry }
                let names = AudioCopy.parts(master: master) {
                    try? String(contentsOf: copy.appendingPathComponent($0), encoding: .utf8)
                }
                guard !names.isEmpty else { throw Trouble.cannotCarry }
                do {
                    let made = try AudioCopy.write(parts: names.map { copy.appendingPathComponent($0) }, to: target)
                    return (made.file, made.written.kind.rawValue, made.written.bytes, made.written.durationMs, true)
                } catch {
                    NSLog("girens: watch: no file of %@: %@", copy.lastPathComponent, String(describing: error))
                    throw Trouble.cannotCarry
                }
            }
            // A file as the server has it: what it is shows in how it begins.
            guard let file = try? FileHandle(forReadingFrom: copy), let start = try? file.read(upToCount: 12),
                  let ending = AudioCopy.ending(ofFileStarting: [UInt8](start)) else { throw Trouble.cannotCarry }
            try? file.close()
            let size = (try? FileManager.default.attributesOfItem(atPath: copy.path)[.size] as? NSNumber)?.int64Value ?? 0
            return (copy, ending, size, nil, false)
        }.value
    }

    /// The piece `item` is on a watch, as number `index` of `group`.
    static func carried(
        _ item: Item, group: String, title: String, index: Int, ending: String, bytes: Int64, durationMs: Int64?
    ) -> Carried {
        Carried(
            id: item.id, title: item.title,
            subtitle: item.performers ?? item.grandparentTitle ?? (group == item.id ? item.parentTitle : nil),
            group: group, groupTitle: title, index: index,
            durationMs: durationMs ?? Int64(item.durationMs ?? 0),
            file: name(item.id) + "." + ending, bytes: bytes,
            positionMs: resumes(item) ? Int64(item.viewOffsetMs) : 0, resumes: resumes(item)
        )
    }

    /// What there is to play of what the user was at.
    static func deck(_ bridge: Bridge) async throws -> [Entry] {
        try await bridge.onDeck()
            .filter { !$0.pending && (video($0) || $0.kind == .track || ($0.durationMs ?? 0) > 0) }
            .prefix(20).map(entry)
    }
}
#endif
