import SwiftUI

extension AppModel {
    /// Whether the server keeps the times `item` was played, to show and to take back.
    func keepsHistory(item: Item) -> Bool {
        account?.kind == .ister && bridge.hasPlayHistory(id: item.id)
    }
}

/// The times the user played an item, newest first, each to take back; of
/// an album or an artist the times any of its tracks was played. A single
/// item can be marked as played just now.
struct HistorySheet: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    @State private var plays: [Play]?
    /// Counts up to ask again, after a change.
    @State private var version = 0

    private static let format: DateFormatter = {
        let format = DateFormatter()
        format.dateStyle = .medium
        format.timeStyle = .short
        return format
    }()

    /// There is no playing an album or an artist "just now": that is its tracks.
    private var single: Bool {
        item.kind != .album && item.kind != .artist || item.isBook
    }

    var body: some View {
        NavigationStack {
            List {
                SwiftUI.Section {
                    if single && !item.isBook {
                        Button {
                            let id = item.id
                            model.act {
                                try await bridge.markWatched(id: id)
                                version += 1
                                model.changed()
                            }
                        } label: {
                            Label(L("played_now"), systemImage: "checkmark.circle")
                        }
                    }
                } header: {
                    Text(item.title).lineLimit(1)
                }
                SwiftUI.Section {
                    if let plays {
                        if plays.isEmpty {
                            Text(L("never_played")).foregroundStyle(.secondary)
                        } else {
                            ForEach(plays, id: \.id) { play in
                                line(play)
                            }
                        }
                    } else {
                        ProgressView().frame(maxWidth: .infinity).padding(.vertical, 24)
                    }
                }
            }
            .navigationTitle(L("play_history"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("close")) { model.showsHistory = nil }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .task(id: version) {
            plays = (try? await bridge.playHistory(id: item.id)) ?? []
        }
    }

    private func when(_ play: Play) -> String? {
        play.at.map { Self.format.string(from: Date(timeIntervalSince1970: TimeInterval($0))) }
    }

    private func forget(_ play: Play) {
        model.act {
            try await bridge.deletePlay(play: play.id)
            version += 1
            model.changed()
        }
    }

    private func line(_ play: Play) -> some View {
        let what = play.track ?? play.chapter.map { L("chapter_number", Int($0) + 1) }
        let parts: [String?] = [
            play.album,
            what != nil ? when(play) : nil,
            play.finished ? nil : L("not_finished"),
        ]
        let about = parts.compactMap { $0 }.joined(separator: " · ")
        return HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(what ?? when(play) ?? "").lineLimit(1)
                if !about.isEmpty {
                    Text(about).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 8)
            Button {
                forget(play)
            } label: {
                Image(systemName: "trash")
            }
            .buttonStyle(.borderless)
            .accessibilityLabel(L("forget_play"))
        }
        .swipeActions(edge: .trailing) {
            Button(role: .destructive) {
                forget(play)
            } label: {
                Label(L("forget_play"), systemImage: "trash")
            }
        }
    }
}
