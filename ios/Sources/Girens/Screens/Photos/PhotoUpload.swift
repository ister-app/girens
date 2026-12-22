import AVFoundation
import CoreTransferable
import ImageIO
import Photos
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

extension View {
    /// Has the page choose photos and videos of this device while `shown`
    /// is set, to send to the photos of the user, into `album` when one is
    /// named. The pictures are chosen with the picker of iOS, which hands
    /// over only what is chosen: the app asks for no access to the rest.
    func rememberPhotoAdder(shown: Binding<Bool>, album: String?) -> some View {
        modifier(PhotoAdder(shown: shown, album: album))
    }
}

private struct PhotoAdder: ViewModifier {
    @EnvironmentObject private var model: AppModel
    @Binding var shown: Bool
    let album: String?
    @State private var chosen: [PhotosPickerItem] = []

    func body(content: Content) -> some View {
        content
            .photosPicker(
                isPresented: $shown,
                selection: $chosen,
                maxSelectionCount: 100,
                matching: .any(of: [.images, .videos]),
                // As the camera made them, not made into another kind of file.
                preferredItemEncoding: .current,
                photoLibrary: .shared()
            )
            .onChange(of: chosen) {
                if chosen.isEmpty {
                    return
                }
                let items = chosen
                chosen = []
                model.uploadPhotos(items, album: album)
            }
    }
}

/// Shows how far the photos are that are being sent; nothing when none
/// are. A line in the page: sending goes on whatever the user does.
struct UploadProgress: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        if let uploading = model.uploading {
            VStack(alignment: .leading, spacing: 6) {
                Text(L("uploading_photos", min(uploading.done + 1, uploading.total), uploading.total))
                    .font(.footnote)
                    .monospacedDigit()
                ProgressView(value: Double(uploading.done), total: Double(max(uploading.total, 1)))
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.secondPageBackground)
        }
    }
}

/// Where the files wait that are on their way to the server.
func uploadFolder() -> URL {
    ownFolder(.cachesDirectory).appendingPathComponent("upload")
}

/// A file to send, copied out of what the picker handed over: the core
/// reads files, and it reads this one twice, once for its hash and once to
/// send it.
private struct PickedFile: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .movie) { received in try PickedFile(copying: received.file) }
        FileRepresentation(importedContentType: .image) { received in try PickedFile(copying: received.file) }
    }

    /// What the picker hands over is gone when it has done so.
    init(copying file: URL) throws {
        let folder = uploadFolder().appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        url = folder.appendingPathComponent(file.lastPathComponent)
        try FileManager.default.copyItem(at: file, to: url)
    }
}

private struct Unreadable: Error {}

/// When the photo in `file` was taken, as the camera wrote it in the file.
func takenPhoto(_ file: URL) -> Date? {
    guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
          let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
          let exif = properties[kCGImagePropertyExifDictionary] as? [CFString: Any],
          let written = exif[kCGImagePropertyExifDateTimeOriginal] as? String else {
        return nil
    }
    let format = DateFormatter()
    format.locale = Locale(identifier: "en_US_POSIX")
    // The time of where it was taken, when the camera wrote where that was.
    if let offset = exif[kCGImagePropertyExifOffsetTimeOriginal] as? String {
        format.dateFormat = "yyyy:MM:dd HH:mm:ssxxx"
        if let date = format.date(from: written + offset) {
            return date
        }
    }
    format.dateFormat = "yyyy:MM:dd HH:mm:ss"
    return format.date(from: written)
}

/// When the video in `file` was made, as the camera wrote it in the file.
func takenVideo(_ file: URL) async -> Date? {
    guard let written = try? await AVURLAsset(url: file).load(.creationDate) else { return nil }
    return try? await written.load(.dateValue)
}

/// The name and the day of a photo as the library of the device has them,
/// when the user lets the app see the library: the backup asks for that,
/// adding photos does not.
@MainActor
private func inLibrary(_ item: PhotosPickerItem) -> (name: String?, taken: Date?) {
    let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
    guard status == .authorized || status == .limited, let id = item.itemIdentifier,
          let asset = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else {
        return (nil, nil)
    }
    return (PHAssetResource.assetResources(for: asset).first?.originalFilename, asset.creationDate)
}

/// Sends `chosen` one after the other and tells how that went.
@MainActor
func upload(_ chosen: [PhotosPickerItem], album: String?, onProgress: (Uploading) -> Void) async -> String {
    var added = 0
    var known = 0
    var failed = 0
    for (index, item) in chosen.enumerated() {
        onProgress(Uploading(done: index, total: chosen.count))
        var copy: URL?
        do {
            guard let picked = try await item.loadTransferable(type: PickedFile.self) else {
                throw Unreadable()
            }
            copy = picked.url
            let library = inLibrary(item)
            var taken = library.taken
            if taken == nil {
                taken = takenPhoto(picked.url)
            }
            if taken == nil {
                taken = await takenVideo(picked.url)
            }
            let sent = try await bridge.uploadPhoto(
                path: picked.url.path,
                name: library.name ?? picked.url.lastPathComponent,
                takenMs: taken.map { Int64($0.timeIntervalSince1970 * 1000) },
                album: album
            )
            switch sent {
            case .added: added += 1
            case .duplicate: known += 1
            }
        } catch {
            NSLog("girens: a photo was not sent: %@", String(describing: error))
            failed += 1
        }
        if let copy {
            try? FileManager.default.removeItem(at: copy.deletingLastPathComponent())
        }
    }
    return [
        added > 0 ? LP("photos_added", added) : nil,
        known > 0 ? LP("photos_known", known) : nil,
        failed > 0 ? LP("photos_failed", failed) : nil,
    ].compactMap { $0 }.joined(separator: " · ")
}

extension AppModel {
    /// Sends photos and videos of this device to the photos of the user.
    func uploadPhotos(_ chosen: [PhotosPickerItem], album: String?) {
        if uploading != nil || chosen.isEmpty {
            return
        }
        uploading = Uploading(done: 0, total: chosen.count)
        Task {
            // Also for a while after the app left the screen.
            #if os(iOS)
            var background = UIBackgroundTaskIdentifier.invalid
            background = UIApplication.shared.beginBackgroundTask(withName: "photo-upload") {
                UIApplication.shared.endBackgroundTask(background)
                background = .invalid
            }
            #endif
            let said = await upload(chosen, album: album) { self.uploading = $0 }
            uploading = nil
            photosVersion += 1
            say(said)
            #if os(iOS)
            if background != .invalid {
                UIApplication.shared.endBackgroundTask(background)
            }
            #endif
        }
    }
}

#if os(macOS)
extension AppModel {
    /// Sends files that were dropped on the photos to the photos of the user.
    func uploadFiles(_ files: [URL], album: String?) {
        if uploading != nil || files.isEmpty {
            return
        }
        uploading = Uploading(done: 0, total: files.count)
        Task {
            var added = 0
            var known = 0
            var failed = 0
            for (index, file) in files.enumerated() {
                uploading = Uploading(done: index, total: files.count)
                let reachable = file.startAccessingSecurityScopedResource()
                defer {
                    if reachable {
                        file.stopAccessingSecurityScopedResource()
                    }
                }
                do {
                    var taken = takenPhoto(file)
                    if taken == nil {
                        taken = await takenVideo(file)
                    }
                    let sent = try await bridge.uploadPhoto(
                        path: file.path,
                        name: file.lastPathComponent,
                        takenMs: taken.map { Int64($0.timeIntervalSince1970 * 1000) },
                        album: album
                    )
                    switch sent {
                    case .added: added += 1
                    case .duplicate: known += 1
                    }
                } catch {
                    NSLog("girens: a photo was not sent: %@", String(describing: error))
                    failed += 1
                }
            }
            uploading = nil
            photosVersion += 1
            say([
                added > 0 ? LP("photos_added", added) : nil,
                known > 0 ? LP("photos_known", known) : nil,
                failed > 0 ? LP("photos_failed", failed) : nil,
            ].compactMap { $0 }.joined(separator: " · "))
        }
    }
}
#endif
