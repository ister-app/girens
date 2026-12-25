#if os(iOS)
import Foundation
import UIKit
import WatchConnectivity
import WatchLink

/// Sends sound along on the Apple Watch of the user, to play there with
/// the iPhone out of reach (see `Carry.swift` in `WatchLink`).
///
/// A watch gets no connection of its own to a server, and plays one file,
/// not the folder of short files a server that only streams hands out. So
/// the iPhone fetches the copy as it does for itself (it is kept on the
/// iPhone too), makes one file of it where it is not one, and hands that to
/// the system, which brings it to the watch when it can.
@MainActor
final class WatchCarrier {
    static let shared = WatchCarrier()

    /// What is being sent along, or just was: the newest last.
    private(set) var carrying: [Carrying] = []
    private var busy: [String: Task<Void, Never>] = [:]
    /// The files that are on their way: of which group each is, and whether
    /// it was made here, to throw away once it is there.
    private var onTheWay: [URL: (group: String, made: Bool)] = [:]

    private struct Refused: LocalizedError {
        let text: String
        var errorDescription: String? { text }
    }

    /// Where the files that are made here wait until the watch has them.
    private var folder: URL {
        let folder = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("watch", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    // MARK: What there is

    /// Something with sound that plays by itself: a song, a chapter, a talk.
    static func piece(_ item: Item) -> Bool {
        WatchBrowse.piece(item)
    }

    /// What a piece is taken along as: the album or the book it is of, or
    /// itself where that would be far too much, as with a talk of a podcast.
    static func group(of item: Item) -> (id: String, title: String, subtitle: String?) {
        WatchBrowse.group(of: item)
    }

    /// Whether a piece goes on where it was left: a chapter or a talk does,
    /// a song starts over.
    static func resumes(_ item: Item) -> Bool {
        WatchBrowse.resumes(item)
    }

    /// What there is to take along: what the user is listening to, what the
    /// iPhone keeps already, and the lists of music.
    func shelf() async -> [Entry] {
        var entries: [Entry] = []
        var seen = Set<String>()
        func add(_ entry: Entry) {
            if seen.insert(entry.id).inserted {
                entries.append(entry)
            }
        }
        func grouped(_ items: [Item], counted: Bool) {
            var order: [String] = []
            var groups: [String: [Item]] = [:]
            for item in items {
                let id = Self.group(of: item).id
                if groups[id] == nil {
                    order.append(id)
                }
                groups[id, default: []].append(item)
            }
            for id in order {
                guard let first = groups[id]?.first else { continue }
                let group = Self.group(of: first)
                let single = id == first.id
                let length = Double(first.durationMs ?? 0)
                add(Entry(
                    id: id, title: group.title, subtitle: group.subtitle, picture: first.cover,
                    progress: single && length > 0 && first.viewOffsetMs > 0
                        ? min(1, Double(first.viewOffsetMs) / length) : nil,
                    count: counted && !single ? groups[id]?.count : nil
                ))
            }
        }
        grouped(((try? await bridge.onDeck()) ?? []).filter(Self.piece), counted: false)
        grouped(((try? await bridge.offlineItems()) ?? []).filter(Self.piece), counted: true)
        for list in (try? await bridge.playlists()) ?? [] where list.playlistKind == nil || list.playlistKind == "audio" {
            add(Entry(
                id: list.id, title: list.title, picture: list.cover, count: list.leafCount.map(Int.init)
            ))
        }
        return Array(entries.prefix(40))
    }

    // MARK: Sending along

    /// Sends `id` along: an album, a book, a list, or one piece. It goes on
    /// by itself; `carrying` tells how far it is.
    func carry(_ id: String) async throws {
        guard busy[id] == nil else { return }
        let found = try await pieces(of: id)
        guard !found.items.isEmpty else {
            throw Refused(text: L("watch_cannot_carry"))
        }
        try watch()
        tell(Carrying(id: id, title: found.title, stage: .fetching, count: found.items.count))
        busy[id] = Task {
            // The watch woke the app to ask this: the system gives it a
            // little longer than the answer takes, which a song needs. What
            // takes longer goes on when the app is opened.
            let longer = UIApplication.shared.beginBackgroundTask(withName: "watch")
            defer { UIApplication.shared.endBackgroundTask(longer) }
            do {
                try await send(found.items, as: id, title: found.title)
            } catch {
                NSLog("girens: watch: carrying %@: %@", id, String(describing: error))
                self.change(id) {
                    $0.stage = .failed
                    $0.message = said(error)
                }
            }
            self.busy[id] = nil
            self.settle(id)
        }
    }

    /// The pieces of what is asked for, and what it is called.
    private func pieces(of id: String) async throws -> (title: String, items: [Item]) {
        try await WatchBrowse.pieces(bridge, of: id)
    }

    /// The watch files go to; refused where there is none with Girens.
    @discardableResult
    private func watch() throws -> WCSession {
        guard WCSession.isSupported() else {
            throw Refused(text: L("watch_no_watch"))
        }
        let session = WCSession.default
        guard session.activationState == .activated, session.isPaired, session.isWatchAppInstalled else {
            throw Refused(text: L("watch_no_watch"))
        }
        return session
    }

    private func send(_ items: [Item], as group: String, title: String) async throws {
        try await WatchBrowse.fetch(bridge, items, as: group)
        let cover = await cover(of: items[0], group: group)
        for (index, item) in items.enumerated() {
            try await copied(item)
            let packed = try await pack(item)
            let piece = WatchBrowse.carried(
                item, group: group, title: title, index: index, ending: packed.ending, bytes: packed.bytes,
                durationMs: packed.durationMs
            )
            try Task.checkCancellation()
            try watch().transferFile(packed.file, metadata: Parcel.label(piece, cover: cover))
            onTheWay[packed.file] = (group, packed.made)
            change(group) {
                $0.stage = .sending
                $0.done = index + 1
            }
        }
    }

    /// Waits until the iPhone has its copy of `item`.
    private func copied(_ item: Item) async throws {
        try await WatchBrowse.copied(bridge, item)
    }

    /// One file with the sound of the copy of `item`: the copy itself where
    /// it is a file a watch plays, or made of the pieces of a stream.
    func pack(_ item: Item) async throws -> (file: URL, ending: String, bytes: Int64, durationMs: Int64?, made: Bool) {
        try await WatchBrowse.pack(bridge, item, in: folder)
    }

    /// The picture of what is sent along, small enough to go with a file.
    private func cover(of item: Item, group: String) async -> Data? {
        guard let picture = item.cover,
              let file = try? await bridge.cover(item: item.id, picture: picture, width: 160, height: 160) else {
            return nil
        }
        return WatchHost.small(file, pixels: 160)
    }

    // MARK: How far it is

    private func tell(_ state: Carrying) {
        carrying.removeAll { $0.id == state.id }
        carrying.append(state)
        // What was done long ago is of no interest any more.
        if carrying.count > 12 {
            carrying.removeFirst(carrying.count - 12)
        }
    }

    private func change(_ id: String, _ change: (inout Carrying) -> Void) {
        guard let index = carrying.firstIndex(where: { $0.id == id }) else { return }
        change(&carrying[index])
    }

    /// All of a group was handed over and is there: it is done.
    private func settle(_ id: String) {
        guard busy[id] == nil, !onTheWay.values.contains(where: { $0.group == id }) else { return }
        change(id) {
            if $0.stage == .sending {
                $0.stage = .done
            }
        }
    }

    /// The system brought a file to the watch, or gave up on it.
    func arrived(_ file: URL, error: Error?) {
        guard let sent = onTheWay.removeValue(forKey: file) else { return }
        if sent.made {
            try? FileManager.default.removeItem(at: file)
        }
        if let error {
            NSLog("girens: watch: %@ did not arrive: %@", file.lastPathComponent, String(describing: error))
            change(sent.group) {
                $0.stage = .failed
                $0.message = error.localizedDescription
            }
        }
        settle(sent.group)
    }

    // MARK: What was heard

    /// The watch tells how far the user got in what it carries.
    func heard(_ marks: [Mark]) async {
        for mark in marks {
            do {
                try await bridge.copyPlayed(
                    id: mark.item, positionMs: UInt64(max(0, mark.positionMs)),
                    durationMs: mark.durationMs.map { UInt64(max(0, $0)) }
                )
            } catch {
                NSLog("girens: watch: %@ not noted: %@", mark.item, String(describing: error))
            }
        }
    }
}
#endif
