import SwiftUI

/// What is kept on this device, for when no server answers: the copies to
/// play and the books to read. Nothing here asks a server anything.
struct OfflineScreen: View {
    @EnvironmentObject private var model: AppModel

    @State private var copies: [Item]?
    @State private var books: [KeptBook]?

    var body: some View {
        NavigationStack {
            list
                .navigationTitle(L("available_offline"))
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button {
                            model.toOverview()
                        } label: {
                            Label(L("back"), systemImage: "chevron.backward")
                        }
                    }
                }
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    if let playing = model.playing, !model.playerOpen {
                        MiniPlayer(playing: playing)
                    }
                }
        }
        .task(id: model.downloadsVersion) {
            let items = (try? await bridge.offlineItems()) ?? []
            books = bridge.keptBooks()
            copies = items
        }
        .background {
            // Each on a view of its own: one view presents one thing.
            Color.clear.fullScreenCover(isPresented: Binding(
                get: { model.playerOpen && model.playing != nil },
                set: { if !$0 { model.playerOpen = false } }
            )) {
                if let playing = model.playing {
                    PlayerScreen(playing: playing).environmentObject(model)
                }
            }
            Color.clear.fullScreenCover(isPresented: Binding(
                get: { model.reading != nil },
                set: { if !$0 { model.reading = nil } }
            )) {
                if let reading = model.reading {
                    ReaderScreen(reading: reading).environmentObject(model)
                }
            }
            ResumeDialog()
        }
    }

    @ViewBuilder
    private var list: some View {
        if let copies, let books {
            if copies.isEmpty && books.isEmpty {
                Text(L("nothing_kept"))
                    .multilineTextAlignment(.center)
                    .foregroundStyle(.secondary)
                    .padding(32)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                List {
                    if !books.isEmpty {
                        SwiftUI.Section {
                            ForEach(books, id: \.fileId) { book in
                                KeptBookLine(book: book)
                            }
                        } header: {
                            Text(L("books")).textCase(nil)
                        }
                    }
                    if !copies.isEmpty {
                        SwiftUI.Section {
                            ForEach(copies, id: \.id) { item in
                                ItemLine(item: item, numbered: false) {
                                    model.act { try await bridge.playOffline(id: item.id) }
                                }
                                .listRowInsets(EdgeInsets())
                            }
                        } header: {
                            Text(L("to_play")).textCase(nil)
                        }
                    }
                }
                .listStyle(.plain)
            }
        } else {
            Color.clear
        }
    }
}

/// A book that is kept on this device: a tap reads it, the bin (or a swipe)
/// forgets it.
struct KeptBookLine: View {
    @EnvironmentObject private var model: AppModel
    let book: KeptBook

    private func forget() {
        bridge.forgetBook(fileId: book.fileId)
        model.keptChanged()
    }

    var body: some View {
        HStack(spacing: 12) {
            Button {
                if let kept = bridge.keptBook(fileId: book.fileId) {
                    model.read(kept)
                }
            } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(book.title).lineLimit(1)
                    if let author = book.author {
                        Text(author).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Button(role: .destructive, action: forget) {
                Image(systemName: "trash").accessibilityLabel(L("stop_keeping"))
            }
            .buttonStyle(.borderless)
        }
        .swipeActions(edge: .trailing) {
            Button(role: .destructive, action: forget) {
                Label(L("stop_keeping"), systemImage: "trash")
            }
        }
    }
}
