import SwiftUI

#if os(macOS)
/// For a check without a pointer: the arrows of every row show.
@MainActor
enum ShelfPointer {
    static var everywhere = false
}
#endif

/// A row that goes on past the side of the page. On an iPhone a finger
/// moves it; on a Mac a trackpad does, and for a mouse an arrow shows at
/// each side that has more while the pointer is over the row.
struct ShelfScroll<Content: View>: View {
    @ViewBuilder let content: Content

    #if os(macOS)
    @State private var position = ScrollPosition()
    @State private var at = Place(x: 0, shown: 0, whole: 0)
    @State private var over = false

    private struct Place: Equatable {
        var x: CGFloat
        var shown: CGFloat
        var whole: CGFloat
    }

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) { content }
            .scrollPosition($position)
            .onScrollGeometryChange(for: Place.self) { geometry in
                Place(x: geometry.contentOffset.x, shown: geometry.containerSize.width, whole: geometry.contentSize.width)
            } action: { _, now in
                at = now
            }
            .overlay(alignment: .leading) {
                if over || ShelfPointer.everywhere, at.x > 1 {
                    arrow("chevron.left", by: -1)
                }
            }
            .overlay(alignment: .trailing) {
                if over || ShelfPointer.everywhere, at.x + at.shown < at.whole - 1 {
                    arrow("chevron.right", by: 1)
                }
            }
            .onHover { over = $0 }
            .animation(.easeInOut(duration: 0.15), value: over)
    }

    /// Moves the row most of a page to one side.
    private func arrow(_ symbol: String, by direction: CGFloat) -> some View {
        Button {
            let to = min(max(0, at.x + direction * at.shown * 0.85), max(0, at.whole - at.shown))
            withAnimation(.easeInOut(duration: 0.3)) {
                position.scrollTo(x: to)
            }
        } label: {
            Image(systemName: symbol)
                .font(.body.weight(.semibold))
                .frame(width: 32, height: 32)
                .background(.regularMaterial, in: Circle())
                .shadow(color: .black.opacity(0.25), radius: 4, y: 1)
                // Drawn small, but no smaller to press than a finger.
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 8)
        .transition(.opacity)
        .accessibilityLabel(L(direction < 0 ? "previous" : "next"))
    }
    #else
    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) { content }
    }
    #endif
}

/// All the playlists of the server, to open one of.
struct PlaylistsScreen: View {
    @EnvironmentObject private var model: AppModel

    /// Whether a dynamic playlist is being made.
    @State private var makes = false

    var body: some View {
        Answered("playlists", again: model.homeVersion) {
            try await bridge.playlists()
        } content: { playlists in
            ScrollView {
                if let playlists {
                    if playlists.isEmpty {
                        Text(L("empty")).foregroundStyle(.secondary).padding(40).frame(maxWidth: .infinity)
                    } else {
                        LazyVGrid(
                            columns: [GridItem(.adaptive(minimum: 150), spacing: 16, alignment: .top)], spacing: 16
                        ) {
                            ForEach(playlists, id: \.id) { playlist in
                                ItemCard(item: playlist) { model.open(.details(item: playlist)) }
                            }
                        }
                        .padding(16)
                    }
                } else {
                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: 150), spacing: 16, alignment: .top)], spacing: 16
                    ) {
                        ForEach(0..<6, id: \.self) { _ in SkeletonCard(ratio: 1) }
                    }
                    .padding(16)
                }
            }
        }
        .navigationTitle(L("playlists"))
        .toolbar {
            // A server that keeps playlists made by rules gets a button to make one.
            if model.canSmartPlaylists {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        makes = true
                    } label: {
                        Label(L("smart_new"), systemImage: "plus")
                    }
                }
            }
        }
        .sizedSheet(isPresented: $makes) {
            SmartPlaylistSheet(libraries: SmartPlaylistSheet.libraries(of: model.sections)) { id in
                makes = false
                model.changed()
                // The page of a playlist is opened with what the list
                // tells of it.
                Task {
                    if let made = try? await bridge.playlists().first(where: { $0.id == id }) {
                        model.open(.details(item: made))
                    }
                }
            }
            .environmentObject(model)
        }
    }
}
