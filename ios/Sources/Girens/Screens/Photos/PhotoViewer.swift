import AVKit
import SwiftUI

private let momentWritten: DateFormatter = {
    let format = DateFormatter()
    format.dateStyle = .long
    format.timeStyle = .short
    return format
}()

/// `2024-05-01T12:30:00` as a date and a time, the way the phone writes them.
private func moment(_ takenAt: String) -> String {
    let read = DateFormatter()
    read.locale = Locale(identifier: "en_US_POSIX")
    read.dateFormat = "yyyy-MM-dd'T'HH:mm:ss"
    // Without the parts of a second, when there are any.
    let whole = takenAt.split(separator: ".").first.map(String.init) ?? takenAt
    if let date = read.date(from: whole) {
        return momentWritten.string(from: date)
    }
    read.dateFormat = "yyyy-MM-dd'T'HH:mm"
    if let date = read.date(from: whole) {
        return momentWritten.string(from: date)
    }
    return takenAt
}

/// How long a photo stays up in a slideshow.
private let slideSeconds = 5.0

/// Photos one by one over the whole screen: a swipe goes to the next, two
/// fingers or a double tap look closer, a tap hides what is around it.
struct PhotoViewerScreen: View {
    @EnvironmentObject private var model: AppModel
    let viewer: PhotoViewer

    /// The photo that shows, by its id.
    @State private var current: String?
    @State private var bars = true
    @State private var info = false
    @State private var picks = false
    @State private var trashes = false
    /// Whether a photo is zoomed in on: then a drag moves it and not the row of photos.
    @State private var close = false
    /// The video that plays, by the id of its photo.
    @State private var playing: String?
    /// The hearts given or taken here, until the lists are asked again.
    @State private var hearts: [String: Bool] = [:]
    /// A slideshow: every photo stays up for a while, a video plays out.
    @State private var slides = false
    @State private var played: String?

    init(viewer: PhotoViewer) {
        self.viewer = viewer
        let photos = viewer.photos
        let start = photos.isEmpty ? nil : photos[min(max(viewer.index, 0), photos.count - 1)].id
        _current = State(initialValue: start)
    }

    private struct Slide: Hashable {
        var slides: Bool
        var current: String?
        var playing: String?
    }

    private var photos: [Photo] { viewer.photos }

    /// Which of the photos shows.
    private var index: Int {
        if let at = photos.firstIndex(where: { $0.id == current }) {
            return at
        }
        return min(max(viewer.index, 0), max(photos.count - 1, 0))
    }

    var body: some View {
        if photos.isEmpty {
            Color.black.ignoresSafeArea().onAppear { model.viewer = nil }
        } else {
            shown(photos[index])
        }
    }

    private func shown(_ photo: Photo) -> some View {
        ZStack {
            Color.black.ignoresSafeArea()
            row
            if playing == photo.id {
                // The video has its own buttons; this one leaves it.
                Button {
                    playing = nil
                    bars = true
                } label: {
                    Image(systemName: "xmark")
                        .font(.headline)
                        .padding(10)
                        .background(.black.opacity(0.6), in: Circle())
                }
                .accessibilityLabel(L("close"))
                .padding(12)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else if bars {
                around(photo).transition(.opacity)
            }
        }
        .foregroundStyle(.white)
        .tint(.white)
        .animation(.easeInOut(duration: 0.2), value: bars)
        .statusBarHidden(!bars)
        .persistentSystemOverlays(bars ? .automatic : .hidden)
        .preferredColorScheme(.dark)
        .onChange(of: current) {
            close = false
        }
        .onChange(of: slides) {
            Awake.keep(slides)
        }
        .onDisappear {
            Awake.keep(false)
        }
        .task(id: Slide(slides: slides, current: current, playing: playing)) {
            await slide(photo)
        }
        .sizedSheet(isPresented: $info) {
            PhotoInfoSheet(photo: photo).presentationDetents([.medium, .large])
        }
        .background {
            if picks {
                AlbumPicker(onClose: { picks = false }) { to in
                    model.changePhotos { try await bridge.addPhotosToAlbum(album: to, photos: [photo.id]) }
                }
            }
            if trashes {
                let forever = photo.trashed
                ConfirmDialog(
                    title: L(forever ? "delete_forever" : "move_to_trash"),
                    about: forever
                        ? L("delete_forever_confirm")
                        : L("trash_note", Int(model.photoConfig?.trashDays ?? 0)),
                    done: L(forever ? "delete_forever" : "move_to_trash"),
                    onClose: { trashes = false }
                ) {
                    let id = photo.id
                    model.changePhotos {
                        if forever {
                            try await bridge.purgePhotos(ids: [id])
                        } else {
                            try await bridge.trashPhotos(ids: [id])
                        }
                    }
                    drop(photo)
                }
            }
        }
    }

    /// The photos side by side, one to a screen.
    private var row: some View {
        ScrollViewReader { reader in
            ScrollView(.horizontal) {
                LazyHStack(spacing: 0) {
                    ForEach(photos, id: \.id) { shown in
                        Group {
                            if playing == shown.id && current == shown.id {
                                PhotoVideo(photo: shown) { playing = nil }
                            } else {
                                ZoomablePhoto(
                                    photo: shown,
                                    onTap: { bars.toggle() },
                                    onClose: { if current == shown.id { close = $0 } }
                                )
                            }
                        }
                        .containerRelativeFrame([.horizontal, .vertical])
                        .id(shown.id)
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.paging)
            .scrollPosition(id: $current)
            .scrollIndicators(.hidden)
            .scrollDisabled(close)
            .ignoresSafeArea()
            .onAppear {
                // To the photo that was opened, also where the place the
                // row starts at is not taken from `current`.
                if let current {
                    reader.scrollTo(current, anchor: .center)
                }
            }
        }
    }

    /// Goes on to the next photo of a slideshow when this one had its time.
    private func slide(_ photo: Photo) async {
        if !slides || playing != nil {
            return
        }
        if photo.kind == .video, photo.videoFile != nil, played != photo.id {
            played = photo.id
            playing = photo.id
            return
        }
        let seconds = played == photo.id ? 1.5 : slideSeconds
        try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
        if Task.isCancelled {
            return
        }
        let at = index
        if at >= photos.count - 1 {
            slides = false
        } else {
            withAnimation {
                current = photos[at + 1].id
            }
        }
    }

    /// Leaves the photo that shows out, after it went somewhere else.
    private func drop(_ photo: Photo) {
        let at = index
        let rest = photos.filter { $0.id != photo.id }
        if rest.isEmpty {
            model.viewer = nil
            return
        }
        let to = min(at, rest.count - 1)
        current = rest[to].id
        model.viewer = PhotoViewer(photos: rest, index: to, album: viewer.album)
    }

    /// What is around the photo: when it was taken and what can be done with it.
    private func around(_ photo: Photo) -> some View {
        let favorite = hearts[photo.id] ?? photo.favorite
        let album = viewer.album
        return VStack(spacing: 0) {
            HStack(spacing: 4) {
                Button {
                    model.viewer = nil
                } label: {
                    Label(L("close"), systemImage: "xmark")
                }
                .frame(width: 44, height: 44)
                VStack(alignment: .leading, spacing: 0) {
                    Text(moment(photo.takenAt)).font(.subheadline.weight(.semibold)).lineLimit(1)
                    if photo.kind == .live {
                        Text(L("live_photo")).font(.caption2)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if photos.count > 1 {
                    Button {
                        slides.toggle()
                        if slides {
                            bars = false
                        }
                    } label: {
                        Label(
                            L(slides ? "stop_slideshow" : "slideshow"),
                            systemImage: slides ? "pause.fill" : "play.fill"
                        )
                    }
                    .frame(width: 44, height: 44)
                }
                if !photo.trashed, let album, album.canManage || album.canContribute {
                    Menu {
                        if album.canManage || album.isOwner {
                            Button {
                                model.changePhotos {
                                    try await bridge.setPhotoAlbumCover(id: album.id, photo: photo.id)
                                }
                            } label: {
                                Label(L("set_as_cover"), systemImage: "photo")
                            }
                        }
                        Button(role: .destructive) {
                            model.changePhotos {
                                try await bridge.removePhotosFromAlbum(album: album.id, photos: [photo.id])
                            }
                            drop(photo)
                        } label: {
                            Label(L("remove_from_album"), systemImage: "rectangle.stack.badge.minus")
                        }
                    } label: {
                        Label(L("more"), systemImage: "ellipsis")
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                }
            }
            .padding(.horizontal, 4)
            .background(Color.black.opacity(0.45).ignoresSafeArea(edges: .top))

            Spacer(minLength: 0)
            if photo.kind == .video, photo.videoFile != nil {
                Button {
                    playing = photo.id
                    bars = false
                } label: {
                    Image(systemName: "play.fill")
                        .font(.title)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                        .frame(width: 72, height: 72)
                        .background(.black.opacity(0.6), in: Circle())
                }
                .accessibilityLabel(L("play"))
            }
            Spacer(minLength: 0)

            HStack(spacing: 0) {
                if photo.trashed {
                    action("restore", "arrow.uturn.backward") {
                        model.changePhotos { try await bridge.restorePhotos(ids: [photo.id]) }
                        drop(photo)
                    }
                    action("info", "info.circle") { info = true }
                    action("delete_forever", "trash.slash") { trashes = true }
                } else {
                    action(favorite ? "unfavorite" : "favorite", favorite ? "heart.fill" : "heart") {
                        hearts[photo.id] = !favorite
                        model.changePhotos {
                            try await bridge.setPhotosFavorite(ids: [photo.id], favorite: !favorite)
                        }
                    }
                    .foregroundStyle(favorite ? Color.pink : Color.white)
                    action("info", "info.circle") { info = true }
                    action("add_to_album", "rectangle.stack.badge.plus") { picks = true }
                    action("move_to_trash", "trash") { trashes = true }
                }
            }
            .padding(.horizontal, 4)
            .background(Color.black.opacity(0.45).ignoresSafeArea(edges: .bottom))
        }
        .labelStyle(.iconOnly)
        .imageScale(.large)
    }

    /// One of the buttons under the photo.
    private func action(_ name: String, _ symbol: String, _ onClick: @escaping () -> Void) -> some View {
        Button(action: onClick) {
            Label(L(name), systemImage: symbol)
                .frame(maxWidth: .infinity, minHeight: 48)
                .contentShape(Rectangle())
        }
    }
}

/// A photo as large as the screen lets it be. Two fingers or a double tap
/// look closer; the sharper picture is fetched only then.
private struct ZoomablePhoto: View {
    let photo: Photo
    let onTap: () -> Void
    let onClose: (Bool) -> Void

    @State private var zoom: CGFloat = 1
    /// How far it was zoomed in when the fingers came down.
    @State private var zoomFrom: CGFloat?
    @State private var moved = CGSize.zero
    @State private var movedFrom: CGSize?

    /// `to` kept within what the zoom brought past the edges.
    private func within(_ to: CGSize, _ size: CGSize, _ zoom: CGFloat) -> CGSize {
        if zoom <= 1 {
            return .zero
        }
        let reach = CGSize(width: size.width * (zoom - 1) / 2, height: size.height * (zoom - 1) / 2)
        return CGSize(
            width: min(max(to.width, -reach.width), reach.width),
            height: min(max(to.height, -reach.height), reach.height)
        )
    }

    var body: some View {
        GeometryReader { space in
            ZStack {
                PhotoPicture(photo: photo, scale: .fit, plain: true)
                if zoom > 1 {
                    PhotoPicture(photo: photo, full: true, scale: .fit, plain: true)
                }
            }
            .scaleEffect(zoom)
            .offset(moved)
            .frame(width: space.size.width, height: space.size.height)
            .contentShape(Rectangle())
            .onTapGesture(count: 2) {
                withAnimation(.easeOut(duration: 0.2)) {
                    zoom = zoom > 1 ? 1 : 2.5
                    moved = .zero
                }
            }
            .onTapGesture(perform: onTap)
            .gesture(
                MagnifyGesture()
                    .onChanged { pinch in
                        let from = zoomFrom ?? zoom
                        zoomFrom = from
                        zoom = min(max(from * pinch.magnification, 1), 6)
                        moved = within(moved, space.size, zoom)
                    }
                    .onEnded { _ in
                        zoomFrom = nil
                    }
            )
            // One finger on a photo that fits is for the row of photos.
            .simultaneousGesture(
                DragGesture()
                    .onChanged { drag in
                        let from = movedFrom ?? moved
                        movedFrom = from
                        moved = within(
                            CGSize(
                                width: from.width + drag.translation.width,
                                height: from.height + drag.translation.height
                            ),
                            space.size,
                            zoom
                        )
                    }
                    .onEnded { _ in
                        movedFrom = nil
                    },
                including: zoom > 1 ? .all : .subviews
            )
        }
        .onChange(of: zoom > 1) {
            onClose(zoom > 1)
        }
        .onDisappear {
            if zoom > 1 {
                onClose(false)
            }
        }
        .accessibilityLabel(photo.fileName)
    }
}

/// What the camera and the server know about a photo.
private struct PhotoInfoSheet: View {
    let photo: Photo
    @State private var info: PhotoInfo?
    @State private var asked = false

    /// A number as short as it can be written: `4` for 4.0.
    private func short(_ number: Double) -> String {
        let written = String(number)
        return written.hasSuffix(".0") ? String(written.dropLast(2)) : written
    }

    private var size: String? {
        guard let width = photo.width, let height = photo.height else { return nil }
        return "\(width) × \(height)"
    }

    @ViewBuilder
    private func line(_ name: String, _ value: String?) -> some View {
        if let value, !value.trimmingCharacters(in: .whitespaces).isEmpty {
            LabeledContent(L(name)) {
                Text(value).multilineTextAlignment(.trailing).textSelection(.enabled)
            }
        }
    }

    var body: some View {
        NavigationStack {
            List {
                line("info_taken", moment(photo.takenAt))
                if let info {
                    let megabytes = String(
                        format: "%.1f MB", locale: Locale.current, Double(info.sizeBytes) / 1_000_000
                    )
                    line("info_size", [size, megabytes].compactMap { $0 }.joined(separator: " · "))
                    line("info_place", info.place)
                    line("info_camera", info.camera)
                    line("info_lens", info.lens)
                    line(
                        "info_exposure",
                        [
                            info.fNumber.map { "f/\(short($0))" },
                            info.exposureTime.map { "\($0) s" },
                            info.iso.map { "ISO \($0)" },
                            info.focalLength.map { "\(short($0)) mm" },
                        ].compactMap { $0 }.joined(separator: " · ")
                    )
                    line("folder", info.folder)
                    line("info_uploaded_by", info.uploadedBy)
                    line("albums", info.albums.map(\.name).joined(separator: ", "))
                } else {
                    line("info_size", size)
                    if !asked {
                        SkeletonLines(count: 2).listRowInsets(EdgeInsets())
                    }
                }
            }
            .navigationTitle(photo.fileName)
            .navigationBarTitleDisplayMode(.inline)
        }
        .task(id: photo.id) {
            info = (try? await bridge.photoInfo(id: photo.id)) ?? nil
            asked = true
        }
    }
}

/// The video of a photo, played by the system from where the server has it.
private struct PhotoVideo: View {
    let photo: Photo
    let onEnd: () -> Void

    @State private var player: AVPlayer?
    /// The still shows until the first picture of the video is there.
    @State private var started = false

    var body: some View {
        ZStack {
            Color.black
            if let player {
                VideoPlayer(player: player)
            }
            if !started {
                PhotoPicture(photo: photo, scale: .fit, plain: true).allowsHitTesting(false)
                ProgressView().controlSize(.large).tint(.white)
            }
        }
        .task(id: photo.id) {
            await play()
        }
        .onReceive(NotificationCenter.default.publisher(for: .AVPlayerItemDidPlayToEndTime)) { told in
            if let player, told.object as? AVPlayerItem === player.currentItem {
                onEnd()
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .AVPlayerItemFailedToPlayToEndTime)) { told in
            if let player, told.object as? AVPlayerItem === player.currentItem {
                onEnd()
            }
        }
        .onDisappear {
            player?.pause()
        }
    }

    private func play() async {
        guard let file = photo.videoFile,
              let address = try? await bridge.photoVideo(file: file, nodeUrl: photo.nodeUrl),
              let url = address.hasPrefix("/") ? URL(fileURLWithPath: address) : URL(string: address) else {
            if !Task.isCancelled {
                onEnd()
            }
            return
        }
        if Task.isCancelled {
            return
        }
        let made = AVPlayer(url: url)
        player = made
        made.play()
        // Until it shows its first picture, or cannot.
        while !Task.isCancelled {
            if made.currentItem?.status == .failed {
                onEnd()
                return
            }
            if made.currentItem?.status == .readyToPlay, made.timeControlStatus == .playing {
                started = true
                return
            }
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
    }
}
