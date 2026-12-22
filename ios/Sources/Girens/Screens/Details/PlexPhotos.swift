import SwiftUI

// What a library of photos of a Plex server holds. (The photos of an Ister
// server have a tab of their own.)

private let albumPage = 100

/// An album of photos: what is in it, fetched a page at a time.
struct PhotoAlbumScreen: View {
    @EnvironmentObject private var model: AppModel
    let album: Item

    @State private var held: [Item] = []
    /// How many there are in all; `nil` until the server answered once.
    @State private var total: Int?
    @State private var asking = false

    var body: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12, alignment: .top)], spacing: 12) {
                if total == nil && held.isEmpty {
                    ForEach(0..<12, id: \.self) { _ in
                        SkeletonCard(ratio: 1)
                    }
                } else {
                    ForEach(Array(held.enumerated()), id: \.element.id) { index, one in
                        ItemCard(item: one) { model.open(.details(item: one)) }
                            .onAppear {
                                // The next page is asked for when the end of what is held comes near.
                                if index >= held.count - 12 {
                                    Task { await more() }
                                }
                            }
                    }
                }
            }
            .padding(16)
            if total != nil && held.isEmpty {
                Text(L("empty")).foregroundStyle(.secondary).padding(32)
            }
        }
        .navigationTitle(album.title)
        .task { await more() }
    }

    private func more() async {
        if asking {
            return
        }
        if let total, held.count >= total {
            return
        }
        asking = true
        defer { asking = false }
        do {
            let page = try await bridge.childrenPage(
                id: album.id, offset: UInt32(held.count), size: UInt32(albumPage)
            )
            held += page.items
            // A page that is not full is the last, whatever the server counted.
            total = page.items.count < albumPage ? held.count : max(Int(page.total), held.count)
        } catch is CancellationError {
        } catch {
            model.say(said(error))
            if total == nil {
                total = 0
            }
        }
    }
}

/// A photo, as large as it fits, with the other photos of its album a swipe
/// away.
struct PlexPhotoScreen: View {
    let photo: Item

    /// Until the album answered there is the photo itself.
    @State private var album: [Item]?
    /// The photo the user swiped to.
    @State private var swiped: String?

    private var around: [Item] { album ?? [photo] }

    var body: some View {
        let around = around
        let shown = Binding(get: { swiped ?? photo.id }, set: { swiped = $0 })
        TabView(selection: shown) {
            ForEach(around, id: \.id) { one in
                FetchedPicture(
                    key: one.cover.map { "\(one.id)|\($0)|whole" }, blur: one.coverBlur, fit: true, plain: true
                ) { size in
                    guard let cover = one.cover else { return nil }
                    // A square of the longer side: the server keeps the shape
                    // of the photo, which is then large enough either way.
                    let side = UInt32(max(size.width, size.height))
                    return try await bridge.cover(item: one.id, picture: cover, width: side, height: side)
                }
                .tag(one.id)
            }
        }
        #if os(iOS)
        .tabViewStyle(.page(indexDisplayMode: .never))
        #endif
        .background(Color.black)
        .overlay(alignment: .bottom) {
            if around.count > 1, let at = around.firstIndex(where: { $0.id == shown.wrappedValue }) {
                Text("\(at + 1) / \(around.count)")
                    .font(.footnote.monospacedDigit())
                    .foregroundStyle(.white)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(Color.black.opacity(0.5), in: Capsule())
                    .padding(12)
            }
        }
        .task(id: photo.id) {
            guard let parent = photo.parentId, let all = try? await bridge.children(id: parent) else { return }
            let photos = all.filter { $0.kind == .photo && !$0.photoAlbum }
            if photos.contains(where: { $0.id == photo.id }) {
                album = photos
            }
        }
    }
}
