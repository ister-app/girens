import SwiftUI

/// How many items of a library are asked for at a time.
private let pageSize = 60

/// The pages of a library that were fetched, and how long it is.
@MainActor
private final class Listing: ObservableObject {
    @Published var pages: [Int: [Item]] = [:]
    @Published var total: Int?
    private var asked = Set<Int>()

    /// Asks the server for a page, unless it was asked for already.
    func want(_ page: Int, section: Section, of: Kind?, sort: String?, model: AppModel) {
        if !asked.insert(page).inserted { return }
        Task {
            do {
                let answer = try await bridge.sectionItems(
                    section: section.id, of: of, offset: UInt32(page * pageSize), size: UInt32(pageSize), sort: sort
                )
                pages[page] = answer.items
                // A page that is not full is the last, whatever the server counted.
                let end = page * pageSize + answer.items.count
                if answer.items.count < pageSize {
                    total = min(end, total ?? end)
                } else {
                    total = max(Int(answer.total), end)
                }
            } catch {
                asked.remove(page)
                if total == nil {
                    model.say(said(error))
                    total = 0
                }
            }
        }
    }
}

/// A library as a grid of covers, or a list when it is browsed by its
/// tracks, fetched a page at a time. `of` is the kind of items to show when
/// that is not what the library holds itself.
struct LibraryScreen: View {
    let section: Section
    var of: Kind? = nil
    var sort: String? = nil

    var body: some View {
        LibraryGrid(section: section, of: of, sort: sort)
            .navigationTitle(section.title)
            .navigationBarTitleDisplayMode(.inline)
    }
}

/// The grid of a library, without a title of its own.
private struct LibraryGrid: View {
    @EnvironmentObject private var model: AppModel
    let section: Section
    let of: Kind?
    let sort: String?

    var body: some View {
        // What was fetched is kept for when the user comes back to the library.
        let shown = "grid:\(section.id):\(String(describing: of)):\(sort ?? ""):\(model.libraryVersion)"
        LibraryPages(listing: listing(shown), section: section, of: of, sort: sort).id(shown)
    }

    private func listing(_ shown: String) -> Listing {
        if let known: Listing = Answers.get(shown) {
            return known
        }
        let new = Listing()
        Answers.put(shown, new)
        return new
    }
}

private extension Section {
    /// Width over height of the covers of what is in it.
    var coverRatio: CGFloat {
        // Books come as albums, with a cover that stands upright.
        if id.hasPrefix("book-") { return 2.0 / 3.0 }
        switch kind {
        case .artist, .album, .track, .photo: return 1
        case .clip: return 16.0 / 9.0
        default: return 2.0 / 3.0
        }
    }
}

/// The library in pages, each asked for when one of its places comes in
/// view: the grid is as long as the library from the start.
private struct LibraryPages: View {
    @EnvironmentObject private var model: AppModel
    @ObservedObject var listing: Listing
    let section: Section
    let of: Kind?
    let sort: String?

    /// Tracks are told apart by their names: a line each.
    private var lines: Bool { of == .track }

    /// Clips and episodes have wide pictures, which want more room than posters.
    private var wide: Bool { section.kind == .clip || of == .episode }

    private var ratio: CGFloat {
        if wide { return 16.0 / 9.0 }
        return section.coverRatio
    }

    var body: some View {
        let all = listing.total
        Group {
            if all == 0 {
                Text(L("empty"))
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    // A line keeps its own distance.
                    let gap: CGFloat = lines ? 0 : 12
                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: lines ? 340 : wide ? 156 : 104), spacing: gap, alignment: .top)],
                        spacing: gap
                    ) {
                        // Until the server told how many there are: a screen of bones.
                        ForEach(0..<(all ?? 24), id: \.self) { index in
                            place(index)
                        }
                    }
                    .padding(lines ? 0 : 16)
                }
                .scrollDisabled(all == nil)
            }
        }
        .task { want(0) }
    }

    private func want(_ page: Int) {
        listing.want(page, section: section, of: of, sort: sort, model: model)
    }

    @ViewBuilder
    private func place(_ index: Int) -> some View {
        let page = index / pageSize
        let held = listing.pages[page]
        let at = index % pageSize
        if let held {
            if at < held.count {
                let item = held[at]
                if lines {
                    ItemLine(item: item, numbered: false) {
                        model.play(item)
                    } trailing: {
                        LineMenu(item: item)
                    }
                } else {
                    ItemCard(item: item, still: true) { model.open(.details(item: item)) }
                }
            }
        } else {
            Group {
                if lines {
                    SkeletonLine()
                } else {
                    SkeletonCard(ratio: ratio)
                }
            }
            .task {
                // Not for places that only fly by.
                try? await Task.sleep(nanoseconds: 120_000_000)
                if !Task.isCancelled {
                    want(page)
                }
            }
        }
    }
}

private extension Kind {
    /// What the items of this kind are called together.
    var shownTitle: String {
        switch self {
        case .artist: return L("artists")
        case .album: return L("albums")
        case .track: return L("tracks")
        case .episode: return L("episodes")
        default: return L("shows")
        }
    }
}

private extension Sort {
    /// The name of an order to sort by: ours for the ones every server has.
    var shownTitle: String {
        switch key {
        case "titleSort": return L("sort_title")
        case "originallyAvailableAt", "year": return L("sort_year")
        case "addedAt": return L("sort_added")
        default: return title
        }
    }
}

/// The library tab: the libraries of the server to choose from, and of one
/// of them what there is to discover or all it holds. Its bar looks in the
/// library, plays it shuffled, sets the order to browse it in and asks the
/// server again.
struct LibraryTab: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    /// The server the tab last showed a library of.
    @State private var shownServer: String?
    /// The orders the library can be browsed in.
    @State private var sorts: [Sort] = []
    /// Who runs the server may have it follow another podcast.
    @State private var admin = false
    @State private var adds = false

    #if os(macOS)
    /// The name of the library, large, with beside it what plays all of it.
    private func head(_ section: Section) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(section.title.capitalizedFirst)
                .font(.largeTitle.weight(.bold))
                .lineLimit(1)
            Spacer(minLength: 16)
            Button {
                model.play(section, shuffle: false)
            } label: {
                Label(L("play"), systemImage: "play.fill").padding(.horizontal, 6)
            }
            .buttonStyle(.borderedProminent)
            Button {
                model.shuffle(section)
            } label: {
                Label(L("shuffle"), systemImage: "shuffle").padding(.horizontal, 6)
            }
            .buttonStyle(.bordered)
        }
        .controlSize(.large)
        .padding(.horizontal, 16)
        .padding(.top, 14)
        .padding(.bottom, 6)
    }
    #endif

    private struct Browsed: Hashable {
        var section: String?
        var of: Kind?
    }

    private var section: Section? { model.librarySection ?? model.sections.first }

    /// Whether a library of items shows, and not the photos or the comics.
    private var inItems: Bool { !model.inPhotos && model.inComics == nil }

    var body: some View {
        let section = section
        let of = section.flatMap { model.browsedBy($0) }
        VStack(spacing: 0) {
            // A Mac has the libraries down the side of the window.
            #if os(iOS)
            chips(section)
            #endif
            if model.inPhotos {
                PhotosTab()
            } else if let comics = model.inComics {
                ComicsTab(library: comics)
            } else {
                #if os(iOS)
                views(section).pickerStyle(.segmented).labelsHidden().padding(.horizontal, 16).padding(.bottom, 8)
                #else
                if let section {
                    head(section)
                }
                #endif
                if let section {
                    if !model.browsing {
                        DiscoverScreen(section: section).id(section.id)
                    } else if model.views[section.uuid] != nil {
                        LibraryGrid(section: section, of: of, sort: model.sortOf(section))
                    } else {
                        // Until it is known what to browse it by there is nothing to ask for.
                        Spacer(minLength: 0)
                    }
                } else {
                    Text(L("empty"))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        #if os(macOS)
        .navigationTitle(
            model.inPhotos ? L("photos") : (model.inComics?.title ?? section?.title ?? L("library")).capitalizedFirst
        )
        #else
        .navigationTitle(L("library"))
        #endif
        .navigationBarTitleDisplayMode(.inline)
        #if os(macOS)
        // The name of a library is large on its page.
        .toolbar(removing: inItems ? .title : nil)
        #endif
        .toolbar {
            #if os(macOS)
            // In the bar of the window, where a Mac has what a page is shown by.
            if inItems {
                ToolbarItem(placement: .principal) {
                    views(section).pickerStyle(.segmented).labelsHidden().fixedSize()
                }
            }
            #endif
            if let section, inItems {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    if admin {
                        Button {
                            adds = true
                        } label: {
                            Label(L("add_podcast"), systemImage: "plus")
                        }
                    }
                    // A Mac has the field to search with in the bar of every page.
                    #if os(iOS)
                    Button {
                        model.searchIn(section)
                    } label: {
                        Label(L("search"), systemImage: "magnifyingglass")
                    }
                    #endif
                    Menu {
                        #if os(iOS)
                        Button {
                            model.shuffle(section)
                        } label: {
                            Label(L("shuffle_library"), systemImage: "shuffle")
                        }
                        #endif
                        if model.browsing && !sorts.isEmpty {
                            Menu {
                                sortChoices(section)
                            } label: {
                                Label(L("sort"), systemImage: "arrow.up.arrow.down")
                            }
                        }
                        if model.account?.kind == .ister && !bridge.viewKinds(section: section.id).isEmpty {
                            Button {
                                model.open(.views(section: section))
                            } label: {
                                Label(L("mng_views"), systemImage: "line.3.horizontal.decrease.circle")
                            }
                        }
                        Button {
                            model.refreshLibrary()
                        } label: {
                            Label(L("refresh"), systemImage: "arrow.clockwise")
                        }
                    } label: {
                        Label(L("more"), systemImage: "ellipsis.circle")
                    }
                }
            }
        }
        .sizedSheet(isPresented: $adds) {
            AddPodcastSheet { adds = false }.environmentObject(model)
        }
        .task(id: server.id) {
            // A library opens on what there is to discover in it; coming
            // back from one of its items leaves it as it was.
            if shownServer != server.id {
                shownServer = server.id
                model.browsing = false
            }
        }
        // What the library was browsed by last, and in which order.
        .task(id: Browsed(section: section?.uuid, of: of)) {
            if let section {
                await model.recallView(section)
            }
        }
        .task(id: Browsed(section: section?.id, of: of)) {
            guard let section else {
                sorts = []
                return
            }
            sorts = (try? await bridge.sectionSorts(section: section.id, of: of)) ?? []
        }
        .task(id: section?.id) {
            guard let section, section.id.hasPrefix("podcast-") else {
                admin = false
                return
            }
            admin = (try? await bridge.isAdmin()) ?? false
        }
    }

    /// The libraries to choose from: those of items, those of comics and the photos.
    private func chips(_ section: Section?) -> some View {
        LibraryChips {
            ForEach(model.sections, id: \.id) { one in
                LibraryChip(title: one.title, selected: one.id == section?.id && inItems) {
                    if one.id != section?.id {
                        model.browsing = false
                    }
                    model.librarySection = one
                    model.inPhotos = false
                    model.inComics = nil
                }
            }
            ForEach(model.comicLibraries, id: \.id) { comics in
                LibraryChip(title: comics.title, selected: model.inComics?.id == comics.id) {
                    model.inComics = comics
                    model.inPhotos = false
                }
            }
            if model.photoConfig?.available == true {
                LibraryChip(title: L("photos"), selected: model.inPhotos) {
                    model.inPhotos = true
                    model.inComics = nil
                }
            }
        }
    }

    /// One row chooses what shows below it: what the library suggests, or
    /// the library itself by one of the kinds it can be browsed by.
    @ViewBuilder
    private func views(_ section: Section?) -> some View {
        let kinds: [Kind] = section.map { $0.kinds.isEmpty ? [$0.kind] : $0.kinds } ?? []
        let by: Kind? = section.map { model.browsedBy($0) ?? $0.kind }
        Picker(L("library"), selection: Binding<Kind?>(
            get: { model.browsing ? by : nil },
            set: { chosen in
                if let chosen {
                    if let section {
                        model.browseBy(section, kind: chosen)
                    }
                    model.browsing = true
                } else {
                    model.browsing = false
                }
            }
        )) {
            Text(L("discover")).tag(Kind?.none)
            ForEach(kinds, id: \.self) { kind in
                Text(section?.kinds.isEmpty != false ? L("all_of") : kind.shownTitle).tag(Kind?.some(kind))
            }
        }
    }

    /// The orders to browse the library in; choosing the one that is in use
    /// turns it around.
    @ViewBuilder
    private func sortChoices(_ section: Section) -> some View {
        let current = model.sortOf(section)
        ForEach(sorts, id: \.key) { sort in
            let chosen = current?.split(separator: ":").first.map(String.init) == sort.key
            let descending = chosen ? current?.hasSuffix(":desc") == true : sort.descendingByDefault
            Button {
                let down = chosen ? !descending : sort.descendingByDefault
                model.sort(section, sort: "\(sort.key):\(down ? "desc" : "asc")")
            } label: {
                if chosen {
                    Label(sort.shownTitle, systemImage: descending ? "chevron.down" : "chevron.up")
                        .accessibilityLabel("\(sort.shownTitle), \(L(descending ? "descending" : "ascending"))")
                } else {
                    Text(sort.shownTitle)
                }
            }
        }
    }
}

/// How many items a row of the discover view asks for.
private let rowSize: UInt32 = 16

/// What a library suggests: where the user can go on, what was added last
/// and what the user played last, played most and rated highest.
private struct DiscoverScreen: View {
    @EnvironmentObject private var model: AppModel
    let section: Section

    /// What the server makes of the library itself; `nil` while it is asked.
    @State private var own: Discover?

    private struct Shown: Hashable {
        var section: String
        var library: Int
        var home: Int
    }

    var body: some View {
        let shown = Shown(section: section.id, library: model.libraryVersion, home: model.homeVersion)
        Answered("deck:\(section.id)", again: shown) {
            try await bridge.sectionOnDeck(section: section.id)
        } content: { onDeck in
            Answered("newest:\(section.id):\(rowSize)", again: shown) {
                try await bridge.sectionNewest(section: section.id, kind: section.kind, size: rowSize)
            } content: { newest in
                rows([
                    ("continue_watching", onDeck),
                    ("recently_added", newest),
                    ("recently_played", own?.recentlyPlayed),
                    ("most_played", own?.mostPlayed),
                    ("highest_rated", own?.highestRated),
                ])
            }
        }
        .task(id: shown) {
            do {
                own = try await bridge.sectionDiscover(section: section.id, kind: section.kind, size: rowSize)
            } catch is CancellationError {
            } catch {
                own = Discover(recentlyPlayed: [], mostPlayed: [], highestRated: [])
            }
        }
    }

    @ViewBuilder
    private func rows(_ all: [(title: String, items: [Item]?)]) -> some View {
        let there = all.filter { $0.items?.isEmpty != true }
        if there.isEmpty {
            Text(L("nothing_to_discover"))
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(24)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(there, id: \.title) { row in
                        ItemRow(title: L(row.title), items: row.items, bones: section.coverRatio) { model.open(.details(item: $0)) }
                    }
                }
                .padding(.bottom, 16)
            }
            .refreshable { model.refreshLibrary() }
        }
    }
}
