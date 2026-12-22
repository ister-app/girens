import SwiftUI

/// What to go on with after the queue ran out, and what to call it.
private struct Suggested {
    var title: String
    var items: [Item]
}

/// How many suggestions there are at most.
private let most = 12

@MainActor
private func suggestionsAfter(_ last: Item) async -> Suggested? {
    let podcast = last.id.hasPrefix("podcastepisode-") ? last.parentId : nil
    let artist = last.kind == .track && podcast == nil ? last.grandparentId : nil
    do {
        let found: Suggested
        if let podcast {
            // The episodes of the podcast that were not heard yet.
            found = Suggested(
                title: L("next_unplayed_episode"),
                items: try await bridge.children(id: podcast).filter { !$0.watched && $0.id != last.id }
            )
        } else if let artist {
            // The other albums of who made the one that ended.
            found = Suggested(
                title: L("more_from", last.grandparentTitle ?? ""),
                items: try await bridge.children(id: artist).filter { $0.id != last.parentId }
            )
        } else {
            found = Suggested(
                title: L("you_might_also_like"),
                items: try await bridge.related(id: last.id, size: UInt32(most))
            )
        }
        return found.items.isEmpty ? nil : found
    } catch {
        return nil
    }
}

/// Where the small player was, once the queue ran out: what could play
/// next. More of the artist after an album, the episodes not heard yet
/// after a podcast, and else what the server finds alike. Shows nothing
/// when there is nothing to suggest.
struct QueueEnded: View {
    @EnvironmentObject private var model: AppModel
    let last: Item

    @State private var suggested: Suggested?

    var body: some View {
        ZStack {
            if let suggested {
                bar(suggested)
            }
        }
        .task(id: last.id) {
            suggested = nil
            let found = await suggestionsAfter(last)
            if Task.isCancelled { return }
            suggested = found
            if found == nil, model.ended?.id == last.id {
                model.ended = nil
            }
        }
    }

    private func bar(_ shown: Suggested) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(L("queue_ended")).font(.caption2).foregroundStyle(.secondary)
                    Text(shown.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                }
                Spacer(minLength: 0)
                Button {
                    model.ended = nil
                } label: {
                    Label(L("close"), systemImage: "xmark")
                        .labelStyle(.iconOnly)
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 36, height: 36)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            .padding(.leading, 16)
            .padding(.trailing, 6)
            .padding(.top, 4)
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: 12) {
                    ForEach(shown.items.prefix(most), id: \.id) { item in
                        Button {
                            model.ended = nil
                            model.play(item)
                        } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                Cover(item: item)
                                    .frame(width: 80, height: 80)
                                    .clipShape(RoundedRectangle(cornerRadius: coverCorner))
                                Text(item.title).font(.caption).lineLimit(1)
                            }
                            .frame(width: 80, alignment: .leading)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 10)
            }
        }
        .background(.bar)
        .overlay(alignment: .top) { Divider() }
    }
}
