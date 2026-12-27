import AVKit
import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// The view the system draws the video in.
#if os(iOS)
final class VideoView: UIView {
    override class var layerClass: AnyClass { AVPlayerLayer.self }

    var video: AVPlayerLayer { layer as! AVPlayerLayer }
}
#else
final class VideoView: NSView {
    let video = AVPlayerLayer()

    override init(frame: NSRect) {
        super.init(frame: frame)
        video.backgroundColor = NSColor.black.cgColor
        layer = video
        wantsLayer = true
    }

    required init?(coder: NSCoder) { fatalError("not made from a file") }
}
#endif

/// The video in a small window of its own, over whatever else is on screen.
@MainActor
final class PictureInPicture: ObservableObject {
    private var controller: AVPictureInPictureController?

    /// Whether this device can show it.
    var possible: Bool { AVPictureInPictureController.isPictureInPictureSupported() }

    /// Has the small window show what `layer` shows.
    func attach(_ layer: AVPlayerLayer) {
        guard possible else { return }
        controller = AVPictureInPictureController(playerLayer: layer)
        // Also when the app is left while the video plays.
        #if os(iOS)
        controller?.canStartPictureInPictureAutomaticallyFromInline = true
        #endif
    }

    /// To the small window, or back from it.
    func toggle() {
        guard let controller else { return }
        if controller.isPictureInPictureActive {
            controller.stopPictureInPicture()
        } else {
            controller.startPictureInPicture()
        }
    }
}

/// Where the video is drawn: the whole of it within the frame, or with
/// `fill` cut so that it covers the frame.
struct VideoSurface {
    var fill = false
    var pictureInPicture: PictureInPicture?

    @MainActor
    private func made() -> VideoView {
        let view = VideoView()
        view.video.player = PlayerEngine.shared.player
        view.video.videoGravity = fill ? .resizeAspectFill : .resizeAspect
        pictureInPicture?.attach(view.video)
        return view
    }

    private func changed(_ view: VideoView) {
        view.video.videoGravity = fill ? .resizeAspectFill : .resizeAspect
    }
}

#if os(iOS)
extension VideoSurface: UIViewRepresentable {
    func makeUIView(context: Context) -> VideoView {
        let view = made()
        view.backgroundColor = .black
        return view
    }

    func updateUIView(_ view: VideoView, context: Context) { changed(view) }
}
#else
extension VideoSurface: NSViewRepresentable {
    func makeNSView(context: Context) -> VideoView { made() }

    func updateNSView(_ view: VideoView, context: Context) { changed(view) }
}
#endif

/// The slider with the position, which follows the finger while it drags:
/// playback goes to where the finger lets go, not to every place it passes.
/// `left` is where the finger is or left the slider, until the player tells
/// where it is.
struct PositionSlider: View {
    @EnvironmentObject private var model: AppModel
    let playing: Playing
    @Binding var left: Double?
    var onDragging: (Bool) -> Void = { _ in }

    @State private var dragging = false
    /// Goes to where the slider was left, a moment after it last moved.
    @State private var going: Task<Void, Never>?
    /// How wide the slider is, to tell where on it a finger tapped.
    @State private var width: CGFloat = 0

    var body: some View {
        let duration = Double(max(1, playing.item.durationMs ?? 0))
        let position = left ?? min(max(0, Double(playing.positionMs)), duration)
        Slider(
            value: Binding(get: { position }, set: {
                left = $0
                go()
            }),
            in: 0...duration
        ) { editing in
            dragging = editing
            onDragging(editing)
            if !editing {
                go(at: .zero)
            }
        }
        .background {
            GeometryReader { space in
                Color.clear
                    .onAppear { width = space.size.width }
                    .onChange(of: space.size.width) { _, new in width = new }
            }
        }
        // A tap on the slider goes there: the slider itself only follows a drag.
        .simultaneousGesture(SpatialTapGesture().onEnded { tap in
            guard width > 0 else { return }
            left = min(max(0, tap.location.x / width), 1) * duration
            go(at: .zero)
        })
        .onChange(of: playing.positionMs) { _, _ in
            if !dragging, going == nil {
                left = nil
            }
        }
    }

    /// Has playback go to where the slider stands once it rests there. The
    /// slider is not relied on to tell that the finger let go: when it does
    /// not, playback would never follow it.
    private func go(at wait: Duration = .milliseconds(300)) {
        going?.cancel()
        going = Task {
            try? await Task.sleep(for: wait)
            guard !Task.isCancelled else { return }
            if let target = left {
                try? await bridge.seekTo(positionMs: UInt64(max(0, target)))
            }
            // Until the player tells where it is now.
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            going = nil
            dragging = false
        }
    }
}

/// The player over the whole screen: the video with its controls, or the
/// cover of what sounds.
struct PlayerScreen: View {
    @EnvironmentObject private var model: AppModel
    let playing: Playing

    var body: some View {
        let video = playing.video || (playing.loading && playing.item.isVideo)
        Group {
            // A Chromecast shows the picture: here is its cover and what to steer it with.
            if video && model.receiver == nil {
                VideoPlayerView(playing: playing)
            } else {
                SoundPlayer(playing: playing)
            }
        }
        // The pages show behind what sounds while it is dragged away.
        .presentationBackground(video && model.receiver == nil ? Color.black : Color.clear)
        .modifier(AsksResume(active: true))
        #if os(macOS)
        .modifier(PlayerKeys())
        #endif
        // The screen stays on while a video shows.
        .onAppear { Awake.keep(video) }
        .onChange(of: video) { _, video in Awake.keep(video) }
        .onDisappear { Awake.keep(false) }
    }
}

/// The player of what only sounds: its cover before a blur of itself, what
/// it is, the stars to rate it with and the buttons. What played before and
/// what plays next come up as a sheet. It is dragged away downwards by its
/// cover.
private struct SoundPlayer: View {
    @EnvironmentObject private var model: AppModel
    let playing: Playing

    @State private var sleeps = false
    @State private var queue = queueAtStart
    @State private var left: Double?
    /// How far down the finger has dragged the player.
    @State private var down: CGFloat = 0

    private var item: Item { playing.item }

    var body: some View {
        HStack(spacing: 0) {
        GeometryReader { space in
            let wide = space.size.width > space.size.height
            Group {
                if wide {
                    HStack(spacing: 0) {
                        VStack(spacing: 0) {
                            #if os(iOS)
                            top
                            cover.padding(.horizontal, 40).padding(.bottom, 32)
                            #else
                            // The button to close is in the corner of the window.
                            Spacer(minLength: 0)
                            cover.padding(.horizontal, 40).padding(.vertical, 56)
                            Spacer(minLength: 0)
                            #endif
                        }
                        .frame(width: space.size.width * 0.45)
                        .contentShape(Rectangle())
                        .gesture(pull(space.size.height))
                        VStack(spacing: 0) {
                            Spacer(minLength: 0)
                            controls.padding(.horizontal, 32)
                            Spacer(minLength: 0)
                            bar
                        }
                        .frame(maxWidth: 560)
                        .frame(maxWidth: .infinity)
                    }
                } else {
                    VStack(spacing: 0) {
                        VStack(spacing: 0) {
                            #if os(iOS)
                            top
                            #else
                            Color.clear.frame(height: 56)
                            #endif
                            Spacer(minLength: 8)
                            cover.frame(maxWidth: 380).padding(.horizontal, 32)
                            Spacer(minLength: 8)
                        }
                        .contentShape(Rectangle())
                        .gesture(pull(space.size.height))
                        controls.padding(.horizontal, 24)
                        bar.padding(.top, 12)
                    }
                }
            }
            .frame(width: space.size.width, height: space.size.height)
            #if os(macOS)
            // Under the buttons of the window, where a Mac has what closes.
            .overlay(alignment: .topLeading) { top.padding(.top, 26) }
            #endif
        }
        #if os(macOS)
        // Beside the player, as long as it is asked for: a Mac has the room.
        if queue {
            QueuePanel().frame(width: 360).transition(.move(edge: .trailing))
        }
        #endif
        }
        .animation(.easeInOut(duration: 0.2), value: queue)
        .foregroundStyle(.white)
        .tint(.white)
        .background {
            ZStack {
                Color.black
                Cover(item: item).blur(radius: 60)
                Color.black.opacity(0.6)
            }
            .clipped()
            .ignoresSafeArea()
        }
        .environment(\.colorScheme, .dark)
        .offset(y: down)
        .sizedSheet(isPresented: $sleeps) {
            SleepDialog(onClose: { sleeps = false }).environmentObject(model)
        }
        #if os(iOS)
        .sizedSheet(isPresented: $queue) {
            QueueSheet().environmentObject(model)
        }
        #endif
    }

    /// Follows the finger down; let go of, the player goes away when it is
    /// far or fast enough, and back up otherwise.
    private func pull(_ height: CGFloat) -> some Gesture {
        // Measured on the screen: the player moves along with the finger, and
        // measured on the player itself the finger would seem to stand still
        // and move by turns, which shakes.
        DragGesture(minimumDistance: 12, coordinateSpace: .global)
            .onChanged { drag in
                down = max(0, drag.translation.height)
            }
            .onEnded { drag in
                if down > height * 0.3 || drag.predictedEndTranslation.height > height * 0.6 {
                    model.playerOpen = false
                } else {
                    withAnimation(.spring()) { down = 0 }
                }
            }
    }

    private func goTo(_ id: String) {
        model.act {
            let target = try await bridge.item(id: id)
            model.playerOpen = false
            model.open(.details(item: target))
        }
    }

    private var top: some View {
        HStack {
            Button {
                model.playerOpen = false
            } label: {
                Image(systemName: "chevron.down")
                    .font(.title2.weight(.semibold))
                    .frame(width: 48, height: 48)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel(L("close"))
            Spacer()
            if let receiver = model.receiver {
                CastingPill(receiver: receiver).padding(.trailing, 8)
            } else {
                CastButton().font(.title3)
            }
        }
        .padding(.horizontal, 4)
    }

    private var cover: some View {
        Cover(item: item)
            .aspectRatio(1, contentMode: .fit)
            .clipShape(RoundedRectangle(cornerRadius: 20))
    }

    private var controls: some View {
        VStack(spacing: 0) {
            Button {
                if let id = item.grandparentId { goTo(id) }
            } label: {
                Text(item.grandparentTitle ?? "")
                    .font(.subheadline)
                    .foregroundStyle(.white.opacity(0.75))
                    .lineLimit(1)
            }
            .buttonStyle(.plain)
            .disabled(item.grandparentId == nil)
            Text(item.title)
                .font(.title2.bold())
                .lineLimit(2)
                .multilineTextAlignment(.center)
                .padding(.vertical, 4)
            Button {
                if let id = item.parentId { goTo(id) }
            } label: {
                Text(item.parentTitle ?? "")
                    .font(.subheadline)
                    .foregroundStyle(.white.opacity(0.75))
                    .lineLimit(1)
            }
            .buttonStyle(.plain)
            .disabled(item.parentId == nil)
            if item.kind == .track {
                RatingStars(item: item, light: true).padding(.top, 8)
            }
            PositionSlider(playing: playing, left: $left)
                // Without this it is the blue of the system: the app has no colour of its own there.
                .tint(girensYellowOnDark)
                .padding(.top, 8)
            HStack {
                Text(clock(Int64(left ?? Double(playing.positionMs))))
                Spacer()
                Text(clock(Int64(item.durationMs ?? 0)))
            }
            .font(.caption.monospacedDigit())
            .foregroundStyle(.white.opacity(0.75))
            HStack {
                Spacer()
                Button {
                    model.act { try await bridge.previous() }
                } label: {
                    Image(systemName: "backward.end.fill").font(.title).dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 56, height: 56)
                }
                .accessibilityLabel(L("previous"))
                Spacer()
                // The one button that stands out.
                Button {
                    model.act { try await bridge.playPause() }
                } label: {
                    ZStack {
                        Circle().fill(.white)
                        if playing.loading {
                            ProgressView().tint(.black)
                        } else {
                            Image(systemName: playing.paused ? "play.fill" : "pause.fill")
                                .font(.title)
                                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                                .foregroundStyle(.black)
                        }
                    }
                    .frame(width: 72, height: 72)
                }
                .accessibilityLabel(L(playing.paused ? "play" : "pause"))
                Spacer()
                Button {
                    model.act { try await bridge.next() }
                } label: {
                    Image(systemName: "forward.end.fill").font(.title).dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 56, height: 56)
                }
                .accessibilityLabel(L("next"))
                .disabled(model.player?.hasNext != true)
                .opacity(model.player?.hasNext == true ? 1 : 0.3)
                Spacer()
            }
            .padding(.top, 4)
        }
    }

    /// What is used less, in a row at the bottom: the first of it brings
    /// the queue up.
    private var bar: some View {
        let track = item.kind == .track
        return HStack {
            LitButton(symbol: "list.bullet", name: L("show_queue"), on: queue) { queue.toggle() }
            Spacer()
            LitButton(symbol: "repeat", name: L("repeat"), on: model.repeat) {
                model.act { try await bridge.setRepeat(repeat: !model.repeat) }
            }
            Spacer()
            Menu {
                if let id = item.grandparentId {
                    Button {
                        goTo(id)
                    } label: {
                        Label(track ? L("go_to_artist") : item.grandparentTitle ?? "", systemImage: "person")
                    }
                }
                if let id = item.parentId {
                    Button {
                        goTo(id)
                    } label: {
                        Label(track ? L("go_to_album") : item.parentTitle ?? "", systemImage: "square.stack")
                    }
                }
                Button(role: .destructive) {
                    model.stop()
                } label: {
                    Label(L("stop"), systemImage: "stop.fill")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.title3)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .foregroundStyle(.white.opacity(0.6))
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel(L("more"))
            Spacer()
            LitButton(symbol: "moon.zzz", name: L("sleep_timer"), on: model.sleeps) { sleeps = true }
            Spacer()
            LitButton(symbol: "shuffle", name: L("shuffle"), on: model.player?.shuffled == true) {
                let shuffled = model.player?.shuffled == true
                model.act { try await bridge.setShuffle(shuffle: !shuffled) }
            }
        }
        .padding(.horizontal, 24)
        .padding(.bottom, 8)
    }
}

/// What played, the last of it first, or what plays next: each with its
/// place in the queue. What plays next can be put in another order.
private struct QueueSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    /// Which of the two lists shows: what played, or what plays next.
    @State private var before = false
    @StateObject private var drag = QueueDrag()

    var body: some View {
        let queue = model.player?.queue ?? []
        let current = min(max(Int(model.player?.queueIndex ?? 0), 0), max(queue.count - 1, 0))
        let ahead: ClosedRange<Int>? = current + 1 < queue.count ? (current + 1)...(queue.count - 1) : nil
        let lines: [Int] = before ? Array((0..<current).reversed()) : (ahead.map { Array($0) } ?? [])
        NavigationStack {
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(lines, id: \.self) { index in
                        QueueLine(
                            item: queue[index], index: index, plays: false, drag: drag,
                            among: before ? nil : ahead
                        )
                    }
                }
            }
            .overlay {
                if lines.isEmpty {
                    Text(L(before ? "no_previous" : "no_up_next")).foregroundStyle(.secondary)
                }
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

#if os(macOS)
/// The whole queue down the side of the player, with what plays marked:
/// a click plays a line, the cross takes it out, and what is still to come
/// can be dragged to another place.
struct QueuePanel: View {
    @EnvironmentObject private var model: AppModel
    @StateObject private var drag = QueueDrag()

    var body: some View {
        let queue = model.player?.queue ?? []
        let current = min(max(Int(model.player?.queueIndex ?? 0), 0), max(queue.count - 1, 0))
        let ahead: ClosedRange<Int>? = current + 1 < queue.count ? (current + 1)...(queue.count - 1) : nil
        VStack(alignment: .leading, spacing: 0) {
            Text(L("queue"))
                .font(.title2.weight(.semibold))
                .padding(.horizontal, 16)
                .padding(.top, 40)
                .padding(.bottom, 10)
            ScrollViewReader { reader in
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(queue.enumerated()), id: \.offset) { index, item in
                            QueueLine(
                                item: item, index: index, plays: index == current, drag: drag,
                                among: index > current ? ahead : nil
                            )
                            .padding(.leading, 16)
                            .id(index)
                        }
                    }
                    .padding(.bottom, 12)
                }
                .onAppear { reader.scrollTo(current, anchor: .center) }
            }
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Color.black.opacity(0.45))
        .overlay(alignment: .leading) { Divider() }
    }
}
#endif

/// A button that is on or off, like repeating and shuffling.
private struct LitButton: View {
    let symbol: String
    let name: String
    let on: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.title3)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(on ? AnyShapeStyle(girensYellow) : AnyShapeStyle(Color.white.opacity(0.6)))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(name)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// The bar above the tabs that shows what plays.
struct MiniPlayer: View {
    @EnvironmentObject private var model: AppModel
    let playing: Playing

    var body: some View {
        let duration = Double(playing.item.durationMs ?? 0)
        VStack(spacing: 0) {
            if duration > 0 {
                GeometryReader { space in
                    let part = min(1, max(0, Double(playing.positionMs) / duration))
                    Rectangle().fill(girensYellow).frame(width: space.size.width * part)
                }
                .frame(height: 2)
                .background(Color(.systemFill))
            } else {
                Divider()
            }
            HStack(spacing: 0) {
                Cover(item: playing.item)
                    .frame(width: 44, height: 44)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                VStack(alignment: .leading, spacing: 2) {
                    Text(playing.item.title).lineLimit(1)
                    // Where it plays, when that is not here, before who made it.
                    if let receiver = model.receiver {
                        Label(L("cast_playing_on", receiver.name), systemImage: "tv.fill")
                            .font(.caption)
                            .foregroundStyle(.tint)
                            .lineLimit(1)
                    } else if let under = playing.item.subtitle {
                        Text(under).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                .padding(.horizontal, 12)
                .frame(maxWidth: .infinity, alignment: .leading)
                Button {
                    model.act { try await bridge.playPause() }
                } label: {
                    Image(systemName: playing.paused ? "play.fill" : "pause.fill")
                        .font(.title3)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(L(playing.paused ? "play" : "pause"))
                Button {
                    model.act { try await bridge.next() }
                } label: {
                    Image(systemName: "forward.end.fill")
                        .font(.body)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(L("next"))
                .disabled(model.player?.hasNext != true)
            }
            .padding(.leading, 12)
            .padding(.trailing, 4)
            .padding(.vertical, 6)
        }
        .foregroundStyle(.primary)
        // The bar of a Mac lets too much of the covers under it through.
        #if os(macOS)
        .background(Color.pageBackground)
        .overlay(alignment: .top) { Divider() }
        #else
        .background(.bar)
        #endif
        .contentShape(Rectangle())
        .onTapGesture { model.playerOpen = true }
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { model.playerOpen = true }
    }
}

/// Asks where to start something that was partly watched. One view presents
/// one thing, and what is under a player that fills the screen presents
/// nothing: so the pages ask while no player is open (`active`), and the
/// player asks itself while it is.
private struct AsksResume: ViewModifier {
    @EnvironmentObject private var model: AppModel
    let active: Bool

    func body(content: Content) -> some View {
        content.alert(
            model.asksResume?.title ?? "",
            // Only an answer takes it away: each of the buttons gives one.
            isPresented: Binding(get: { active && model.asksResume != nil }, set: { _ in }),
            presenting: model.asksResume
        ) { item in
            Button(L("resume_from", clock(Int64(item.viewOffsetMs)))) { model.answerResume(.resume) }
            Button(L("from_beginning")) { model.answerResume(.beginning) }
            Button(L("cancel"), role: .cancel) { model.answerResume(nil) }
        } message: { _ in
            Text(L("resume_title"))
        }
    }
}

/// Asks where to start something that was partly watched, from behind the
/// pages. It is there for as long as a server is connected and sees all of
/// what plays, so it is also what tells the system about it: the lock
/// screen, the control centre and a headset (see `Playback`).
struct ResumeDialog: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Color.clear
            .modifier(AsksResume(active: !(model.playerOpen && model.playing != nil)))
            .onAppear { tell() }
            .onChange(of: model.playing) { _, _ in tell() }
            .onChange(of: model.player?.hasNext) { _, _ in tell() }
            .onChange(of: model.speed) { _, _ in tell() }
            .onDisappear { Playback.shared.hear(nil, hasNext: false, speed: 1) }
    }

    private func tell() {
        Playback.shared.hear(model.playing, hasNext: model.player?.hasNext == true, speed: model.speed)
    }
}

/// Whether the queue shows beside a player from the start: only for a
/// check without a pointer.
#if os(macOS)
@MainActor var queueAtStart: Bool { ShelfPointer.everywhere }
#else
let queueAtStart = false
#endif
