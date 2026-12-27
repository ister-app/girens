import SwiftUI

/// How large the heading of a row is: on a Mac there is room for one that
/// stands out.
#if os(macOS)
private let shelfFont = Font.title2.weight(.semibold)
#else
private let shelfFont = Font.title3.weight(.semibold)
#endif

/// How many of the newest items of a library the start page shows.
private let newestCount: UInt32 = 12

/// Every card of the start page is as high as the next: its picture is 190
/// high, and as wide as what it shows asks for.
private let artHeight: CGFloat = 190
private let wideCorner: CGFloat = 20

/// The shapes a card of the start page has.
private enum CardShape {
    /// The wide picture of a film, a series or an episode.
    case wide
    /// The cover of an album, a podcast or a playlist.
    case square
    /// The cover of a book or a comic, two wide to three high.
    case upright

    var width: CGFloat {
        switch self {
        case .wide: return 290
        case .square: return 190
        case .upright: return 127
        }
    }
}

private extension Item {
    var cardShape: CardShape {
        if isBook { return .upright }
        return isSquare ? .square : .wide
    }
}

private extension Section {
    /// What the cards of a library will look like, before any is there.
    var cardShape: CardShape {
        if id.hasPrefix("book-") { return .upright }
        return kind == .artist || kind == .album || kind == .track ? .square : .wide
    }
}

/// The start page of a server: what the user is in the middle of, and of
/// each library what came last. Its title is the name of the server, which
/// opens the menu to go to another one with.
struct HomeScreen: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                Answered("deck", again: model.homeVersion) {
                    try await bridge.onDeck()
                } content: { items in
                    WideRow(title: L("continue_watching"), items: items, shape: .wide, onTitle: nil)
                }
                ForEach(model.sections, id: \.id) { section in
                    Answered("newest:\(section.id):\(newestCount)", again: model.homeVersion) {
                        try await bridge.sectionNewest(section: section.id, kind: section.kind, size: newestCount)
                    } content: { items in
                        WideRow(title: section.title.capitalizedFirst, items: items, shape: section.cardShape) {
                            model.showLibrary(section)
                        }
                    }
                }
                Answered("playlists", again: model.homeVersion) {
                    try await bridge.playlists()
                } content: { items in
                    WideRow(title: L("playlists"), items: items, shape: .square, onTitle: nil)
                }
            }
            .padding(.bottom, 16)
        }
        .refreshable { model.changed() }
        .navigationTitle(server.name ?? server.host)
        .navigationBarTitleDisplayMode(.inline)
        .toolbarTitleMenu {
            ForEach(model.accounts, id: \.id) { account in
                Button {
                    model.openAccount(account)
                } label: {
                    Label(account.shownName, systemImage: account.active ? "checkmark" : "server.rack")
                }
            }
            if model.account?.kind == .plex {
                Button(L("servers_of_account")) { model.otherServer() }
            }
            Divider()
            Button {
                model.addServer()
            } label: {
                Label(L("add_server"), systemImage: "plus")
            }
            Button(L("to_servers")) { model.toOverview() }
        }
        #if os(iOS)
        // What is kept on this device and what plays elsewhere: a place of
        // their own, one tap from the first page. A Mac has them down its side.
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                // Always in this place, as the guidelines of Google Cast ask.
                CastButton()
                if server.canRemote {
                    Button {
                        model.open(.settings(part: .nowPlaying))
                    } label: {
                        Label(L("now_playing"), systemImage: "play.tv")
                    }
                }
                if server.canDownload {
                    Button {
                        model.open(.settings(part: .downloads))
                    } label: {
                        Label(L("downloads"), systemImage: model.downloading ? "arrow.down.circle.fill" : "arrow.down.circle")
                    }
                }
            }
        }
        #endif
    }
}

/// A row of cards under a heading, which leads on when `onTitle`. `items`
/// is `nil` while they are asked for (`shape` is then what to expect); a
/// row without any is left out.
private struct WideRow: View {
    @EnvironmentObject private var model: AppModel
    let title: String
    let items: [Item]?
    let shape: CardShape
    let onTitle: (() -> Void)?

    var body: some View {
        if items?.isEmpty != true {
            VStack(alignment: .leading, spacing: 0) {
                heading
                ShelfScroll {
                    LazyHStack(alignment: .top, spacing: 10) {
                        if let items {
                            ForEach(items, id: \.id) { item in
                                WideCard(item: item) { model.open(.details(item: item)) }
                            }
                        } else {
                            ForEach(0..<4, id: \.self) { _ in
                                VStack(alignment: .leading, spacing: 0) {
                                    Bone(corner: wideCorner).frame(width: shape.width, height: artHeight)
                                    Bone().frame(width: 96, height: 14).padding(.top, 10)
                                    Bone().frame(width: 64, height: 11).padding(.top, 8)
                                }
                            }
                        }
                    }
                    .padding(.horizontal, 16)
                }
                .scrollDisabled(items == nil)
            }
        }
    }

    @ViewBuilder
    private var heading: some View {
        if let onTitle {
            Button(action: onTitle) {
                HStack(spacing: 4) {
                    Text(title).font(shelfFont)
                    Image(systemName: "chevron.forward")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.horizontal, 16)
            .padding(.top, 20)
            .padding(.bottom, 10)
        } else {
            Text(title)
                .font(shelfFont)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 16)
                .padding(.top, 20)
                .padding(.bottom, 10)
        }
    }
}

/// An item as a card: its picture, with under it what it is called and a
/// line about it.
private struct WideCard: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    let action: () -> Void

    var body: some View {
        let shape = item.cardShape
        // A narrow card has less room for its words.
        let narrow = shape == .upright
        Button(action: action) {
            VStack(alignment: .leading, spacing: 0) {
                // The wide picture of a film or series; an episode or a clip
                // has a wide one of its own, the rest a cover.
                Cover(item: item, art: item.kind == .movie || item.kind == .show || item.kind == .season, still: true)
                    .frame(width: shape.width, height: artHeight)
                    .overlay(alignment: .bottom) {
                        if let progress = item.progress {
                            ProgressLine(value: progress).frame(height: 4)
                        }
                    }
                    .clipShape(RoundedRectangle(cornerRadius: wideCorner))
                // As high as the words of a wide card, whatever the card: a
                // row is as high as its first card, and a narrow one first
                // would cut the line under a wide one.
                VStack(alignment: .leading, spacing: 0) {
                    Text(" ").font(.body.weight(.medium)).padding(.top, 8)
                    Text(" ").font(.subheadline).padding(.top, 2)
                }
                .hidden()
                .overlay(alignment: .topLeading) {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(item.bookTitle ?? item.title)
                            .font(narrow ? .subheadline.weight(.medium) : .body.weight(.medium))
                            .lineLimit(1)
                            .padding(.top, 8)
                        Text(about ?? " ")
                            .font(narrow ? .caption : .subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .padding(.top, 2)
                    }
                    .frame(width: shape.width, alignment: .leading)
                }
            }
            .frame(width: shape.width, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .contextMenu { CardMenu(model: model, item: item, open: action) }
    }

    private var about: String? {
        // A chapter goes by the name of its book, with its own under it.
        if item.bookTitle != nil {
            return item.title
        }
        switch item.kind {
        case .episode:
            return [item.grandparentTitle, item.seasonEpisode].compactMap { $0 }.joined(separator: " · ")
        case .movie:
            if let summary = item.summary, !summary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return summary
            }
            return item.subtitle
        default:
            return item.subtitle
        }
    }
}
