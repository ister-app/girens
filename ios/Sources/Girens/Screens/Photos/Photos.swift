import UniformTypeIdentifiers
import SwiftUI

/// Which photos: all of a scope, unless narrowed.
func photoFilter(
    scope: PhotoScope = .mine,
    album: String? = nil,
    directory: String? = nil,
    folder: String? = nil,
    favorite: Bool = false,
    place: String? = nil
) -> PhotoFilter {
    PhotoFilter(
        scope: scope, albumId: album, directoryId: directory, folder: folder, favorite: favorite, placeId: place
    )
}

private let monthRead: DateFormatter = {
    let format = DateFormatter()
    format.locale = Locale(identifier: "en_US_POSIX")
    format.dateFormat = "yyyy-MM"
    return format
}()

private let monthWritten: DateFormatter = {
    let format = DateFormatter()
    format.dateFormat = "LLLL yyyy"
    return format
}()

/// `2024-05` as the month it is, in the language of the phone.
private func monthName(_ month: String) -> String {
    guard let date = monthRead.date(from: month) else { return month }
    let name = monthWritten.string(from: date)
    return name.prefix(1).capitalized + name.dropFirst()
}

/// A picture of a photo: small for a tile, in the width it is painted at,
/// or with `full` one that can be looked at closely. It fills the frame it
/// is given, or with a `scale` of `.fit` shows whole within it.
struct PhotoPicture: View {
    let photo: Photo
    var full = false
    var scale: ContentMode = .fill
    var plain = false

    var body: some View {
        FetchedPicture(
            key: photo.hasPreview ? "photo|\(photo.id)|\(full)" : nil,
            blur: photo.blurHash,
            fit: scale == .fit,
            plain: plain
        ) { size in
            // A tile shows the middle of the photo: wide enough to cover it.
            let shape = CGFloat(photo.width ?? 1) / max(CGFloat(photo.height ?? 1), 1)
            let across = scale == .fill ? max(size.width, size.height * shape) : size.width
            return try await bridge.photoPicture(
                id: photo.id, nodeUrl: photo.nodeUrl, width: full ? 0 : UInt32(max(1, across))
            )
        }
    }
}

/// The parts the photos of the server are shown in.
private enum PhotoPart: Hashable {
    case timeline, albums, folders, places

    var name: String {
        switch self {
        case .timeline: return L("timeline")
        case .albums: return L("albums")
        case .folders: return L("folders")
        case .places: return L("places")
        }
    }
}

/// The photos of the server, in the library tab: by month, album, folder and place.
struct PhotosTab: View {
    @EnvironmentObject private var model: AppModel
    @State private var part: PhotoPart = .timeline
    @State private var adds = false

    private var parts: [PhotoPart] {
        model.photoConfig?.places == true ? [.timeline, .albums, .folders, .places] : [.timeline, .albums, .folders]
    }

    var body: some View {
        let shown = parts.contains(part) ? part : .timeline
        let picker = Picker(L("photos"), selection: Binding(get: { shown }, set: { part = $0 })) {
            ForEach(parts, id: \.self) { part in
                Text(part.name).tag(part)
            }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        VStack(spacing: 0) {
            #if os(iOS)
            picker.padding(.horizontal, 16).padding(.vertical, 8)
            #endif
            UploadProgress()
            switch shown {
            case .albums: PhotoAlbums()
            case .folders: PhotoFolders()
            case .places: PhotoPlaces()
            case .timeline: PhotoGrid(filter: photoFilter(), album: nil) { others }
            }
        }
        .rememberPhotoAdder(shown: $adds, album: nil)
        #if os(macOS)
        // Photos and videos dragged here from the Finder are added.
        .dropDestination(for: URL.self) { files, _ in
            let seen = files.filter { file in
                guard let type = UTType(filenameExtension: file.pathExtension) else { return false }
                return type.conforms(to: .image) || type.conforms(to: .movie)
            }
            model.uploadFiles(seen, album: nil)
            return !seen.isEmpty
        }
        // In the bar of the window, where a Mac has what a page is shown by.
        .toolbar {
            ToolbarItem(placement: .principal) { picker.fixedSize() }
        }
        #endif
    }

    /// What is not on a part of its own.
    private var others: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                if model.photoConfig?.canUpload == true {
                    Button {
                        adds = true
                    } label: {
                        Label(L("add_photos"), systemImage: "plus")
                    }
                }
                Button {
                    model.open(.photos(title: L("favorites"), filter: photoFilter(favorite: true), album: nil))
                } label: {
                    Label(L("favorites"), systemImage: "heart")
                }
                Button(L("shared_photos")) {
                    model.open(.photos(title: L("shared_photos"), filter: photoFilter(scope: .shared), album: nil))
                }
                Button {
                    model.open(.photos(title: L("trash"), filter: photoFilter(scope: .trash), album: nil))
                } label: {
                    Label(L("trash"), systemImage: "trash")
                }
            }
            .buttonStyle(.bordered)
            .buttonBorderShape(.capsule)
            .controlSize(.small)
            .padding(.horizontal, 14)
            .padding(.vertical, 4)
        }
        .scrollIndicators(.hidden)
    }
}

/// Some of the photos on a page of their own, with what can be done to all of them.
struct PhotosPage: View {
    @EnvironmentObject private var model: AppModel
    let title: String
    let filter: PhotoFilter
    let album: PhotoAlbum?

    @State private var renames = false
    @State private var deletes = false
    @State private var empties = false
    @State private var adds = false
    @State private var members = false
    @State private var leaves = false

    private var trash: Bool { filter.scope == .trash }

    private var mayAdd: Bool {
        guard let album else { return false }
        return model.photoConfig?.canUpload == true && (album.isOwner || album.canContribute)
    }

    var body: some View {
        VStack(spacing: 0) {
            UploadProgress()
            PhotoGrid(filter: filter, album: album) {
                if let album {
                    note(L("by_owner", album.owner))
                }
                if trash {
                    note(L("trash_note", Int(model.photoConfig?.trashDays ?? 0)))
                }
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let album {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu {
                        if mayAdd {
                            Button {
                                adds = true
                            } label: {
                                Label(L("add_photos"), systemImage: "plus")
                            }
                        }
                        if album.canManage || album.isOwner {
                            Button {
                                renames = true
                            } label: {
                                Label(L("rename"), systemImage: "pencil")
                            }
                        }
                        if album.canManage || album.isOwner {
                            Button {
                                members = true
                            } label: {
                                Label(L("mng_members"), systemImage: "person.2")
                            }
                        }
                        if album.isOwner {
                            Button(role: .destructive) {
                                deletes = true
                            } label: {
                                Label(L("delete_album"), systemImage: "trash")
                            }
                        } else {
                            // Somebody else let the user into it.
                            Button(role: .destructive) {
                                leaves = true
                            } label: {
                                Label(L("mng_leave_album"), systemImage: "rectangle.portrait.and.arrow.right")
                            }
                        }
                    } label: {
                        Label(L("more"), systemImage: "ellipsis.circle")
                    }
                }
            }
            if trash {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(L("empty_trash"), role: .destructive) { empties = true }
                }
            }
        }
        .rememberPhotoAdder(shown: $adds, album: album?.id)
        .sizedSheet(isPresented: $members) {
            if let album {
                AlbumMembersSheet(album: album).environmentObject(model)
            }
        }
        .background {
            if leaves, let album {
                ConfirmDialog(
                    title: L("mng_leave_album"),
                    about: L("mng_leave_album_about", album.name),
                    done: L("mng_leave"),
                    onClose: { leaves = false }
                ) {
                    model.changePhotos { try await bridge.leavePhotoAlbum(album: album.id) }
                    model.back()
                }
            }
            if renames, let album {
                NameDialog(title: L("rename"), initial: album.name, done: L("save"), onClose: { renames = false }) { name in
                    model.changePhotos { try await bridge.renamePhotoAlbum(id: album.id, name: name) }
                    model.back()
                }
            }
            if deletes, let album {
                ConfirmDialog(
                    title: L("delete_album"),
                    about: L("delete_album_confirm"),
                    done: L("delete"),
                    onClose: { deletes = false }
                ) {
                    model.changePhotos { try await bridge.deletePhotoAlbum(id: album.id) }
                    model.back()
                }
            }
            if empties {
                ConfirmDialog(
                    title: L("empty_trash"),
                    about: L("empty_trash_confirm"),
                    done: L("empty_trash"),
                    onClose: { empties = false }
                ) {
                    model.changePhotos { try await bridge.purgePhotos(ids: nil) }
                }
            }
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.footnote)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16)
            .padding(.vertical, 6)
    }
}

/// Photos by the month they were taken in, newest first. The grid is as
/// long as there are photos from the start: the server tells how many each
/// month holds, and a month is asked for when it comes in view. A long
/// press, or the button in the bar, starts choosing photos, to do something
/// to several at once.
struct PhotoGrid<Header: View>: View {
    @EnvironmentObject private var model: AppModel
    let filter: PhotoFilter
    let album: PhotoAlbum?
    @ViewBuilder let header: () -> Header

    private struct Shown: Hashable {
        var filter: PhotoFilter
        var version: Int
    }

    @State private var months: [PhotoMonth]?
    @State private var loaded: [String: [Photo]] = [:]
    @State private var asked: Set<String> = []
    /// Counts the times the months were asked: what an earlier time answers is of no use.
    @State private var round = 0
    @State private var chosen: [String] = []
    /// Whether photos are being chosen, also while none is.
    @State private var choosing = false
    @State private var picks = false
    @State private var trashes = false

    private var trash: Bool { filter.scope == .trash }

    private let columns = [GridItem(.adaptive(minimum: 92), spacing: 2)]

    var body: some View {
        HandledScroll(label: month) {
            VStack(spacing: 0) {
                header()
                LazyVGrid(columns: columns, spacing: 2) {
                    if let months {
                        if months.isEmpty {
                            SwiftUI.Section {
                            } header: {
                                Text(L(trash ? "trash_empty" : "no_photos"))
                                    .foregroundStyle(.secondary)
                                    .multilineTextAlignment(.center)
                                    .frame(maxWidth: .infinity)
                                    .padding(48)
                            }
                        }
                        ForEach(months, id: \.month) { month in
                            SwiftUI.Section {
                                ForEach(0..<Int(month.count), id: \.self) { index in
                                    tile(month.month, index, among: months)
                                }
                            } header: {
                                Text(monthName(month.month))
                                    .font(.headline)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(.horizontal, 16)
                                    .padding(.top, 18)
                                    .padding(.bottom, 8)
                            }
                        }
                    } else {
                        ForEach(0..<36, id: \.self) { _ in
                            Bone(corner: 0).aspectRatio(1, contentMode: .fit)
                        }
                    }
                }
            }
            .padding(.bottom, 8)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if choosing || !chosen.isEmpty {
                actions
            }
        }
        .toolbar {
            if months?.isEmpty == false, !choosing, chosen.isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(L("select")) { choosing = true }
                }
            }
        }
        .task(id: Shown(filter: filter, version: model.photosVersion)) {
            await ask()
        }
        .onChange(of: filter) {
            months = nil
            endChoosing()
        }
        .background {
            if picks {
                AlbumPicker(onClose: { picks = false }) { to in
                    let ids = chosen
                    endChoosing()
                    model.changePhotos { try await bridge.addPhotosToAlbum(album: to, photos: ids) }
                }
            }
            if trashes {
                ConfirmDialog(
                    title: L(trash ? "delete_forever" : "move_to_trash"),
                    about: trash
                        ? L("delete_forever_confirm")
                        : L("trash_note", Int(model.photoConfig?.trashDays ?? 0)),
                    done: L(trash ? "delete_forever" : "move_to_trash"),
                    onClose: { trashes = false }
                ) {
                    let ids = chosen
                    let forever = trash
                    endChoosing()
                    model.changePhotos {
                        if forever {
                            try await bridge.purgePhotos(ids: ids)
                        } else {
                            try await bridge.trashPhotos(ids: ids)
                        }
                    }
                }
            }
        }
    }

    /// The month that is at the top when this part of the page has gone by.
    /// Reckoned from how high each month is, as most are not laid out yet.
    private func month(at part: CGFloat, in room: CGSize) -> String? {
        guard let months, !months.isEmpty else { return nil }
        let across = max(((room.width + 2) / (92 + 2)).rounded(.down), 1)
        let row = (room.width + 2) / across
        // The name of the month, with the room around it.
        #if os(macOS)
        let name: CGFloat = 46
        #else
        let name = UIFont.preferredFont(forTextStyle: .headline).lineHeight + 28
        #endif
        let heights = months.map { name + (CGFloat($0.count) / across).rounded(.up) * row }
        var left = part * max(heights.reduce(0, +) - room.height, 0)
        for (month, height) in zip(months, heights) {
            if left < height { return monthName(month.month) }
            left -= height
        }
        return months.last.map { monthName($0.month) }
    }

    /// Asks which months there are, and forgets the photos of before.
    private func ask() async {
        do {
            let fresh = try await bridge.photoMonths(filter: filter)
            if Task.isCancelled {
                return
            }
            months = fresh
        } catch is CancellationError {
            return
        } catch {
            model.say(said(error))
            months = []
        }
        round += 1
        loaded = [:]
        asked = []
    }

    private func want(_ month: String) {
        if !asked.insert(month).inserted {
            return
        }
        let mine = round
        Task {
            do {
                let photos = try await bridge.photosOfMonth(filter: filter, month: month)
                if round == mine {
                    loaded[month] = photos
                }
            } catch {
                if round == mine {
                    asked.remove(month)
                }
            }
        }
    }

    private func toggle(_ id: String) {
        if let at = chosen.firstIndex(of: id) {
            chosen.remove(at: at)
        } else {
            chosen.append(id)
        }
    }

    private func endChoosing() {
        chosen = []
        choosing = false
    }

    @ViewBuilder
    private func tile(_ month: String, _ index: Int, among months: [PhotoMonth]) -> some View {
        if let held = loaded[month] {
            if index < held.count {
                let photo = held[index]
                PhotoTile(
                    photo: photo,
                    picked: chosen.contains(photo.id),
                    onClick: {
                        if choosing || !chosen.isEmpty {
                            toggle(photo.id)
                        } else {
                            let every = months.flatMap { loaded[$0.month] ?? [] }
                            model.viewer = PhotoViewer(
                                photos: every,
                                index: every.firstIndex(where: { $0.id == photo.id }) ?? 0,
                                album: album
                            )
                        }
                    },
                    onLongClick: { toggle(photo.id) }
                )
            } else {
                // The month holds fewer than the server counted a moment ago.
                Color.clear.aspectRatio(1, contentMode: .fit)
            }
        } else {
            Bone(corner: 0)
                .aspectRatio(1, contentMode: .fit)
                .task(id: round) {
                    // Not for months that only fly by.
                    try? await Task.sleep(nanoseconds: 120_000_000)
                    if !Task.isCancelled {
                        want(month)
                    }
                }
        }
    }

    /// What can be done to the photos that are chosen.
    private var actions: some View {
        HStack(spacing: 4) {
            Button {
                endChoosing()
            } label: {
                Label(L("close"), systemImage: "xmark")
            }
            Text(L("selected_count", chosen.count))
                .font(.subheadline)
                .monospacedDigit()
                .padding(.trailing, 8)
            Group {
                if trash {
                    Button {
                        let ids = chosen
                        endChoosing()
                        model.changePhotos { try await bridge.restorePhotos(ids: ids) }
                    } label: {
                        Label(L("restore"), systemImage: "arrow.uturn.backward")
                    }
                    Button(role: .destructive) {
                        trashes = true
                    } label: {
                        Label(L("delete_forever"), systemImage: "trash.slash")
                    }
                } else {
                    Button {
                        let ids = chosen
                        endChoosing()
                        model.changePhotos { try await bridge.setPhotosFavorite(ids: ids, favorite: true) }
                    } label: {
                        Label(L("favorite"), systemImage: "heart")
                    }
                    Button {
                        picks = true
                    } label: {
                        Label(L("add_to_album"), systemImage: "rectangle.stack.badge.plus")
                    }
                    if let album, album.canContribute {
                        Button {
                            let ids = chosen
                            endChoosing()
                            model.changePhotos {
                                try await bridge.removePhotosFromAlbum(album: album.id, photos: ids)
                            }
                        } label: {
                            Label(L("remove_from_album"), systemImage: "rectangle.stack.badge.minus")
                        }
                    }
                    Button(role: .destructive) {
                        trashes = true
                    } label: {
                        Label(L("move_to_trash"), systemImage: "trash")
                    }
                }
            }
            .disabled(chosen.isEmpty)
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.borderless)
        .imageScale(.large)
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .background(.regularMaterial, in: Capsule())
        .shadow(color: .black.opacity(0.2), radius: 6, y: 2)
        .padding(12)
    }
}

/// A photo in a grid: the middle of it, with what kind it is and whether it is a favourite.
private struct PhotoTile: View {
    let photo: Photo
    let picked: Bool
    let onClick: () -> Void
    let onLongClick: () -> Void

    var body: some View {
        Color.clear
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                PhotoPicture(photo: photo).padding(picked ? 8 : 0)
            }
            .overlay(alignment: .bottomLeading) {
                if photo.favorite {
                    Image(systemName: "heart.fill")
                        .font(.caption)
                        .foregroundStyle(.white)
                        .shadow(radius: 2)
                        .padding(6)
                        .accessibilityLabel(L("favorite"))
                }
            }
            .overlay(alignment: .topTrailing) {
                if photo.kind == .video {
                    HStack(spacing: 2) {
                        Image(systemName: "play.fill")
                        if let length = photo.durationMs {
                            Text(clock(Int64(length)))
                        }
                    }
                    .font(.caption2)
                    .foregroundStyle(.white)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(.black.opacity(0.5), in: Capsule())
                    .padding(4)
                }
            }
            .overlay(alignment: .topLeading) {
                if picked {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.title3)
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(.white, girensYellow)
                        .padding(4)
                }
            }
            .contentShape(Rectangle())
            .onTapGesture(perform: onClick)
            .onLongPressGesture(minimumDuration: 0.4, perform: onLongClick)
            .animation(.easeOut(duration: 0.12), value: picked)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(photo.fileName)
            .accessibilityAddTraits(picked ? [.isButton, .isSelected] : .isButton)
    }
}

/// The picture of something that holds photos, square and with round corners.
private struct HolderCover: View {
    let cover: Photo?
    var corner: CGFloat = 12

    var body: some View {
        Color(.secondarySystemFill)
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                if let cover {
                    PhotoPicture(photo: cover)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: corner))
    }
}

/// A tile for something that holds photos: its cover, its name and how many there are.
private struct HolderCard: View {
    let cover: Photo?
    let name: String
    let count: Int
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            VStack(alignment: .leading, spacing: 0) {
                HolderCover(cover: cover)
                Text(name)
                    .font(.subheadline)
                    .lineLimit(1)
                    .padding(.top, 6)
                Text(L("photo_count", count))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.bottom, 4)
            }
            .padding(.horizontal, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

private let holders = [GridItem(.adaptive(minimum: 150), spacing: 12, alignment: .top)]

/// No photos where photos could be.
private struct NoPhotos: View {
    var body: some View {
        Text(L("no_photos"))
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .padding(48)
    }
}

/// The albums the user made or was let into, and making one.
private struct PhotoAlbums: View {
    @EnvironmentObject private var model: AppModel
    @State private var albums: [PhotoAlbum]?
    @State private var makes = false

    var body: some View {
        ScrollView {
            LazyVGrid(columns: holders, spacing: 12) {
                if let albums {
                    Button {
                        makes = true
                    } label: {
                        VStack(alignment: .leading, spacing: 0) {
                            Color(.secondarySystemFill)
                                .aspectRatio(1, contentMode: .fit)
                                .overlay {
                                    Image(systemName: "plus").font(.largeTitle).foregroundStyle(.secondary)
                                }
                                .clipShape(RoundedRectangle(cornerRadius: 12))
                            Text(L("new_album")).font(.subheadline).padding(.top, 6)
                        }
                        .padding(.horizontal, 2)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    ForEach(albums, id: \.id) { album in
                        HolderCard(cover: album.cover, name: album.name, count: Int(album.count)) {
                            model.open(.photos(
                                title: album.name, filter: photoFilter(scope: .album, album: album.id), album: album
                            ))
                        }
                    }
                } else {
                    ForEach(0..<6, id: \.self) { _ in
                        SkeletonCard(ratio: 1)
                    }
                }
            }
            .padding(16)
        }
        .task(id: model.photosVersion) {
            let fresh = try? await bridge.photoAlbums()
            if !Task.isCancelled {
                albums = fresh ?? []
            }
        }
        .background {
            if makes {
                NameDialog(title: L("new_album"), initial: "", done: L("create"), onClose: { makes = false }) { name in
                    model.changePhotos { _ = try await bridge.createPhotoAlbum(name: name) }
                }
            }
        }
    }
}

/// The folders the photos are in on the server: the user's own or the shared ones.
private struct PhotoFolders: View {
    @EnvironmentObject private var model: AppModel
    @State private var shared = false
    @State private var folders: [PhotoFolder]?

    private struct Asked: Hashable {
        var shared: Bool
        var version: Int
    }

    var body: some View {
        List {
            Picker(L("folders"), selection: $shared) {
                Text(L("my_photos")).tag(false)
                Text(L("shared_photos")).tag(true)
            }
            .pickerStyle(.segmented)
            .listRowSeparator(.hidden)
            if let folders {
                if folders.isEmpty {
                    NoPhotos().listRowSeparator(.hidden)
                }
                ForEach(folders, id: \.self) { folder in
                    let name = folder.path.isEmpty ? L("loose_files") : folder.path
                    Button {
                        model.open(.photos(
                            title: name,
                            filter: photoFilter(
                                scope: shared ? .shared : .mine, directory: folder.directoryId, folder: folder.path
                            ),
                            album: nil
                        ))
                    } label: {
                        HStack(spacing: 12) {
                            HolderCover(cover: folder.cover, corner: 8).frame(width: 56, height: 56)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(name).lineLimit(1).truncationMode(.head)
                                Text(L("photo_count", Int(folder.count)))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 0)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            } else {
                SkeletonLines(count: 6)
                    .listRowInsets(EdgeInsets())
                    .listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain)
        .task(id: Asked(shared: shared, version: model.photosVersion)) {
            let fresh = try? await bridge.photoFolders(shared: shared)
            if !Task.isCancelled {
                folders = fresh ?? []
            }
        }
        .onChange(of: shared) {
            folders = nil
        }
    }
}

/// Where photos were taken, the place with most first.
private struct PhotoPlaces: View {
    @EnvironmentObject private var model: AppModel
    @State private var places: [PhotoPlace]?

    var body: some View {
        ScrollView {
            if places?.isEmpty == true {
                NoPhotos()
            }
            LazyVGrid(columns: holders, spacing: 12) {
                if let places {
                    ForEach(places, id: \.id) { place in
                        HolderCard(cover: place.cover, name: place.name, count: Int(place.count)) {
                            model.open(.photos(title: place.name, filter: photoFilter(place: place.id), album: nil))
                        }
                    }
                } else {
                    ForEach(0..<6, id: \.self) { _ in
                        SkeletonCard(ratio: 1)
                    }
                }
            }
            .padding(16)
        }
        .task(id: model.photosVersion) {
            let fresh = try? await bridge.photoPlaces()
            if !Task.isCancelled {
                places = fresh ?? []
            }
        }
    }
}

/// Asks for a name, in an alert over the page. It takes no room: show it
/// while a name is wanted (`if renames { NameDialog(…) }`, in a
/// `.background` say) and stop showing it in `onClose`.
struct NameDialog: View {
    let title: String
    let initial: String
    let done: String
    let onClose: () -> Void
    var label: String = L("album_name")
    let onDone: (String) -> Void

    @State private var shown = false
    @State private var name = ""

    var body: some View {
        Color.clear
            .frame(width: 0, height: 0)
            .alert(title, isPresented: $shown) {
                TextField(label, text: $name)
                Button(done) {
                    let named = name.trimmingCharacters(in: .whitespacesAndNewlines)
                    onClose()
                    if !named.isEmpty {
                        onDone(named)
                    }
                }
                .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Button(L("cancel"), role: .cancel, action: onClose)
            }
            .onAppear {
                name = initial
                shown = true
            }
    }
}

/// Asks whether something that cannot be taken back is meant, in an alert
/// over the page. Shown and closed as `NameDialog` is.
struct ConfirmDialog: View {
    let title: String
    let about: String
    let done: String
    let onClose: () -> Void
    let onDone: () -> Void

    @State private var shown = false

    var body: some View {
        Color.clear
            .frame(width: 0, height: 0)
            .alert(title, isPresented: $shown) {
                Button(done, role: .destructive) {
                    onClose()
                    onDone()
                }
                Button(L("cancel"), role: .cancel, action: onClose)
            } message: {
                Text(about)
            }
            .onAppear { shown = true }
    }
}

/// The albums the user may add photos to, to choose one of; or a new one.
/// A sheet over the page, shown and closed as `NameDialog` is.
struct AlbumPicker: View {
    @EnvironmentObject private var model: AppModel
    let onClose: () -> Void
    let onChosen: (String) -> Void

    @State private var shown = false

    var body: some View {
        Color.clear
            .frame(width: 0, height: 0)
            .sizedSheet(isPresented: $shown, onDismiss: onClose) {
                AlbumList(onClose: { shown = false }, onChosen: onChosen)
                    .environmentObject(model)
                    .presentationDetents([.medium, .large])
            }
            .onAppear { shown = true }
    }
}

/// What the sheet of `AlbumPicker` holds.
private struct AlbumList: View {
    @EnvironmentObject private var model: AppModel
    let onClose: () -> Void
    let onChosen: (String) -> Void

    @State private var albums: [PhotoAlbum] = []
    @State private var makes = false
    @State private var name = ""

    var body: some View {
        NavigationStack {
            List {
                Button {
                    name = ""
                    makes = true
                } label: {
                    Label(L("new_album"), systemImage: "plus")
                }
                ForEach(albums, id: \.id) { album in
                    Button {
                        onClose()
                        onChosen(album.id)
                    } label: {
                        HStack(spacing: 12) {
                            HolderCover(cover: album.cover, corner: 6).frame(width: 40, height: 40)
                            Text(album.name).foregroundStyle(Color.pageText)
                            Spacer(minLength: 0)
                        }
                        .contentShape(Rectangle())
                    }
                }
            }
            .navigationTitle(L("add_to_album"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel"), action: onClose)
                }
            }
            .alert(L("new_album"), isPresented: $makes) {
                TextField(L("album_name"), text: $name)
                Button(L("create")) {
                    let named = name.trimmingCharacters(in: .whitespacesAndNewlines)
                    if named.isEmpty {
                        return
                    }
                    let chosen = onChosen
                    onClose()
                    model.act {
                        let made = try await bridge.createPhotoAlbum(name: named)
                        chosen(made.id)
                    }
                }
                .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Button(L("cancel"), role: .cancel) {}
            }
        }
        .task(id: model.photosVersion) {
            albums = ((try? await bridge.photoAlbums()) ?? []).filter(\.canContribute)
        }
    }
}
