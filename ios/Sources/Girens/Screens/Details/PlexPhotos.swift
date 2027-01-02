import SwiftUI

// What a library of photos of a Plex server holds. (The photos of an Ister
// server have a tab of their own.)

private let albumPage = 100

/// An album of photos: what is in it, each page asked for when it comes in view.
struct PhotoAlbumScreen: View {
    @EnvironmentObject private var model: AppModel
    let album: Item

    var body: some View {
        let album = album
        Listed("album:\(album.id)", again: model.homeVersion, size: albumPage) { error in
            model.say(said(error))
        } ask: { offset, size in
            let page = try await bridge.childrenPage(id: album.id, offset: offset, size: size)
            return (page.items, Int(page.total))
        } content: { (listing: Listing<Item>) in
            HandledScroll {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 12, alignment: .top)], spacing: 12) {
                    Places(listing: listing) { _ in
                        SkeletonCard(ratio: 1)
                    } content: { _, one in
                        ItemCard(item: one) { model.open(.details(item: one)) }
                    }
                }
                .padding(16)
                if listing.total == 0 {
                    Text(L("empty")).foregroundStyle(.secondary).padding(32)
                }
            }
        }
        .navigationTitle(album.title)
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
