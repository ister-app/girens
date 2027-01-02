import SwiftUI

#if os(macOS)
/// A page that scrolls. A Mac has a bar beside it to drag.
struct HandledScroll<Content: View>: View {
    var label: ((_ part: CGFloat, _ room: CGSize) -> String?)?
    @ViewBuilder let content: () -> Content

    var body: some View {
        ScrollView(content: content)
    }
}
#else
import UIKit

private let handleHeight: CGFloat = 52

/// A page that scrolls, with a handle at its side when it is long, to drag
/// to any part of it at once. The handle shows while the page moves and for
/// a moment after that. While it is held, `label` tells what is at the top:
/// it is given the part of the page that has gone by, from 0 to 1, and the
/// room there is.
struct HandledScroll<Content: View>: View {
    var label: ((_ part: CGFloat, _ room: CGSize) -> String?)?
    @ViewBuilder let content: () -> Content

    /// Not observed here: only the handle is painted again while the page moves.
    @State private var reach = ScrollReach()

    var body: some View {
        ScrollView {
            VStack(spacing: 0, content: content)
                .background(ScrollMark(reach: reach))
        }
        .overlay { ScrollHandle(reach: reach, label: label) }
    }
}

/// How far a page is scrolled, and the way to scroll it elsewhere.
@MainActor
private final class ScrollReach: ObservableObject {
    /// The part of the page that has gone by, from 0 to 1.
    @Published private(set) var part: CGFloat = 0
    /// Whether the handle shows.
    @Published private(set) var shown = false
    /// Whether a finger has the handle.
    private(set) var held = false

    private weak var scroll: UIScrollView?
    private var watch: NSKeyValueObservation?
    private var hiding: Task<Void, Never>?
    private var told = false

    func follow(_ scroll: UIScrollView) {
        guard self.scroll !== scroll else { return }
        self.scroll = scroll
        watch = scroll.observe(\.contentOffset) { [weak self] _, _ in
            // The page can move while it is being laid out: what shows
            // may only change after that.
            DispatchQueue.main.async { self?.moved() }
        }
    }

    private var range: CGFloat {
        guard let scroll else { return 0 }
        let inset = scroll.adjustedContentInset
        return scroll.contentSize.height + inset.top + inset.bottom - scroll.bounds.height
    }

    /// Not for a page that a few swipes go through.
    private var long: Bool {
        guard let scroll, scroll.bounds.height > 0 else { return false }
        return scroll.contentSize.height > scroll.bounds.height * 4
    }

    private func moved() {
        guard let scroll, !held else { return }
        let long = long
        // The thin bar of the system would lie under the handle.
        if scroll.showsVerticalScrollIndicator == long {
            scroll.showsVerticalScrollIndicator = !long
        }
        guard long else {
            if shown { shown = false }
            return
        }
        let now = min(max((scroll.contentOffset.y + scroll.adjustedContentInset.top) / range, 0), 1)
        if now != part { part = now }
        if scroll.isTracking || scroll.isDecelerating { show() }
    }

    private func show() {
        if !shown { shown = true }
        hiding?.cancel()
        hiding = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 1_500_000_000)
            if !Task.isCancelled { self?.shown = false }
        }
    }

    func hold() {
        held = true
        hiding?.cancel()
    }

    func letGo() {
        guard held else { return }
        held = false
        show()
    }

    func go(to part: CGFloat) {
        self.part = min(max(part, 0), 1)
        guard let scroll, range > 0 else { return }
        scroll.setContentOffset(
            CGPoint(x: scroll.contentOffset.x, y: self.part * range - scroll.adjustedContentInset.top),
            animated: false
        )
    }
}

/// Finds the scroll view of the system it lies in.
private struct ScrollMark: UIViewRepresentable {
    let reach: ScrollReach

    final class Mark: UIView {
        var reach: ScrollReach?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            var above = superview
            while let view = above {
                if let scroll = view as? UIScrollView {
                    reach?.follow(scroll)
                    return
                }
                above = view.superview
            }
        }
    }

    func makeUIView(context: Context) -> Mark {
        let mark = Mark()
        mark.reach = reach
        mark.isUserInteractionEnabled = false
        return mark
    }

    func updateUIView(_ mark: Mark, context: Context) {}
}

private struct ScrollHandle: View {
    @ObservedObject var reach: ScrollReach
    let label: ((_ part: CGFloat, _ room: CGSize) -> String?)?

    /// Goes back to `false` by itself, also when the system ends the drag.
    @GestureState private var held = false
    /// Where the handle was when it was taken.
    @State private var from: CGFloat?

    var body: some View {
        GeometryReader { room in
            let free = max(room.size.height - handleHeight - 8, 1)
            HStack(spacing: 12) {
                if held, let text = label?(reach.part, room.size) {
                    Text(text)
                        .font(.subheadline.weight(.semibold))
                        .lineLimit(1)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8)
                        .background(.regularMaterial, in: Capsule())
                        .shadow(color: .black.opacity(0.2), radius: 4, y: 1)
                }
                grip
                    .frame(width: 44, height: handleHeight, alignment: .trailing)
                    .contentShape(Rectangle())
                    .gesture(drag(free))
            }
            .frame(width: room.size.width, height: handleHeight, alignment: .trailing)
            .offset(y: 4 + reach.part * free)
        }
        .opacity(reach.shown ? 1 : 0)
        .animation(.easeOut(duration: 0.2), value: reach.shown)
        .allowsHitTesting(reach.shown)
        .onChange(of: held) { _, held in
            if !held {
                from = nil
                reach.letGo()
            }
        }
        // Who has the screen read out goes through the page itself.
        .accessibilityHidden(true)
    }

    private var grip: some View {
        VStack(spacing: 6) {
            Image(systemName: "chevron.up")
            Image(systemName: "chevron.down")
        }
        .font(.caption.weight(.bold))
        .foregroundStyle(held ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
        .frame(width: 28, height: handleHeight)
        .background(.regularMaterial, in: UnevenRoundedRectangle(topLeadingRadius: 14, bottomLeadingRadius: 14))
        .shadow(color: .black.opacity(0.25), radius: 3, y: 1)
    }

    private func drag(_ free: CGFloat) -> some Gesture {
        // Measured on the screen: the handle itself moves along.
        DragGesture(minimumDistance: 0, coordinateSpace: .global)
            .updating($held) { _, held, _ in held = true }
            .onChanged { drag in
                let start = from ?? reach.part
                if from == nil {
                    from = start
                    reach.hold()
                }
                // Taking it alone does not move the page.
                if drag.translation.height != 0 || reach.part != start {
                    reach.go(to: start + drag.translation.height / free)
                }
            }
    }
}
#endif
