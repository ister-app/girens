import AVKit
import SwiftUI

/// How long the controls stay without a touch while it plays.
private let hideAfter: UInt64 = 3_000_000_000

/// How far a double tap on a side of the picture goes, in seconds.
private let doubleTap: Int32 = 10

/// The furthest a drag over the whole width goes, in seconds.
private let furthest = 600.0

/// The edges a drag does not start from: those are for the gestures of the system.
private let edge: CGFloat = 24

/// How far a drag of `dx` over a picture `width` wide goes, in seconds:
/// a little for a short drag, to place it exactly, and much for a long one.
private func dragSeconds(_ dx: CGFloat, _ width: CGFloat) -> Double {
    if width <= 0 || dx == 0 {
        return 0
    }
    let part = min(1, max(0, Double(abs(dx) / width)))
    return (dx < 0 ? -1 : 1) * furthest * pow(part, 1.8)
}

/// The video over the whole screen. A tap shows or hides the controls; a
/// double tap on a side goes ten seconds back or on; a drag sideways goes
/// through the video.
struct VideoPlayerView: View {
    @EnvironmentObject private var model: AppModel
    let playing: Playing

    @State private var controls = true
    @State private var tracks = false
    @State private var sleeps = false
    @State private var seeking = false
    @State private var fill = false
    /// The queue down the side of the film, on a Mac.
    @State private var queue = queueAtStart
    /// What a gesture on the picture is doing, to show while it lasts.
    @State private var feedback: String?
    /// Counts the touches of the controls: each postpones their leaving.
    @State private var touched = 0
    /// Where the finger is on the bar, or left it.
    @State private var left: Double?
    /// The drag over the picture that is going on: where it began on the
    /// screen and in the video, and where it is now in the video.
    @State private var dragStart: CGPoint?
    @State private var dragFrom: Int64 = 0
    @State private var dragTarget: Int64 = 0
    @State private var dragAllowed = false
    @StateObject private var small = PictureInPicture()

    private struct Hides: Hashable {
        var controls: Bool
        var mayHide: Bool
        var touched: Int
    }

    private struct Fades: Hashable {
        var feedback: String?
        var seeking: Bool
    }

    private struct Fills: Hashable {
        var fill: Bool
        var id: String
    }

    private var duration: Int64 { Int64(playing.item.durationMs ?? 0) }

    var body: some View {
        let mayHide = !playing.paused && !playing.loading && !tracks && !sleeps && !seeking && !queue
        ZStack {
            Color.black.ignoresSafeArea()
            VideoSurface(fill: fill, pictureInPicture: small).ignoresSafeArea()
            // The picture of the item stays until the video has one of its own.
            if playing.loading {
                Cover(item: playing.item, art: playing.item.kind == .movie).ignoresSafeArea()
            }
            SubtitleOverlay(subtitles: model.subtitles, fill: fill).ignoresSafeArea()
            SubtitleLine().padding(.bottom, controls ? 96 : 16)
            GeometryReader { area in
                Color.clear
                    .contentShape(Rectangle())
                    .gesture(taps(area.size.width))
                    .simultaneousGesture(drags(area.size.width))
            }
            .ignoresSafeArea()
            if playing.loading {
                ProgressView().controlSize(.large).tint(.white)
            }
            // Beside the queue, not under it.
            Group {
                if controls {
                    shownControls.transition(.opacity)
                }
                skip
            }
            .padding(.trailing, queue ? 360 : 0)
            #if os(macOS)
            if queue {
                QueuePanel()
                    .background(Color.black.opacity(0.75))
                    .frame(width: 360)
                    .frame(maxWidth: .infinity, alignment: .trailing)
                    .foregroundStyle(.white)
                    .tint(.white)
                    .transition(.move(edge: .trailing))
            }
            #endif
            if let feedback {
                Text(feedback)
                    .font(.headline.monospacedDigit())
                    .foregroundStyle(.white)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(Color.black.opacity(0.6), in: Capsule())
                    .padding(.top, 72)
                    .frame(maxHeight: .infinity, alignment: .top)
                    .allowsHitTesting(false)
            }
        }
        .environment(\.colorScheme, .dark)
        .animation(.easeInOut(duration: 0.3), value: controls)
        .animation(.easeInOut(duration: 0.2), value: queue)
        #if os(macOS)
        // The pointer that moves brings the controls back, as a touch does.
        .onContinuousHover { phase in
            if case .active = phase {
                controls = true
                touched += 1
            }
        }
        // The pointer leaves with the controls, until it is moved again.
        .onChange(of: controls) { _, shown in
            if !shown {
                NSCursor.setHiddenUntilMouseMoves(true)
            }
        }
        .onDisappear { NSCursor.setHiddenUntilMouseMoves(false) }
        #endif
        .statusBarHidden(!controls)
        .persistentSystemOverlays(controls ? .automatic : .hidden)
        .task(id: Hides(controls: controls, mayHide: mayHide, touched: touched)) {
            guard controls, mayHide else { return }
            try? await Task.sleep(nanoseconds: hideAfter)
            if !Task.isCancelled {
                controls = false
            }
        }
        .task(id: Fades(feedback: feedback, seeking: seeking)) {
            guard feedback != nil, !seeking else { return }
            try? await Task.sleep(nanoseconds: 600_000_000)
            if !Task.isCancelled {
                feedback = nil
            }
        }
        .task(id: Fills(fill: fill, id: playing.item.id)) {
            // The core places what it draws by this.
            try? await bridge.setVideoFill(fill: fill)
        }
        .onChange(of: playing.paused) { _, paused in
            if paused {
                controls = true
            }
        }
        .sizedSheet(isPresented: $tracks) {
            TracksSheet(onClose: { tracks = false }).environmentObject(model)
        }
        .sizedSheet(isPresented: $sleeps) {
            SleepDialog(onClose: { sleeps = false }).environmentObject(model)
        }
    }

    /// A tap for the controls, two on a side to go back or on.
    private func taps(_ width: CGFloat) -> some Gesture {
        SpatialTapGesture(count: 2)
            .onEnded { tap in
                let back = tap.location.x < width / 2
                model.act { try await bridge.seekBy(seconds: back ? -doubleTap : doubleTap) }
                feedback = back ? "−\(doubleTap) s" : "+\(doubleTap) s"
            }
            .exclusively(before: TapGesture().onEnded { controls.toggle() })
    }

    /// A drag sideways through the video, which goes there when the finger
    /// lets go.
    private func drags(_ width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 16)
            .onChanged { drag in
                if dragStart != drag.startLocation {
                    dragStart = drag.startLocation
                    let sideways = abs(drag.translation.width) > abs(drag.translation.height)
                    let at = drag.startLocation.x
                    dragAllowed = sideways && at >= edge && at <= width - edge && duration > 0
                    dragFrom = playing.positionMs
                    dragTarget = dragFrom
                    seeking = dragAllowed
                }
                guard dragAllowed else { return }
                let seconds = dragSeconds(drag.translation.width, width - 2 * edge)
                dragTarget = min(max(dragFrom + Int64(seconds * 1000), 0), duration)
                let by = (dragTarget - dragFrom) / 1000
                feedback = "\(by < 0 ? "−" : "+")\(abs(by)) s (\(clock(dragTarget)))"
            }
            .onEnded { _ in
                if dragAllowed {
                    let target = UInt64(max(0, dragTarget))
                    model.act { try await bridge.seekTo(positionMs: target) }
                }
                dragStart = nil
                dragAllowed = false
                seeking = false
            }
    }

    /// Darkens the edge of the picture the controls are on, so that they
    /// can be read.
    private func scrim(top: Bool) -> some View {
        let dark = Color.black.opacity(0.65)
        return LinearGradient(colors: top ? [dark, .clear] : [.clear, dark], startPoint: .top, endPoint: .bottom)
            .frame(height: top ? 120 : 160)
            .frame(maxHeight: .infinity, alignment: top ? .top : .bottom)
            .ignoresSafeArea()
            .allowsHitTesting(false)
    }

    private var shownControls: some View {
        ZStack {
            scrim(top: true)
            scrim(top: false)
            VStack(spacing: 0) {
                above
                Spacer(minLength: 0)
                below
            }
            // Not in the way of the cover while there is nothing to pause yet.
            if !playing.loading {
                middle
            }
        }
        .foregroundStyle(.white)
        .tint(.white)
    }

    private var above: some View {
        let item = playing.item
        let episode = item.kind == .episode
        let under = episode
            ? [item.seasonEpisode, item.title].compactMap { $0 }.joined(separator: " · ")
            : item.subtitle ?? ""
        return HStack(spacing: 0) {
            Button {
                model.playerOpen = false
            } label: {
                Image(systemName: "chevron.down").font(.title3.weight(.semibold)).frame(width: 44, height: 44)
            }
            .accessibilityLabel(L("collapse"))
            VStack(alignment: .leading, spacing: 2) {
                Text(episode ? item.grandparentTitle ?? item.title : item.title).font(.headline).lineLimit(1)
                if !under.isEmpty {
                    Text(under).font(.caption).lineLimit(1)
                }
            }
            .padding(.horizontal, 4)
            .frame(maxWidth: .infinity, alignment: .leading)
            if model.player?.following == true {
                Text(L("following_now"))
                    .font(.caption)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(Color.white.opacity(0.2), in: Capsule())
            }
            RoutePicker().frame(width: 44, height: 44)
            #if os(macOS)
            // Only where there is more to come than this film.
            if (model.player?.queue.count ?? 0) > 1 || queue {
                Button {
                    queue.toggle()
                } label: {
                    Image(systemName: "list.bullet")
                        .foregroundStyle(queue ? AnyShapeStyle(girensYellow) : AnyShapeStyle(Color.white))
                        .frame(width: 44, height: 44)
                }
                .accessibilityLabel(L("show_queue"))
                .accessibilityAddTraits(queue ? .isSelected : [])
            }
            #endif
            Button {
                model.stop()
            } label: {
                Image(systemName: "stop.fill").frame(width: 44, height: 44)
            }
            .accessibilityLabel(L("stop"))
        }
        .padding(4)
    }

    private var middle: some View {
        let hasNext = model.player?.hasNext == true
        return HStack(spacing: 24) {
            Button {
                touched += 1
                model.act { try await bridge.previous() }
            } label: {
                Image(systemName: "backward.end.fill").font(.title).dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 52, height: 52)
            }
            .accessibilityLabel(L("previous"))
            Button {
                touched += 1
                model.act { try await bridge.playPause() }
            } label: {
                Image(systemName: playing.paused ? "play.fill" : "pause.fill")
                    .font(.largeTitle)
                    .imageScale(.large)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .frame(width: 76, height: 76)
            }
            .accessibilityLabel(L(playing.paused ? "play" : "pause"))
            Button {
                touched += 1
                model.act { try await bridge.next() }
            } label: {
                Image(systemName: "forward.end.fill").font(.title).dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 52, height: 52)
            }
            .accessibilityLabel(L("next"))
            .disabled(!hasNext)
            .opacity(hasNext ? 1 : 0.35)
        }
    }

    private var below: some View {
        VStack(spacing: 0) {
            PositionSlider(playing: playing, left: $left) { seeking = $0 }
                // Without this it is the blue of the system: the app has no colour of its own there.
                .tint(girensYellowOnDark)
                .padding(.horizontal, 8)
            HStack(spacing: 0) {
                Text("\(clock(Int64(left ?? Double(playing.positionMs)))) / \(clock(duration))")
                    .font(.caption.monospacedDigit())
                    .padding(.leading, 8)
                Spacer(minLength: 0)
                if model.speed != 1.0 {
                    Text(speedName(model.speed)).font(.caption).padding(.trailing, 8)
                }
                Button {
                    sleeps = true
                } label: {
                    Image(systemName: "moon.zzz")
                        .foregroundStyle(model.sleeps ? girensYellow : Color.white)
                        .frame(width: 44, height: 44)
                }
                .accessibilityLabel(L("sleep_timer"))
                if small.possible {
                    Button {
                        touched += 1
                        small.toggle()
                    } label: {
                        Image(systemName: "pip.enter").frame(width: 44, height: 44)
                    }
                    .accessibilityLabel(L("picture_in_picture"))
                }
                Button {
                    touched += 1
                    fill.toggle()
                } label: {
                    #if os(macOS)
                    // The arrows are those of the whole screen on a Mac.
                    Image(systemName: fill ? "rectangle.compress.vertical" : "rectangle.expand.vertical")
                        .frame(width: 44, height: 44)
                    #else
                    Image(
                        systemName: fill
                            ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right"
                    )
                    .frame(width: 44, height: 44)
                    #endif
                }
                .accessibilityLabel(L(fill ? "fit_screen" : "fill_screen"))
                .help(L(fill ? "fit_screen" : "fill_screen"))
                Button {
                    tracks = true
                } label: {
                    Image(systemName: "captions.bubble").frame(width: 44, height: 44)
                }
                .accessibilityLabel(L("tracks"))
                #if os(macOS)
                Button {
                    touched += 1
                    NSApp.keyWindow?.toggleFullScreen(nil)
                } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right").frame(width: 44, height: 44)
                }
                .accessibilityLabel(L("full_screen"))
                .help(L("full_screen"))
                #endif
            }
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 4)
    }

    /// The way past the part that plays: an intro, or the credits.
    @ViewBuilder
    private var skip: some View {
        if let part = playing.skippable {
            let onward = part == .credits && model.player?.hasNext == true
            Button {
                model.act { try await bridge.skipPart() }
            } label: {
                Label(
                    L(onward ? "next_episode" : part == .intro ? "skip_intro" : "skip_credits"),
                    systemImage: onward ? "forward.end.fill" : "goforward"
                )
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(.white)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .background(.ultraThinMaterial, in: Capsule())
            }
            .padding(.trailing, 24)
            .padding(.bottom, controls ? 110 : 32)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
        }
    }
}

/// The line of the subtitles that were loaded beside the stream, at the
/// bottom of the video: white with a dark edge, to be read on any picture.
private struct SubtitleLine: View {
    @ObservedObject private var shown = PlayerEngine.shared.shown

    var body: some View {
        if let line = shown.subtitle, !line.isEmpty {
            Text(line)
                .font(.title3.weight(.semibold))
                .foregroundStyle(.white)
                .multilineTextAlignment(.center)
                .shadow(color: .black, radius: 1, x: 1, y: 1)
                .shadow(color: .black, radius: 1, x: -1, y: -1)
                .shadow(color: .black.opacity(0.8), radius: 3)
                .padding(.horizontal, 24)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                .allowsHitTesting(false)
        }
    }
}

/// The button of the system to play on another screen or other speakers.
#if os(iOS)
private struct RoutePicker: UIViewRepresentable {
    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.tintColor = .white
        view.activeTintColor = UIColor(girensYellow)
        view.prioritizesVideoDevices = true
        return view
    }

    func updateUIView(_ view: AVRoutePickerView, context: Context) {}
}
#else
private struct RoutePicker: NSViewRepresentable {
    func makeNSView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.isRoutePickerButtonBordered = false
        view.setRoutePickerButtonColor(.white, for: .normal)
        view.setRoutePickerButtonColor(NSColor(girensYellow), for: .active)
        view.player = PlayerEngine.shared.player
        return view
    }

    func updateNSView(_ view: AVRoutePickerView, context: Context) {}
}
#endif

/// What can be chosen of what plays: the version of the video, the sound,
/// the subtitles, the pace and the chapter. What a sheet shows:
/// `.sheet(isPresented:) { TracksSheet(onClose: …) }`.
struct TracksSheet: View {
    @EnvironmentObject private var model: AppModel
    let onClose: () -> Void

    var body: some View {
        let state = model.player
        let audio = state?.audioStreams ?? []
        let subtitles = state?.subtitleStreams ?? []
        let versions = state?.versions ?? []
        let chapters = state?.chapters ?? []
        NavigationStack {
            List {
                if versions.count > 1 {
                    SwiftUI.Section(L("versions")) {
                        ForEach(versions, id: \.id) { version in
                            Button(name(version)) {
                                onClose()
                                model.act { try await bridge.setVersion(id: version.id) }
                            }
                            .foregroundStyle(Color.primary)
                        }
                    }
                }
                if audio.count > 1 {
                    SwiftUI.Section(L("audio")) {
                        ForEach(audio, id: \.id) { stream in
                            Choice(title: stream.title, selected: stream.selected) {
                                model.act { try await bridge.setAudioStream(id: stream.id) }
                            }
                        }
                    }
                }
                SwiftUI.Section(L("subtitles")) {
                    Choice(title: L("none"), selected: !subtitles.contains(where: \.selected)) {
                        model.act { try await bridge.setSubtitleStream(id: nil) }
                    }
                    ForEach(subtitles, id: \.id) { stream in
                        Choice(title: stream.title, selected: stream.selected) {
                            model.act { try await bridge.setSubtitleStream(id: stream.id) }
                        }
                    }
                }
                SwiftUI.Section(L("speed")) {
                    ForEach(speeds, id: \.self) { speed in
                        Choice(
                            title: speed == 1.0 ? L("normal_speed") : speedName(speed),
                            selected: model.speed == speed
                        ) {
                            model.act { try await bridge.setSpeed(speed: speed) }
                        }
                    }
                }
                if chapters.count > 1 {
                    SwiftUI.Section(L("chapters")) {
                        let at = UInt64(max(0, model.playing?.positionMs ?? 0))
                        ForEach(Array(chapters.enumerated()), id: \.offset) { index, chapter in
                            Choice(
                                title: "\(clock(Int64(chapter.startMs)))  \(chapter.title ?? String(index + 1))",
                                selected: at >= chapter.startMs && at < chapter.endMs
                            ) {
                                model.act { try await bridge.seekTo(positionMs: chapter.startMs) }
                            }
                        }
                    }
                }
            }
            .navigationTitle(L("tracks"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("close"), action: onClose)
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    /// A version as it is told apart from the others: 1080p · MKV.
    private func name(_ version: Version) -> String {
        let resolution = version.resolution.map { $0.allSatisfy(\.isNumber) ? "\($0)p" : $0.uppercased() }
        let parts = [resolution, version.container?.uppercased()].compactMap { $0 }
        return parts.isEmpty ? version.id : parts.joined(separator: " · ")
    }
}
