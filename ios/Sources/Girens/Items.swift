import SwiftUI

/// The corner of a cover.
let coverCorner: CGFloat = 8

/// The cover of an item, or with `still` the picture of an episode itself,
/// with its title under it. As wide as the frame it is given.
struct ItemCard: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    var still = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 0) {
                Cover(item: item, still: still)
                    .aspectRatio(still && item.kind == .episode ? 16.0 / 9.0 : item.coverRatio, contentMode: .fit)
                    .overlay(alignment: .topTrailing) {
                        if item.watched {
                            Image(systemName: "checkmark.circle.fill")
                                .font(.body)
                                .symbolRenderingMode(.palette)
                                .foregroundStyle(.white, girensYellow)
                                .padding(6)
                        }
                    }
                    .overlay(alignment: .bottom) {
                        if let progress = item.progress {
                            ProgressLine(value: progress).frame(height: 3)
                        }
                    }
                    .clipShape(RoundedRectangle(cornerRadius: coverCorner))
                Text(item.kind == .episode ? item.grandparentTitle ?? item.title : item.bookTitle ?? item.title)
                    .font(.subheadline)
                    .lineLimit(1)
                    .padding(.top, 6)
                Text(under ?? " ")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .padding(.bottom, 4)
            }
            .padding(.horizontal, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .contextMenu { CardMenu(model: model, item: item, open: action) }
    }

    private var under: String? {
        if item.kind == .episode {
            return [item.seasonEpisode, item.title].compactMap { $0 }.joined(separator: " · ")
        }
        // A chapter goes by the name of its book, with its own under it.
        if item.bookTitle != nil {
            return item.title
        }
        return item.subtitle
    }
}

/// A row of cards that scrolls sideways, under a heading. `items` is `nil`
/// while the server is asked: the row is there already, in bones.
struct ItemRow: View {
    let title: String
    let items: [Item]?
    var cardWidth: CGFloat = 116
    /// The shape of the pictures to expect while `items` are asked for.
    var bones: CGFloat = 2.0 / 3.0
    let action: (Item) -> Void

    var body: some View {
        if let items {
            if !items.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    Heading(title)
                    ShelfScroll {
                        LazyHStack(alignment: .top, spacing: 12) {
                            ForEach(items, id: \.id) { item in
                                ItemCard(item: item) { action(item) }.frame(width: cardWidth)
                            }
                        }
                        .padding(.horizontal, 16)
                    }
                }
            }
        } else {
            SkeletonRow(title: title, cardWidth: cardWidth, ratio: bones)
        }
    }
}

/// How large a heading is: on a Mac there is room for one that stands out.
#if os(macOS)
private let headingFont = Font.title2.weight(.semibold)
#else
private let headingFont = Font.headline
#endif

/// The heading over a part of a page.
struct Heading: View {
    let title: String

    init(_ title: String) {
        self.title = title
    }

    var body: some View {
        Text(title)
            .font(headingFont)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16)
            .padding(.top, 20)
            .padding(.bottom, 10)
    }
}

/// An item as a line of a list: an episode of a season, a track of an
/// album. `numbered` shows its number in place of its picture. On the page
/// of an album, `albumArtist` is whose album it is: a track of someone
/// else, or with someone else, tells so. Put a menu behind it with
/// `.contextMenu` or as `trailing`.
struct ItemLine<Trailing: View>: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    let numbered: Bool
    let albumArtist: String?
    let action: () -> Void
    let trailing: Trailing

    init(item: Item, numbered: Bool, albumArtist: String? = nil, action: @escaping () -> Void, @ViewBuilder trailing: () -> Trailing) {
        self.item = item
        self.numbered = numbered
        self.albumArtist = albumArtist
        self.action = action
        self.trailing = trailing()
    }

    var body: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 0) {
                    if numbered {
                        // What is followed shows its state where a song has its number.
                        if let state {
                            Image(systemName: state.symbol)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .frame(width: 32, alignment: .leading)
                                .accessibilityLabel(state.name)
                        } else {
                            Text(item.index.map(String.init) ?? "")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .frame(width: 32, alignment: .leading)
                        }
                    } else {
                        Cover(item: item, still: true)
                            .aspectRatio(item.kind == .episode ? 16.0 / 9.0 : item.coverRatio, contentMode: .fit)
                            .frame(height: 56)
                            .clipShape(RoundedRectangle(cornerRadius: coverCorner))
                            .padding(.trailing, 12)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).lineLimit(1).foregroundStyle(item.pending ? .secondary : .primary)
                        if let under {
                            Text(under).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        if let progress = item.progress {
                            ProgressLine(value: progress).padding(.top, 2)
                        }
                    }
                    Spacer(minLength: 0)
                    if item.kind == .track {
                        if let duration = item.durationMs {
                            Text(clock(Int64(duration)))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .padding(.leading, 12)
                        }
                    } else if let state, !numbered {
                        Image(systemName: state.symbol)
                            .foregroundStyle(.secondary)
                            .padding(.leading, 12)
                            .accessibilityLabel(state.name)
                    } else if item.watched {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundStyle(.tint)
                            .padding(.leading, 12)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            trailing
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .contentShape(Rectangle())
        .contextMenu { CardMenu(model: model, item: item, open: action) }
    }

    private var title: String {
        if item.kind == .episode, let index = item.index {
            return "\(index). \(item.title)"
        }
        return item.title
    }

    /// How an episode of a podcast or a chapter of a book stands: yet to be
    /// fetched by the server, played, or begun.
    private var state: (symbol: String, name: String)? {
        guard item.isFollowed else { return nil }
        if item.pending {
            return ("icloud.and.arrow.down", L("not_fetched_yet"))
        }
        if item.watched {
            return ("checkmark", L("played"))
        }
        if item.viewOffsetMs > 0 {
            return ("pause.fill", L("begun"))
        }
        return nil
    }

    private var under: String? {
        if item.isFollowed {
            return item.followedDetail ?? (numbered ? nil : item.subtitle)
        }
        switch item.kind {
        case .episode: return item.durationMs.map { minutes(Int64($0)) }
        case .track:
            guard numbered else { return item.subtitle }
            guard let artist = item.grandparentTitle, !artist.isEmpty, artist != albumArtist else { return nil }
            return artist
        default: return item.subtitle
        }
    }
}

extension ItemLine where Trailing == EmptyView {
    init(item: Item, numbered: Bool, action: @escaping () -> Void) {
        self.init(item: item, numbered: numbered, action: action) { EmptyView() }
    }
}

/// How far something is, as a line in the colour of the app. Drawn here:
/// the bar of the system takes the colour of the system on a Mac, and
/// loses the one it was given when the page turns light or dark.
struct ProgressLine: View {
    let value: Double

    var body: some View {
        GeometryReader { room in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.primary.opacity(0.18))
                Capsule().fill(girensYellow).frame(width: room.size.width * min(1, max(0, value)))
            }
        }
        .frame(height: 4)
        .accessibilityElement()
        .accessibilityValue(Text("\(Int((min(1, max(0, value)) * 100).rounded())) %"))
    }
}

/// What the secondary click on an item offers, wherever it shows: on a Mac
/// that is where one looks for what can be done with it.
struct CardMenu: View {
    let model: AppModel
    let item: Item
    /// What a click on the item does.
    let open: () -> Void

    var body: some View {
        if item.kind != .photo {
            Button {
                model.play(item)
            } label: {
                Label(L("play"), systemImage: "play")
            }
            if !item.playable {
                Button {
                    model.play(item, shuffle: true)
                } label: {
                    Label(L("shuffle"), systemImage: "shuffle")
                }
            }
            if item.playable && item.viewOffsetMs > 0 {
                Button {
                    model.play(item, start: .beginning)
                } label: {
                    Label(L("from_beginning"), systemImage: "backward.end")
                }
            }
            Divider()
            QueueChoices(model: model, item: item)
            if item.isVideo || item.kind == .show || item.kind == .season {
                Divider()
                Button {
                    let item = item
                    model.act {
                        if item.watched {
                            try await bridge.markUnwatched(id: item.id)
                        } else {
                            try await bridge.markWatched(id: item.id)
                        }
                        model.changed()
                    }
                } label: {
                    Label(
                        item.watched ? L("mark_unwatched") : L("mark_watched"),
                        systemImage: item.watched ? "circle" : "checkmark.circle"
                    )
                }
            }
            if item.kind != .track {
                Divider()
                Button {
                    model.open(.details(item: item))
                } label: {
                    Label(L("open"), systemImage: "arrow.up.forward.square")
                }
            }
        }
    }
}
