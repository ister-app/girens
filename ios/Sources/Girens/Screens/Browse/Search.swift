import SwiftUI

/// One of a row of choices of which one is in use, like the libraries to
/// look in.
struct LibraryChip: View {
    let title: String
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline)
                .lineLimit(1)
                .padding(.horizontal, 14)
                .padding(.vertical, 7)
                .foregroundStyle(selected ? Color.white : Color.primary)
                .background(selected ? girensYellow : Color(.secondarySystemFill), in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// A row of chips that scrolls sideways.
struct LibraryChips<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) { content }
                .padding(.horizontal, 16)
                .padding(.vertical, 8)
        }
    }
}

/// The kinds in the order the page shows them in, each with what it is called.
private let names: [(kind: Kind, title: String)] = [
    (.movie, "movies"),
    (.show, "shows"),
    (.episode, "episodes"),
    (.artist, "artists"),
    (.album, "albums"),
    (.track, "tracks"),
    (.playlist, "playlists"),
    (.clip, "videos"),
    (.season, "seasons"),
    (.other, "more"),
]

/// What was found of one kind.
private struct Found: Identifiable {
    let kind: Kind
    let title: String
    let items: [Item]
    var id: Kind { kind }
}

/// What was found kind by kind; a kind without a name of its own is under "More".
private func grouped(_ found: [Item]) -> [Found] {
    let by = Dictionary(grouping: found) { item in
        names.contains { $0.kind == item.kind } ? item.kind : Kind.other
    }
    return names.compactMap { name in
        by[name.kind].map { Found(kind: name.kind, title: L(name.title), items: $0) }
    }
}

#if os(macOS)
/// How wide the card of a kind is in a row of what was found.
private func width(of kind: Kind) -> CGFloat {
    switch kind {
    case .episode, .clip: return 260
    case .artist, .album, .track, .playlist: return 150
    default: return 140
    }
}
#endif

/// Looks for what was typed in all libraries or in one of them, and shows
/// what was found kind by kind.
struct SearchScreen: View {
    @EnvironmentObject private var model: AppModel

    /// What was found; `nil` when the server found nothing.
    @State private var found: [Item]? = []
    @State private var searching = false

    /// A track plays; anything else has a page.
    private func chosen(_ item: Item) {
        if item.kind == .track {
            model.play(item)
        } else {
            model.open(.details(item: item))
        }
    }

    #if os(iOS)
    /// Whether the field has the keys.
    @FocusState private var typing: Bool

    /// What to search for. Always on the page: a field of the bar only shows
    /// once the page is pulled down, which nothing tells.
    private var field: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField(L("search_hint"), text: $model.query)
                .focused($typing)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
                .submitLabel(.search)
                .onSubmit { typing = false }
            if !model.query.isEmpty {
                Button {
                    model.query = ""
                    typing = true
                } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(L("clear_search"))
            }
        }
        .padding(.horizontal, 12)
        .frame(height: 40)
        .background(Color.secondary.opacity(0.14), in: RoundedRectangle(cornerRadius: 12))
        .padding(.horizontal, 16)
        .padding(.top, 4)
    }
    #endif

    private struct Asked: Hashable {
        var text: String
        var section: String?
    }

    var body: some View {
        let section = model.searchSection
        VStack(spacing: 0) {
            // On a Mac the field is in the bar of the window, on every page.
            #if os(iOS)
            field
            #endif
            LibraryChips {
                LibraryChip(title: L("all_libraries"), selected: section == nil) { model.searchSection = nil }
                ForEach(model.sections, id: \.id) { one in
                    LibraryChip(title: one.title.capitalizedFirst, selected: one.id == section?.id) { model.searchSection = one }
                }
            }
            if searching && (found ?? []).isEmpty {
                ScrollView { SkeletonLines(count: 8) }.scrollDisabled(true)
            } else if let found {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        #if os(macOS)
                        // With room to spare: a row of covers for each kind.
                        let asked = model.query.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !asked.isEmpty {
                            Text("\(L("search")): \(asked)")
                                .font(.largeTitle.weight(.bold))
                                .lineLimit(1)
                                .padding(.horizontal, 16)
                                .padding(.top, 8)
                        }
                        ForEach(grouped(found)) { group in
                            Heading(group.title)
                            ShelfScroll {
                                LazyHStack(alignment: .top, spacing: 12) {
                                    ForEach(group.items, id: \.id) { item in
                                        ItemCard(item: item, still: group.kind == .episode) { chosen(item) }
                                            .frame(width: width(of: group.kind))
                                    }
                                }
                                .padding(.horizontal, 16)
                            }
                        }
                        #else
                        ForEach(grouped(found)) { group in
                            Heading(group.title)
                            ForEach(group.items, id: \.id) { item in
                                ItemLine(item: item, numbered: false) { chosen(item) }
                            }
                        }
                        #endif
                    }
                    .padding(.bottom, 16)
                }
                .scrollDismissesKeyboard(.immediately)
            } else {
                Text(L("nothing_found"))
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .navigationTitle(L("search"))
        .navigationBarTitleDisplayMode(.inline)
        #if os(iOS)
        // Ready to type in as soon as the page shows.
        .onAppear { typing = model.query.isEmpty }
        #endif
        .task(id: Asked(text: model.query.trimmingCharacters(in: .whitespacesAndNewlines), section: section?.id)) {
            await search(model.query.trimmingCharacters(in: .whitespacesAndNewlines), in: section?.id)
        }
    }

    private func search(_ text: String, in section: String?) async {
        if text.count < 2 {
            found = []
            searching = false
            return
        }
        searching = true
        // Not for every letter that is typed.
        try? await Task.sleep(nanoseconds: 300_000_000)
        if Task.isCancelled { return }
        let answer = (try? await bridge.searchAll(query: text, section: section, limit: 48)) ?? []
        if Task.isCancelled { return }
        var seen = Set<String>()
        let unique = answer.filter { seen.insert($0.id).inserted }
        found = unique.isEmpty ? nil : unique
        searching = false
    }
}
