import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// The line of the queue that is being dragged to another place, and how
/// far from its own.
final class QueueDrag: ObservableObject {
    @Published var index: Int?
    @Published var offset: CGFloat = 0
}

/// How high a line of the queue is: all the same, so that a drag can be
/// counted in lines.
let queueLine: CGFloat = 60

/// One line of the queue: to jump to, to take out, and to put in another
/// place by dragging its handle, within `among`. Without `among` it stays
/// where it is.
struct QueueLine: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    let index: Int
    let plays: Bool
    @ObservedObject var drag: QueueDrag
    let among: ClosedRange<Int>?

    var body: some View {
        let lifted = drag.index == index
        HStack(spacing: 0) {
            Button {
                model.act { try await bridge.playIndex(index: UInt32(index)) }
            } label: {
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
            if !plays {
                Button {
                    model.act { try await bridge.removeQueued(index: UInt32(index)) }
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(L("remove_from_queue"))
            } else {
                Spacer().frame(width: 44)
            }
            if let among {
                Image(systemName: "line.3.horizontal")
                    .foregroundStyle(.secondary)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
                    .accessibilityLabel(L("move"))
                    // Measured on the screen: the line itself moves with the finger.
                    .gesture(
                        DragGesture(minimumDistance: 0, coordinateSpace: .global)
                            .onChanged { moved in
                                drag.index = index
                                drag.offset = moved.translation.height
                            }
                            .onEnded { moved in
                                let by = Int((moved.translation.height / queueLine).rounded())
                                let to = min(max(index + by, among.lowerBound), among.upperBound)
                                if to != index {
                                    model.act {
                                        try await bridge.moveQueued(from: UInt32(index), to: UInt32(to))
                                    }
                                }
                                drag.index = nil
                                drag.offset = 0
                            }
                    )
            }
        }
        .padding(.leading, 16)
        .padding(.trailing, 4)
        .frame(height: queueLine)
        .background(lifted ? Color(.tertiarySystemFill) : Color.clear)
        .offset(y: lifted ? drag.offset : 0)
        .zIndex(lifted ? 1 : 0)
    }
}

/// After how many minutes, or items, the timer offers to pause.
let sleepMinutes = [15, 30, 45, 60, 90]
let sleepItems = [1, 2, 3, 5]

/// After how long playback is to pause by itself. What a sheet shows:
/// `.sheet(isPresented:) { SleepDialog(onClose: …) }`.
struct SleepDialog: View {
    @EnvironmentObject private var model: AppModel
    let onClose: () -> Void

    var body: some View {
        NavigationStack {
            List {
                if model.sleeps {
                    SwiftUI.Section {
                        if let at = model.sleepAt {
                            // What is left, counted down while it shows.
                            TimelineView(.periodic(from: .now, by: 1)) { now in
                                let left = max(0, at.timeIntervalSince(now.date))
                                Text(L("sleep_left", clock(Int64(left * 1000)))).foregroundStyle(.tint)
                            }
                        }
                        if let counted = model.sleepItems {
                            Text(LP("sleep_items_left", counted)).foregroundStyle(.tint)
                        }
                    }
                }
                SwiftUI.Section {
                    Choice(title: L("sleep_off"), selected: !model.sleeps) { model.sleepIn(minutes: nil) }
                }
                SwiftUI.Section {
                    ForEach(sleepMinutes, id: \.self) { minutes in
                        Choice(title: L("sleep_minutes", minutes), selected: false) {
                            model.sleepIn(minutes: minutes)
                            onClose()
                        }
                    }
                }
                SwiftUI.Section {
                    ForEach(sleepItems, id: \.self) { items in
                        Choice(title: LP("sleep_after_items", items), selected: false) {
                            model.sleepAfter(items: items)
                            onClose()
                        }
                    }
                }
            }
            .navigationTitle(L("sleep_timer"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("close"), action: onClose)
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}

/// One of the things to choose between, as a line of a list: the one that
/// is chosen has a mark behind it.
struct Choice: View {
    let title: String
    let selected: Bool
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack {
                Text(title).foregroundStyle(Color.primary)
                Spacer(minLength: 8)
                if selected {
                    Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(.tint)
                }
            }
            .contentShape(Rectangle())
        }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// The speeds to play at.
let speeds = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0]

/// A speed as it is written: 1.5×.
func speedName(_ speed: Double) -> String {
    var text = String(speed)
    if text.hasSuffix(".0") {
        text.removeLast(2)
    }
    return text + "×"
}

/// The sheets subtitles are cut out of, by their address.
private let sheets: NSCache<NSString, PlatformImage> = {
    let cache = NSCache<NSString, PlatformImage>()
    cache.countLimit = 6
    return cache
}()

private func fetchedSheet(_ address: String) async -> PlatformImage? {
    if let known = sheets.object(forKey: address as NSString) {
        return known
    }
    guard let url = URL(string: address),
          let (data, _) = try? await URLSession.shared.data(from: url),
          let image = PlatformImage(data: data) else {
        return nil
    }
    sheets.setObject(image, forKey: address as NSString)
    return image
}

/// The subtitles that are pictures, over the video: each cut out of its
/// sheet and put where it is on the frame, which is fitted in the screen
/// like the video is, or with `fill` covers it like the video does.
struct SubtitleOverlay: View {
    let subtitles: SubtitlePictures?
    var fill = false

    @State private var loaded: [String: PlatformImage] = [:]

    var body: some View {
        let pictures = subtitles?.pictures ?? []
        let addresses = Array(Set(pictures.map(\.sheetUrl))).sorted()
        Canvas { context, size in
            guard let subtitles, subtitles.canvasWidth > 0, subtitles.canvasHeight > 0 else { return }
            // The video keeps its shape within the screen.
            let frame = CGSize(width: CGFloat(subtitles.canvasWidth), height: CGFloat(subtitles.canvasHeight))
            let aspect = subtitles.aspect > 0 ? CGFloat(subtitles.aspect) : frame.width / frame.height
            let fitted = min(size.width, size.height * aspect)
            let covering = max(size.width, size.height * aspect)
            let width = fill ? covering : fitted
            let height = width / aspect
            let left = (size.width - width) / 2
            let top = (size.height - height) / 2
            let scaleX = width / frame.width
            let scaleY = height / frame.height
            for picture in pictures {
                let from = CGRect(
                    x: CGFloat(picture.sheetX).rounded(), y: CGFloat(picture.sheetY).rounded(),
                    width: CGFloat(picture.width).rounded(), height: CGFloat(picture.height).rounded()
                )
                guard let whole = loaded[picture.sheetUrl]?.cgImage, let cut = whole.cropping(to: from) else {
                    continue
                }
                let to = CGRect(
                    x: left + CGFloat(picture.x) * scaleX, y: top + CGFloat(picture.y) * scaleY,
                    width: CGFloat(picture.width) * scaleX, height: CGFloat(picture.height) * scaleY
                )
                context.draw(Image(decorative: cut, scale: 1), in: to)
            }
        }
        .allowsHitTesting(false)
        .task(id: addresses) {
            var found: [String: PlatformImage] = [:]
            for address in addresses {
                if let image = await fetchedSheet(address) {
                    found[address] = image
                }
            }
            if !Task.isCancelled {
                loaded = found
            }
        }
    }
}
