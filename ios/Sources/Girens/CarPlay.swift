import Combine
import Foundation
#if os(iOS)
import CarPlay
import UIKit

/// What there is to listen to, on the screen of a car: the libraries with
/// sound, each as its page in the app suggests it, and the playlists. What is chosen plays
/// through the player of the app, and the car shows it with what `Playback`
/// tells the system.
///
/// The car starts this without the app on screen when it has to; the model
/// of the app is there all the same and connects to the server that was
/// used last.
@objc(CarPlaySceneDelegate)
final class CarPlaySceneDelegate: UIResponder, CPTemplateApplicationSceneDelegate {
    /// A car shows no more than this of a shelf anyway.
    private static let most: UInt32 = 400
    /// How many covers a row of a library shows.
    private static let few = 6
    /// How many a row holds when it is opened.
    private static let whole: UInt32 = 60
    /// How many lists a car lets an app that plays sound put on top of each other.
    private static let deepest = 5

    private var car: CPInterfaceController?
    private var watching: AnyCancellable?
    /// Whether the lists were made for a server that is connected.
    private var connected = false

    func templateApplicationScene(
        _ scene: CPTemplateApplicationScene, didConnect interfaceController: CPInterfaceController
    ) {
        car = interfaceController
        Task { @MainActor [weak self] in
            guard let self else { return }
            let model = AppModel.shared
            self.showRoot(connected: model.stage.isConnected)
            // Again when a server connects or the user changes to another.
            self.watching = model.$connectedTo
                .map { $0?.id }
                .removeDuplicates()
                .dropFirst()
                .sink { [weak self] server in
                    self?.showRoot(connected: server != nil)
                }
        }
    }

    func templateApplicationScene(
        _ scene: CPTemplateApplicationScene, didDisconnectInterfaceController interfaceController: CPInterfaceController
    ) {
        watching = nil
        car = nil
    }

    // MARK: The lists

    /// The first list: what the server has to listen to, or that the user
    /// has to sign in on the phone first.
    @MainActor
    private func showRoot(connected: Bool) {
        self.connected = connected
        let root = CPListTemplate(title: L("app_name"), sections: [])
        root.emptyViewTitleVariants = [connected ? L("nothing_found") : L("sign_in_on_phone")]
        car?.setRootTemplate(root, animated: false, completion: nil)
        guard connected else { return }
        fill(root, with: "root")
    }

    /// Asks the server what a shelf holds and puts it in its list.
    @MainActor
    private func fill(_ list: CPListTemplate, with shelf: String) {
        Task { @MainActor in
            do {
                list.updateSections(try await self.sections(of: shelf))
            } catch {
                NSLog("girens: nothing to browse in %@: %@", shelf, said(error))
                list.updateSections([])
            }
        }
    }

    /// What a line of a list stands for. An id says what a shelf holds or
    /// what a tap plays:
    ///
    /// - `root`: the libraries with sound and the playlists; a single
    ///   library is opened up at once;
    /// - `section:<id>`: a library, as its page in the app suggests it: where
    ///   the user can go on, what was played last, played most, rated
    ///   highest and added last, each a row of covers that opens all of
    ///   them, and then everything it holds;
    /// - `deck:<id>`, `newest:<id>`, `ranked:<id>|<recent, most or rated>`:
    ///   all of one of those rows;
    /// - `all:<id>`: everything of a library;
    /// - `item:<id>`: an artist, an album, a book, a podcast or a playlist;
    /// - `play:<id>`: plays an item (a track within its album);
    /// - `list:<playlist>|<id>`: plays a playlist from one of its items on;
    /// - `shuffle:<id>`: plays a whole library in any order.
    private struct Entry {
        var id: String
        var title: String
        var subtitle: String?
        /// The item whose cover shows, when it has one.
        var item: Item?
        var plays: Bool
    }

    /// Does what a tap on an entry asks for.
    @MainActor
    private func choose(_ entry: Entry) async {
        if let item = entry.item, entry.plays, item.pending {
            // An episode the server has yet to fetch cannot be played: it
            // is asked for, as in the app.
            AppModel.shared.fetchPending(item)
        } else if entry.plays {
            await play(entry.id)
        } else {
            open(entry)
        }
    }

    /// The cover of an item as a car shows it, when it has one.
    @MainActor
    private func cover(of item: Item) async -> UIImage? {
        guard let cover = item.cover,
              let file = try? await bridge.cover(item: item.id, picture: cover, width: 320, height: 320) else {
            return nil
        }
        return UIImage(contentsOfFile: file)
    }

    @MainActor
    private func line(for entry: Entry) -> CPListItem {
        let line = CPListItem(text: entry.title, detailText: entry.subtitle)
        line.accessoryType = entry.plays ? .none : .disclosureIndicator
        line.handler = { [weak self] _, done in
            Task { @MainActor in
                await self?.choose(entry)
                done()
            }
        }
        if let item = entry.item {
            Task { @MainActor in
                if let picture = await self.cover(of: item) {
                    line.setImage(picture)
                }
            }
        }
        return line
    }

    /// What stands where a cover comes, until it is there.
    private static let noCover: UIImage = {
        let size = CGSize(width: 160, height: 160)
        return UIGraphicsImageRenderer(size: size).image { context in
            UIColor.systemGray4.setFill()
            context.fill(CGRect(origin: .zero, size: size))
        }
    }()

    /// A row of a library: its first few items as covers beside each other,
    /// under a title that opens all of them. `nil` when it is empty.
    @MainActor
    private func row(_ id: String, _ title: String, _ items: [Item]) -> CPListSection? {
        let few = Array(items.filter(\.hasSound).prefix(min(Self.few, CPMaximumNumberOfGridImages)))
        guard !few.isEmpty else { return nil }
        let entries = few.map { entry($0, in: nil) }
        let blank = [UIImage](repeating: Self.noCover, count: few.count)
        let row: CPListImageRowItem
        if #available(iOS 17.4, *) {
            row = CPListImageRowItem(text: title, images: blank, imageTitles: few.map(\.title))
        } else {
            row = CPListImageRowItem(text: title, images: blank)
        }
        row.handler = { [weak self] _, done in
            Task { @MainActor in
                self?.open(Entry(id: id, title: title, subtitle: nil, item: nil, plays: false))
                done()
            }
        }
        row.listImageRowHandler = { [weak self] _, index, done in
            Task { @MainActor in
                if entries.indices.contains(index) {
                    await self?.choose(entries[index])
                }
                done()
            }
        }
        Task { @MainActor in
            var covers = blank
            for (index, item) in few.enumerated() {
                if let picture = await self.cover(of: item) {
                    covers[index] = picture
                }
            }
            row.update(covers)
        }
        return CPListSection(items: [row])
    }

    /// Puts the list of a shelf on top of the one that shows.
    @MainActor
    private func open(_ entry: Entry) {
        // The car refuses a list too many, and not politely.
        guard let car, car.templates.count < Self.deepest else { return }
        let list = CPListTemplate(title: entry.title, sections: [])
        list.emptyViewTitleVariants = [L("nothing_found")]
        car.pushTemplate(list, animated: true, completion: nil)
        fill(list, with: entry.id)
    }

    // MARK: The shelves

    private func parts(_ id: String) -> (what: String, rest: String) {
        let split = id.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false)
        return (String(split[0]), split.count > 1 ? String(split[1]) : "")
    }

    private func shelf(_ id: String, _ title: String) -> Entry {
        Entry(id: id, title: title, subtitle: nil, item: nil, plays: false)
    }

    /// An item as a car shows it; `playlist` is the playlist it was found in.
    private func entry(_ item: Item, in playlist: Item?) -> Entry {
        let plays = item.kind == .track
        let id: String
        if plays, let playlist {
            id = "list:\(playlist.id)|\(item.id)"
        } else {
            id = plays ? "play:\(item.id)" : "item:\(item.id)"
        }
        return Entry(
            id: id,
            title: item.title,
            subtitle: plays ? item.grandparentTitle ?? item.parentTitle : item.parentTitle,
            item: item,
            plays: plays
        )
    }

    /// Entries as the lines of one part of a list, no more than a car shows.
    @MainActor
    private func lines(_ entries: [Entry]) -> [CPListSection] {
        let shown = entries.prefix(CPListTemplate.maximumItemCount)
        return [CPListSection(items: shown.map { line(for: $0) })]
    }

    /// A library as its page in the app suggests it: a row for where the
    /// user can go on and for what was played last, played most, rated
    /// highest and added last, and under them everything it holds.
    @MainActor
    private func inSection(_ section: Section, with more: [Entry] = []) async -> [CPListSection] {
        // A row the server does not answer for is left out; the others show.
        async let deck = (try? await bridge.sectionOnDeck(section: section.id)) ?? []
        async let newest = (try? await bridge.sectionNewest(
            section: section.id, kind: section.kind, size: UInt32(Self.few)
        )) ?? []
        async let discover = try? await bridge.sectionDiscover(
            section: section.id, kind: section.kind, size: UInt32(Self.few)
        )
        let suggested = await discover
        let rows = [
            row("deck:\(section.id)", L("continue_watching"), await deck),
            row("ranked:\(section.id)|recent", L("recently_played"), suggested?.recentlyPlayed ?? []),
            row("ranked:\(section.id)|most", L("most_played"), suggested?.mostPlayed ?? []),
            row("ranked:\(section.id)|rated", L("highest_rated"), suggested?.highestRated ?? []),
            row("newest:\(section.id)", L("recently_added"), await newest),
        ].compactMap { $0 }
        var rest = [shelf("all:\(section.id)", section.isMusic ? L("artists") : L("all_of"))]
        if section.isMusic {
            rest.append(Entry(
                id: "shuffle:\(section.id)", title: L("shuffle"), subtitle: nil, item: nil, plays: true
            ))
        }
        return rows + lines(rest + more)
    }

    @MainActor
    private func sections(of parent: String) async throws -> [CPListSection] {
        let (what, id) = parts(parent)
        func listed(_ items: [Item], in playlist: Item? = nil) -> [CPListSection] {
            lines(items.filter(\.hasSound).map { entry($0, in: playlist) })
        }
        switch what {
        case "root":
            let sections = try await bridge.sections().filter(\.hasSound)
            let playlists = shelf("playlists:", L("playlists"))
            // A single library is opened up at once: fewer taps on the road.
            if sections.count == 1 {
                return await inSection(sections[0], with: [playlists])
            }
            return lines(sections.map { shelf("section:\($0.id)", $0.title) } + [playlists])
        case "section":
            guard let section = try await bridge.sections().first(where: { $0.id == id }) else { return [] }
            return await inSection(section)
        case "deck":
            return listed(try await bridge.sectionOnDeck(section: id))
        case "newest":
            guard let section = try await bridge.sections().first(where: { $0.id == id }) else { return [] }
            return listed(try await bridge.sectionNewest(section: section.id, kind: section.kind, size: Self.whole))
        case "ranked":
            let both = id.split(separator: "|", maxSplits: 1).map(String.init)
            guard both.count == 2,
                  let section = try await bridge.sections().first(where: { $0.id == both[0] }) else {
                return []
            }
            let discover = try await bridge.sectionDiscover(
                section: section.id, kind: section.kind, size: Self.whole
            )
            switch both[1] {
            case "recent": return listed(discover.recentlyPlayed)
            case "most": return listed(discover.mostPlayed)
            case "rated": return listed(discover.highestRated)
            default: return []
            }
        case "all":
            return listed(try await bridge.sectionItems(
                section: id, of: nil, offset: 0, size: Self.most, sort: nil
            ).items)
        case "playlists":
            return listed(try await bridge.playlists())
        case "item":
            let item = try await bridge.item(id: id)
            if item.kind == .playlist {
                return listed(
                    try await bridge.playlistItems(id: id, offset: 0, size: Self.most).items, in: item
                )
            }
            return listed(try await bridge.children(id: id))
        default:
            return []
        }
    }

    /// Plays what the id of an entry stands for, and shows what plays.
    @MainActor
    private func play(_ id: String) async {
        let (what, rest) = parts(id)
        do {
            switch what {
            case "play", "item":
                // Nobody answers a question on the road: go on where it was left.
                try await bridge.play(id: rest, shuffle: false, start: .resume, shown: false)
            case "list":
                let both = rest.split(separator: "|", maxSplits: 1).map(String.init)
                guard both.count == 2 else { return }
                try await bridge.playPlaylistItem(playlist: both[0], item: both[1])
            case "shuffle":
                try await bridge.playSection(section: rest, of: nil, sort: nil, shuffle: true)
            default:
                return
            }
        } catch {
            NSLog("girens: the car could not play %@: %@", id, said(error))
            return
        }
        guard let car, car.templates.count < Self.deepest,
              !(car.topTemplate is CPNowPlayingTemplate) else {
            return
        }
        car.pushTemplate(CPNowPlayingTemplate.shared, animated: true, completion: nil)
    }
}

private extension Section {
    var hasSound: Bool { kind == .artist || id.hasPrefix("book-") || id.hasPrefix("podcast-") }

    var isMusic: Bool { kind == .artist && !id.hasPrefix("book-") && !id.hasPrefix("podcast-") }
}

private extension Item {
    var hasSound: Bool {
        switch kind {
        case .artist, .track: return true
        // A book that is only to be read has no chapters to hear.
        case .album: return !id.hasPrefix("book-") || (leafCount ?? 0) > 0
        case .playlist: return playlistKind != "video"
        default: return false
        }
    }
}

#endif

/// Tells the system what plays whenever the model of the app says so: also
/// when a car started the app and none of its pages is on screen.
@MainActor
enum PlaybackFeed {
    private static var watching: AnyCancellable?

    static func start(_ model: AppModel) {
        watching = model.objectWillChange
            // After the change, not before it.
            .receive(on: RunLoop.main)
            .sink { [weak model] in
                guard let model else { return }
                Playback.shared.hear(
                    model.playing, hasNext: model.player?.hasNext == true, speed: model.speed
                )
            }
    }
}
