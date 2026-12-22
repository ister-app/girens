import SwiftUI

/// The corner of a cover.
let coverCorner: CGFloat = 8

/// The cover of an item, or with `still` the picture of an episode itself,
/// with its title under it. As wide as the frame it is given.
struct ItemCard: View {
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
                                .font(.system(size: 18))
                                .symbolRenderingMode(.palette)
                                .foregroundStyle(.white, Color.accentColor)
                                .padding(6)
                        }
                    }
                    .overlay(alignment: .bottom) {
                        if let progress = item.progress {
                            ProgressView(value: progress).progressViewStyle(.linear).frame(height: 3)
                        }
                    }
                    .clipShape(RoundedRectangle(cornerRadius: coverCorner))
                Text(item.kind == .episode ? item.grandparentTitle ?? item.title : item.title)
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
    }

    private var under: String? {
        if item.kind == .episode {
            return [item.seasonEpisode, item.title].compactMap { $0 }.joined(separator: " · ")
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
    let action: (Item) -> Void

    var body: some View {
        if let items {
            if !items.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    Heading(title)
                    ScrollView(.horizontal, showsIndicators: false) {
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
            SkeletonRow(title: title, cardWidth: cardWidth)
        }
    }
}

/// The heading over a part of a page.
struct Heading: View {
    let title: String

    init(_ title: String) {
        self.title = title
    }

    var body: some View {
        Text(title)
            .font(.headline)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16)
            .padding(.top, 20)
            .padding(.bottom, 10)
    }
}

/// An item as a line of a list: an episode of a season, a track of an
/// album. `numbered` shows its number in place of its picture. Put a menu
/// behind it with `.contextMenu` or as `trailing`.
struct ItemLine<Trailing: View>: View {
    let item: Item
    let numbered: Bool
    let action: () -> Void
    let trailing: Trailing

    init(item: Item, numbered: Bool, action: @escaping () -> Void, @ViewBuilder trailing: () -> Trailing) {
        self.item = item
        self.numbered = numbered
        self.action = action
        self.trailing = trailing()
    }

    var body: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 0) {
                    if numbered {
                        Text(item.index.map(String.init) ?? "")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .frame(width: 32, alignment: .leading)
                    } else {
                        Cover(item: item, still: true)
                            .aspectRatio(item.kind == .episode ? 16.0 / 9.0 : item.coverRatio, contentMode: .fit)
                            .frame(height: 56)
                            .clipShape(RoundedRectangle(cornerRadius: coverCorner))
                            .padding(.trailing, 12)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).lineLimit(1)
                        if let under {
                            Text(under).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                        if let progress = item.progress {
                            ProgressView(value: progress).progressViewStyle(.linear).padding(.top, 2)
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
    }

    private var title: String {
        if item.kind == .episode, let index = item.index {
            return "\(index). \(item.title)"
        }
        return item.title
    }

    private var under: String? {
        switch item.kind {
        case .episode: return item.durationMs.map { minutes(Int64($0)) }
        case .track: return numbered ? nil : item.subtitle
        default: return item.subtitle
        }
    }
}

extension ItemLine where Trailing == EmptyView {
    init(item: Item, numbered: Bool, action: @escaping () -> Void) {
        self.init(item: item, numbered: numbered, action: action) { EmptyView() }
    }
}
