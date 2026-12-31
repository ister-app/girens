import SwiftUI

extension Kind {
    /// What a view that shows this kind holds.
    var viewTitle: String {
        switch self {
        case .artist: return L("artists")
        case .album: return L("albums")
        case .track: return L("tracks")
        case .movie: return L("movies")
        case .episode: return L("episodes")
        default: return L("shows")
        }
    }
}

/// A view while it is being made or changed, for a sheet to show.
struct ViewEdit: Identifiable {
    let id = UUID()
    let view: SavedView
}

/// A view that is not kept yet, of a library.
@MainActor
private func newView(of section: Section) -> SavedView {
    SavedView(
        id: "", name: "", holds: bridge.viewKinds(section: section.id).first ?? section.kind,
        section: section.id, any: false, rules: [], limit: nil, sort: "titleSort:asc", plain: true
    )
}

/// The views the user keeps of a library: rules that pick from it what
/// fits them, under a name.
struct ViewsScreen: View {
    @EnvironmentObject private var model: AppModel
    let section: Section

    @State private var version = 0
    @State private var views: [SavedView]?
    @State private var failed: String?
    @State private var edits: ViewEdit?
    @State private var deletes: SavedView?

    var body: some View {
        Group {
            if let views {
                list(views)
            } else if let failed {
                ContentUnavailableView(
                    L("diag_no_answer"), systemImage: "exclamationmark.triangle", description: Text(failed)
                )
            } else {
                ScrollView { SkeletonTexts(count: 4) }
            }
        }
        .navigationTitle(L("mng_views_of", section.title))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    edits = ViewEdit(view: newView(of: section))
                } label: {
                    Label(L("mng_view_new"), systemImage: "plus")
                }
            }
        }
        .task(id: "\(version)|\(model.homeVersion)") {
            do {
                views = try await bridge.savedViews(section: section.id)
                failed = nil
            } catch is CancellationError {
            } catch {
                failed = said(error)
            }
        }
        .sizedSheet(item: $edits) { edit in
            SmartPlaylistSheet(view: edit.view, kinds: bridge.viewKinds(section: section.id)) { _ in
                edits = nil
                version += 1
            }
            .environmentObject(model)
        }
        .background {
            if let view = deletes {
                ConfirmDialog(
                    title: L("mng_view_delete"), about: L("mng_view_delete_about", view.name), done: L("delete"),
                    onClose: { deletes = nil }
                ) {
                    model.act {
                        try await bridge.deleteView(view: view.id)
                        version += 1
                    }
                }
            }
        }
    }

    private func list(_ views: [SavedView]) -> some View {
        Form {
            SwiftUI.Section {
                if views.isEmpty {
                    Text(L("mng_no_views")).foregroundStyle(.secondary)
                }
                ForEach(views, id: \.id) { view in
                    SettingsLine(
                        symbol: "line.3.horizontal.decrease.circle", title: view.name,
                        about: view.section == nil
                            ? view.holds.viewTitle + " • " + L("mng_view_all_libraries") : view.holds.viewTitle
                    ) {
                        model.open(.view(view: view))
                    }
                    .contextMenu { choices(view) }
                    .swipeActions(edge: .trailing) {
                        Button(L("delete"), role: .destructive) { deletes = view }
                        if view.plain {
                            Button(L("mng_view_change")) { edits = ViewEdit(view: view) }
                        }
                    }
                }
            } footer: {
                Text(L("mng_views_about"))
            }
        }
    }

    @ViewBuilder
    private func choices(_ view: SavedView) -> some View {
        if view.plain {
            Button {
                edits = ViewEdit(view: view)
            } label: {
                Label(L("mng_view_change"), systemImage: "slider.horizontal.3")
            }
        }
        Button(role: .destructive) {
            deletes = view
        } label: {
            Label(L("mng_view_delete"), systemImage: "trash")
        }
    }
}

/// What fits a view, as it is now.
struct ViewItemsScreen: View {
    @EnvironmentObject private var model: AppModel
    let opened: SavedView

    /// The view as it is after it was changed here.
    @State private var changed: SavedView?
    @State private var version = 0
    @State private var items: [Item]?
    @State private var failed: String?
    @State private var edits: ViewEdit?
    @State private var deletes = false

    private var view: SavedView { changed ?? opened }

    /// Tracks are told apart by their names: a line each.
    private var lines: Bool { view.holds == .track }

    var body: some View {
        Group {
            if let items {
                if items.isEmpty {
                    Text(L("mng_view_empty"))
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .padding(24)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    grid(items)
                }
            } else if let failed {
                ContentUnavailableView(
                    L("diag_no_answer"), systemImage: "exclamationmark.triangle", description: Text(failed)
                )
            } else {
                waiting
            }
        }
        .navigationTitle(view.name)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu {
                    if view.plain {
                        Button {
                            edits = ViewEdit(view: view)
                        } label: {
                            Label(L("mng_view_change"), systemImage: "slider.horizontal.3")
                        }
                    }
                    Button {
                        version += 1
                    } label: {
                        Label(L("refresh"), systemImage: "arrow.clockwise")
                    }
                    Button(role: .destructive) {
                        deletes = true
                    } label: {
                        Label(L("mng_view_delete"), systemImage: "trash")
                    }
                } label: {
                    Label(L("more"), systemImage: "ellipsis.circle")
                }
            }
        }
        .task(id: version) {
            do {
                items = try await bridge.viewItems(view: view.id)
                failed = nil
            } catch is CancellationError {
            } catch {
                failed = said(error)
            }
        }
        .sizedSheet(item: $edits) { edit in
            SmartPlaylistSheet(
                view: edit.view,
                kinds: edit.view.section.map { bridge.viewKinds(section: $0) } ?? [edit.view.holds]
            ) { saved in
                edits = nil
                changed = saved
                items = nil
                version += 1
                // The list of views this came from shows the new name.
                model.changed()
            }
            .environmentObject(model)
        }
        .background {
            if deletes {
                ConfirmDialog(
                    title: L("mng_view_delete"), about: L("mng_view_delete_about", view.name), done: L("delete"),
                    onClose: { deletes = false }
                ) {
                    let id = view.id
                    model.change { try await bridge.deleteView(view: id) }
                    model.back()
                }
            }
        }
    }

    /// The place of what fits, in the shape it comes in.
    private var waiting: some View {
        shelf {
            ForEach(0..<12, id: \.self) { _ in
                if lines {
                    SkeletonLine()
                } else {
                    SkeletonCard(ratio: ratio)
                }
            }
        }
        .scrollDisabled(true)
    }

    private var ratio: CGFloat {
        // Books come as albums, with a cover that stands upright.
        if view.section?.hasPrefix("book-") == true { return 2.0 / 3.0 }
        switch view.holds {
        case .episode: return 16.0 / 9.0
        case .artist, .album: return 1
        default: return 2.0 / 3.0
        }
    }

    private func grid(_ items: [Item]) -> some View {
        shelf {
            ForEach(items, id: \.id) { item in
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
        }
    }

    private func shelf<Held: View>(@ViewBuilder _ held: () -> Held) -> some View {
        ScrollView {
            let wide = view.holds == .episode
            // A line keeps its own distance.
            let gap: CGFloat = lines ? 0 : 12
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: lines ? 340 : wide ? 156 : 104), spacing: gap, alignment: .top)],
                spacing: gap,
                content: held
            )
            .padding(lines ? 0 : 16)
        }
    }
}
