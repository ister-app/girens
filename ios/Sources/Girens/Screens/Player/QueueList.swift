import SwiftUI

/// How high a line of the queue is.
let queueLine: CGFloat = 60

/// A line of the queue as the list shows it. It has a name of its own,
/// which it keeps when it moves, so that the list sees one line going to
/// another place and not two lines changing what they hold; the same item
/// can be in a queue twice.
private struct QueuedLine: Identifiable {
    let id = UUID()
    var item: Item
}

/// Which lines of the queue a list shows.
enum QueuePart {
    /// What played, the last of it first.
    case before
    /// What plays next.
    case ahead
    /// All of it, with what plays marked.
    case all
}

/// The lines of the queue, in a list of the system: a line plays at a
/// touch, is slid aside to take it out, and is held and dragged to another
/// place in its list, the lines it passes making room. What plays is moved
/// where all of the queue shows: it goes on playing. A change
/// shows at once; the player follows, and what it then tells is what shows.
struct QueueRows: View {
    @EnvironmentObject private var model: AppModel
    let part: QueuePart
    /// Called when a line was taken out, to offer to put it back.
    var onRemoved: () -> Void = {}

    @State private var lines: [QueuedLine] = []
    /// Which of the lines plays, as it shows here.
    @State private var current = 0

    private struct Shown: Identifiable {
        let line: QueuedLine
        let index: Int
        var id: UUID { line.id }
    }

    private var shown: [Shown] {
        let all = lines.enumerated().map { Shown(line: $1, index: $0) }
        switch part {
        case .before: return all.prefix(current).reversed()
        case .ahead: return Array(all.dropFirst(current + 1))
        case .all: return all
        }
    }

    /// The places a line that shows here can go to.
    private var places: Range<Int> {
        switch part {
        case .before: return 0..<min(current, lines.count)
        case .ahead: return min(current + 1, lines.count)..<lines.count
        case .all: return 0..<lines.count
        }
    }

    var body: some View {
        let queue = model.player?.queue ?? []
        let editable = model.player?.queueEditable == true
        let places = self.places
        // What played shows the last of it first: up is further in the queue.
        let up = part == .before ? 1 : -1
        ScrollViewReader { reader in
            List {
                ForEach(shown) { shown in
                    let index = shown.index
                    let changes = editable && index != current
                    QueueLine(
                        item: shown.line.item,
                        plays: part == .all && index == current,
                        play: { model.act { try await bridge.playIndex(index: UInt32(index)) } },
                        remove: changes ? { remove(index) } : nil
                    )
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                    .moveDisabled(!editable)
                    .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                        if changes {
                            Button(role: .destructive) {
                                remove(index)
                            } label: {
                                Label(L("remove_from_queue"), systemImage: "trash")
                            }
                        }
                    }
                    .contextMenu {
                        if editable && places.contains(index + up) {
                            Button {
                                move(index, to: index + up)
                            } label: {
                                Label(L("move_up"), systemImage: "arrow.up")
                            }
                        }
                        if editable && places.contains(index - up) {
                            Button {
                                move(index, to: index - up)
                            } label: {
                                Label(L("move_down"), systemImage: "arrow.down")
                            }
                        }
                        if changes {
                            Button(role: .destructive) {
                                remove(index)
                            } label: {
                                Label(L("remove_from_queue"), systemImage: "trash")
                            }
                        }
                    }
                }
                .onMove { from, to in dropped(from, to) }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .environment(\.defaultMinListRowHeight, queueLine)
            .onAppear {
                take(queue)
                // A list of all of it starts at what plays.
                if part == .all, lines.indices.contains(current) {
                    reader.scrollTo(lines[current].id, anchor: .center)
                }
            }
            .onChange(of: queue) { _, queue in take(queue) }
            .onChange(of: model.player?.queueIndex) { _, _ in take(queue) }
        }
    }

    /// Takes over what the player tells. The lines keep their names where
    /// the queue is as it shows here already, which it is after a change
    /// that was made here.
    private func take(_ queue: [Item]) {
        let playing = min(max(Int(model.player?.queueIndex ?? 0), 0), max(queue.count - 1, 0))
        if lines.map(\.item.id) == queue.map(\.id) {
            for index in queue.indices { lines[index].item = queue[index] }
        } else {
            lines = queue.map { QueuedLine(item: $0) }
        }
        current = playing
    }

    /// A line was let go of in the list: `to` counts in the lines that show.
    private func dropped(_ from: IndexSet, _ to: Int) {
        let lines = shown
        // It lands in front of the line at `to`, and is itself gone from above it.
        let place = to > (from.first ?? 0) ? to - 1 : to
        guard let first = from.first, lines.indices.contains(first), lines.indices.contains(place) else { return }
        move(lines[first].index, to: lines[place].index)
    }

    /// Puts the line at `from` where the one at `to` is.
    private func move(_ from: Int, to: Int) {
        guard places.contains(from), places.contains(to), to != from else { return }
        lines.move(fromOffsets: IndexSet(integer: from), toOffset: to > from ? to + 1 : to)
        // What plays keeps being what plays, wherever it comes.
        if from == current {
            current = to
        } else if from < current && to >= current {
            current -= 1
        } else if from > current && to <= current {
            current += 1
        }
        model.act { try await bridge.moveQueued(from: UInt32(from), to: UInt32(to)) }
    }

    private func remove(_ index: Int) {
        guard lines.indices.contains(index), index != current else { return }
        withAnimation {
            _ = lines.remove(at: index)
            if index < current { current -= 1 }
        }
        model.act { try await bridge.removeQueued(index: UInt32(index)) }
        onRemoved()
    }
}

/// One line of the queue: its cover, what it is and how long. With a
/// mouse on it, it shows a cross to take it out with.
private struct QueueLine: View {
    let item: Item
    let plays: Bool
    let play: () -> Void
    let remove: (() -> Void)?
    #if os(macOS)
    @State private var pointed = false
    #endif

    var body: some View {
        HStack(spacing: 0) {
            Button(action: play) {
                HStack(spacing: 0) {
                    Cover(item: item)
                        .frame(width: 44, height: 44)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.title)
                            .fontWeight(plays ? .bold : .regular)
                            .foregroundStyle(plays ? AnyShapeStyle(girensYellow) : AnyShapeStyle(.primary))
                            .lineLimit(1)
                        if let under = item.subtitle {
                            Text(under).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                    .padding(.leading, 12)
                    Spacer(minLength: 0)
                    if let duration = item.durationMs {
                        Text(clock(Int64(duration)))
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .padding(.leading, 12)
                    }
                }
                .frame(height: queueLine)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            #if os(macOS)
            if let remove {
                Button(action: remove) {
                    Image(systemName: "xmark")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 36, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .opacity(pointed ? 1 : 0)
                .accessibilityLabel(L("remove_from_queue"))
            } else {
                Spacer().frame(width: 36)
            }
            #endif
        }
        .padding(.leading, 16)
        .padding(.trailing, 12)
        .frame(height: queueLine)
        #if os(macOS)
        .onHover { pointed = $0 }
        #endif
    }
}

#if os(iOS)
/// The queue in a sheet over the player: what played and what plays next,
/// each in a list of its own. What was taken out can be put back for a
/// moment.
struct QueueSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    /// Which of the two lists shows: what played, or what plays next.
    @State private var before = false
    /// Counts what was taken out, and whether putting the last back is on offer.
    @State private var removals = 0
    @State private var undoes = false

    var body: some View {
        let queue = model.player?.queue ?? []
        let current = min(max(Int(model.player?.queueIndex ?? 0), 0), max(queue.count - 1, 0))
        let empty = before ? current == 0 : current + 1 >= queue.count
        NavigationStack {
            QueueRows(part: before ? .before : .ahead) {
                removals += 1
                withAnimation { undoes = true }
            }
            // Each list with lines of its own: the other one is not this one changed.
            .id(before)
            .overlay {
                if empty {
                    Text(L(before ? "no_previous" : "no_up_next")).foregroundStyle(.secondary)
                }
            }
            .safeAreaInset(edge: .bottom) {
                if undoes {
                    HStack {
                        Text(L("removed_from_queue")).lineLimit(1)
                        Spacer()
                        Button(L("undo")) {
                            withAnimation { undoes = false }
                            model.act { try await bridge.restoreQueued() }
                        }
                        .fontWeight(.semibold)
                    }
                    .padding(.horizontal, 16)
                    .frame(height: 48)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
                    .padding(.horizontal, 16)
                    .padding(.bottom, 8)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .task(id: removals) {
                guard removals > 0 else { return }
                try? await Task.sleep(nanoseconds: 5_000_000_000)
                if !Task.isCancelled { withAnimation { undoes = false } }
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    Picker(L("queue"), selection: $before) {
                        Text(L("back_to")).tag(true)
                        Text(L("up_next")).tag(false)
                    }
                    .pickerStyle(.segmented)
                    .frame(maxWidth: 280)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("close")) { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
#endif

#if os(macOS)
/// The whole queue down the side of the player, with what plays marked:
/// a click plays a line, a line is dragged to another place, also the one
/// that plays, and a line is taken out by its cross, by a swipe, or from its
/// menu.
struct QueuePanel: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(L("queue"))
                .font(.title2.weight(.semibold))
                .padding(.horizontal, 16)
                .padding(.top, 40)
                .padding(.bottom, 10)
            QueueRows(part: .all)
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Color.black.opacity(0.45))
        .overlay(alignment: .leading) { Divider() }
    }
}
#endif
