import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#endif

/// Who the folders of the photos are for: one user, everybody or nobody.
struct PhotoFoldersScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var folders: [PhotoFolderOwner]?
    @State private var users: [AdminUser] = []
    @State private var failed: String?

    /// How "everybody" is written where a user is chosen.
    private let everybody = "*"

    var body: some View {
        Group {
            if let folders {
                form(folders)
            } else if let failed {
                ContentUnavailableView(
                    L("diag_no_answer"), systemImage: "exclamationmark.triangle", description: Text(failed)
                )
            } else {
                ScrollView { SkeletonTexts(count: 4) }
            }
        }
        .navigationTitle(SettingsPart.photoFolders.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            users = (try? await bridge.adminUsers()) ?? []
            do {
                folders = try await bridge.photoFolderOwners()
            } catch {
                failed = said(error)
            }
        }
    }

    private func form(_ folders: [PhotoFolderOwner]) -> some View {
        Form {
            SwiftUI.Section {
                if folders.isEmpty {
                    Text(L("mng_no_photo_folders")).foregroundStyle(.secondary)
                }
                ForEach(folders, id: \.id) { folder in
                    row(folder)
                }
            } footer: {
                Text(L("mng_photo_folders_about"))
            }
        }
    }

    @ViewBuilder
    private func row(_ folder: PhotoFolderOwner) -> some View {
        let name = folder.name.isEmpty ? L("mng_loose_photos") : folder.name
        let about = [folder.place, LP("mng_photos", Int(folder.photos))].joined(separator: " • ")
        if let album = folder.album {
            // The folder of an album belongs to who the album belongs to.
            VStack(alignment: .leading, spacing: 2) {
                Text(name).lineLimit(2)
                Text(about + " • " + L("mng_folder_of_album", album))
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        } else {
            Picker(selection: Binding(
                get: { folder.forAll ? everybody : (folder.ownerId ?? "") },
                set: { give(folder, to: $0) }
            )) {
                Text(L("mng_nobody")).tag("")
                Text(L("mng_everybody")).tag(everybody)
                ForEach(users, id: \.id) { user in
                    Text(user.name ?? user.email ?? user.id).tag(user.id)
                }
                // Who it belongs to, when the server does not list them.
                if let owner = folder.ownerId, !users.contains(where: { $0.id == owner }) {
                    Text(folder.ownerName ?? owner).tag(owner)
                }
            } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).lineLimit(2)
                    Text(about).font(.footnote).foregroundStyle(.secondary)
                }
            }
        }
    }

    private func give(_ folder: PhotoFolderOwner, to chosen: String) {
        model.act {
            let changed = try await bridge.setPhotoFolderOwner(
                folder: folder.id,
                user: chosen.isEmpty || chosen == everybody ? nil : chosen,
                forAll: chosen == everybody
            )
            if let at = folders?.firstIndex(where: { $0.id == folder.id }) {
                folders?[at] = changed
            }
            model.photosVersion += 1
        }
    }
}

/// The directories of the libraries, to have one checked for files that
/// are gone.
struct DirectoryCheckScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var directories: [ServerDirectory]?
    @State private var failed: String?

    var body: some View {
        Form {
            SwiftUI.Section {
                if let directories {
                    if directories.isEmpty {
                        Text(L("mng_no_directories")).foregroundStyle(.secondary)
                    }
                    ForEach(directories, id: \.id) { directory in
                        Button {
                            model.act {
                                let started = try await bridge.checkMissingFiles(
                                    node: directory.node, directory: directory.id
                                )
                                model.say(L(started ? "diag_checking" : "diag_checking_already"))
                            }
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(directory.name).foregroundStyle(Color.primary)
                                Text(directory.about).font(.footnote).foregroundStyle(Color.secondary)
                            }
                        }
                    }
                } else if let failed {
                    Text(failed).foregroundStyle(.secondary)
                } else {
                    SkeletonTexts(count: 4).listRowInsets(EdgeInsets())
                }
            } footer: {
                Text(L("mng_check_directory_about"))
            }
        }
        .navigationTitle(SettingsPart.directoryCheck.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            do {
                directories = try await bridge.serverDirectories(library: nil)
            } catch {
                failed = said(error)
            }
        }
    }
}

// MARK: Sending files into a library

/// How far the files are that are being sent into a library.
struct LibraryUpload: Hashable {
    /// What is sent, as the server will call it.
    var name: String
    /// The upload as the server knows it, and the node that takes it.
    var session: String
    var node: String?
    /// How far it is, as a sentence and from 0 to 1.
    var text = ""
    var fraction = 0.0
    /// Why it stopped, when it did: it can go on from there.
    var failed: String?
    /// Whether the user asked to stop it.
    var stopping = false
}

/// What the user chose to send: one folder with all in it, or some files.
struct UploadSource {
    var folder: URL?
    var files: [URL] = []

    var isEmpty: Bool { folder == nil && files.isEmpty }

    /// What it is called before the user says otherwise.
    var name: String {
        if let folder {
            return folder.lastPathComponent
        }
        return files.first?.deletingPathExtension().lastPathComponent ?? ""
    }

    /// Where the file of an entry is on this device.
    func url(of entry: String) -> URL? {
        if let folder {
            return folder.appendingPathComponent(entry)
        }
        return files.first { $0.lastPathComponent == entry }
    }

    /// The files there are to send, each with its place in what was chosen.
    func entries() async throws -> [UploadEntry] {
        if let folder {
            return try await bridge.localUploadEntries(path: folder.path)
        }
        return files.map { file in
            let size = (try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
            return UploadEntry(path: file.lastPathComponent, size: UInt64(max(size, 0)))
        }
    }

    /// The files outside the app may only be read between these two.
    func hold() -> [URL] {
        (folder.map { [$0] } ?? files).filter { $0.startAccessingSecurityScopedResource() }
    }

    static func release(_ held: [URL]) {
        held.forEach { $0.stopAccessingSecurityScopedResource() }
    }
}

extension AppModel {
    /// Has the server take the files of `plan` and sends them, one piece
    /// after another, whatever page shows.
    func sendToLibrary(_ plan: UploadPlan, from source: UploadSource) {
        if libraryUpload != nil {
            return
        }
        let name = plan.name ?? source.name
        libraryUpload = LibraryUpload(name: name, session: "", node: plan.node, text: L("mng_up_starting"))
        Task {
            do {
                let session = try await bridge.startUpload(plan: plan)
                libraryUpload?.session = session.id
                await send(session, from: source)
            } catch {
                libraryUpload = nil
                if !(error is CancellationError) {
                    NSLog("girens: %@", String(describing: error))
                    say(said(error))
                }
            }
        }
    }

    /// Goes on with an upload that stopped half way, where the server is.
    func resumeLibraryUpload(from source: UploadSource) {
        guard let upload = libraryUpload, upload.failed != nil else { return }
        libraryUpload?.failed = nil
        Task {
            do {
                let session = try await bridge.uploadSession(node: upload.node, session: upload.session)
                await send(session, from: source)
            } catch {
                libraryUpload?.failed = said(error)
            }
        }
    }

    /// Stops the upload: what was sent of unfinished files is thrown away.
    func stopLibraryUpload() {
        guard let upload = libraryUpload else { return }
        if upload.failed == nil {
            // The loop that sends sees this and stops the upload itself.
            libraryUpload?.stopping = true
            return
        }
        libraryUpload = nil
        Task { try? await bridge.stopUpload(node: upload.node, session: upload.session) }
    }

    private func send(_ session: UploadSession, from source: UploadSource) async {
        // Also for a while after the app left the screen.
        #if os(iOS)
        var background = UIBackgroundTaskIdentifier.invalid
        background = UIApplication.shared.beginBackgroundTask(withName: "library-upload") {
            UIApplication.shared.endBackgroundTask(background)
            background = .invalid
        }
        defer {
            if background != .invalid {
                UIApplication.shared.endBackgroundTask(background)
            }
        }
        #endif
        let held = source.hold()
        defer { UploadSource.release(held) }
        let node = libraryUpload?.node
        let files = session.files
        let all = files.reduce(UInt64(0)) { $0 + $1.size }
        var sent = files.reduce(UInt64(0)) { $0 + ($1.open ? min($1.received, $1.size) : $1.size) }
        var closed = files.filter { !$0.open }.count
        func tell() {
            libraryUpload?.text = bridge.uploadProgressText(
                filesDone: UInt32(closed), files: UInt32(files.count), bytesDone: sent, bytes: all
            )
            libraryUpload?.fraction = all > 0 ? Double(sent) / Double(all) : 0
        }
        tell()
        do {
            for file in files where file.open {
                guard let url = source.url(of: file.path) else {
                    throw UploadFailure.missing(file.path)
                }
                var at = min(file.received, file.size)
                // The server says where a file goes on; one that stays where
                // it is would be sent for ever.
                var stuck = 0
                while at < file.size {
                    if libraryUpload?.stopping == true {
                        try? await bridge.stopUpload(node: node, session: session.id)
                        libraryUpload = nil
                        say(L("mng_up_stopped"))
                        return
                    }
                    let length = min(file.piece, file.size - at)
                    let piece = try await bridge.localUploadPiece(
                        path: url.path, entry: file.path, offset: at, length: length
                    )
                    let now = min(
                        try await bridge.uploadPiece(
                            node: node, session: session.id, file: file.id, offset: at, piece: piece
                        ),
                        file.size
                    )
                    if now <= at {
                        stuck += 1
                        if stuck > 3 {
                            throw UploadFailure.stuck(file.path)
                        }
                    } else {
                        stuck = 0
                    }
                    sent = sent - min(sent, at) + now
                    at = now
                    tell()
                }
                try await bridge.finishUploadFile(node: node, session: session.id, file: file.id)
                closed += 1
                tell()
            }
            libraryUpload = nil
            // The server looks at each file as it lands: the libraries changed.
            refreshLibrary()
            say(LP("mng_up_done", files.count))
        } catch {
            NSLog("girens: the upload stopped: %@", String(describing: error))
            libraryUpload?.failed = said(error)
        }
    }
}

/// Why an upload stopped that the server did not refuse.
private enum UploadFailure: LocalizedError {
    case missing(String), stuck(String)

    var errorDescription: String? {
        switch self {
        case .missing(let path): return L("mng_up_file_gone", path)
        case .stuck(let path): return L("mng_up_stuck", path)
        }
    }
}

/// Sends a folder or some files into a library: where it goes, what the
/// server would make of every file, and how far it is.
struct LibraryUploadScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var directories: [ServerDirectory]?
    @State private var failed: String?
    @State private var directory: ServerDirectory?
    @State private var source = UploadSource()
    @State private var entries: [UploadEntry] = []
    @State private var name = ""
    @State private var under = ""
    @State private var withoutFolder = false
    @State private var overwrite = false
    @State private var preview: UploadPreview?
    @State private var previewFailed: String?
    @State private var busy = false
    /// What the picker lets the user choose: a folder, or files.
    @State private var picksFolder = true
    @State private var picks = false

    /// What is asked of the server, or nothing while something is missing.
    private var plan: UploadPlan? {
        guard let directory, !entries.isEmpty else { return nil }
        let named = name.trimmingCharacters(in: .whitespacesAndNewlines)
        // Loose files need a folder to land in; a folder may be left out.
        if !withoutFolder && named.isEmpty {
            return nil
        }
        return UploadPlan(
            directory: directory.id, node: directory.node, under: under,
            name: withoutFolder ? nil : named, overwrite: overwrite, entries: entries
        )
    }

    var body: some View {
        Form {
            if let upload = model.libraryUpload {
                running(upload)
            } else {
                target
                chosen
                if !source.isEmpty {
                    where_
                    looked
                }
            }
        }
        .navigationTitle(SettingsPart.libraryUpload.title)
        .navigationBarTitleDisplayMode(.inline)
        .fileImporter(
            isPresented: $picks, allowedContentTypes: picksFolder ? [.folder] : [.item],
            allowsMultipleSelection: !picksFolder
        ) { result in
            if case .success(let urls) = result, !urls.isEmpty {
                choose(urls)
            }
        }
        .task {
            do {
                // Photos are sent from the photos, each to who made it.
                directories = try await bridge.serverDirectories(library: nil).filter { $0.kind != "PHOTO" }
            } catch {
                failed = said(error)
            }
        }
    }

    /// The upload that runs, with how far it is.
    @ViewBuilder
    private func running(_ upload: LibraryUpload) -> some View {
        SwiftUI.Section {
            VStack(alignment: .leading, spacing: 6) {
                Text(upload.name).lineLimit(2)
                ProgressView(value: min(max(upload.fraction, 0), 1))
                Text(upload.text).font(.footnote).foregroundStyle(.secondary).monospacedDigit()
            }
            if let failed = upload.failed {
                Label(failed, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                if !source.isEmpty {
                    Button(L("mng_up_go_on")) { model.resumeLibraryUpload(from: source) }
                }
            }
            Button(L("mng_up_stop"), role: .destructive) { model.stopLibraryUpload() }
                .disabled(upload.stopping)
        } footer: {
            Text(L(upload.failed == nil ? "mng_up_running_about" : "mng_up_failed_about"))
        }
    }

    /// The directories of the libraries, to choose where it goes.
    private var target: some View {
        SwiftUI.Section {
            if let directories {
                if directories.isEmpty {
                    Text(L("mng_no_directories")).foregroundStyle(.secondary)
                }
                ForEach(directories, id: \.id) { one in
                    Button {
                        directory = one
                        preview = nil
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(one.name).foregroundStyle(one.writable ? Color.primary : Color.secondary)
                                Text(one.about).font(.footnote).foregroundStyle(Color.secondary)
                            }
                            Spacer(minLength: 8)
                            if directory?.id == one.id {
                                Image(systemName: "checkmark").fontWeight(.semibold)
                            }
                        }
                        .contentShape(Rectangle())
                    }
                    .disabled(!one.writable)
                    .accessibilityAddTraits(directory?.id == one.id ? .isSelected : [])
                }
            } else if let failed {
                Text(failed).foregroundStyle(.secondary)
            } else {
                SkeletonTexts(count: 4).listRowInsets(EdgeInsets())
            }
        } header: {
            Text(L("mng_up_to"))
        }
    }

    /// What is sent, and the buttons to choose it.
    private var chosen: some View {
        SwiftUI.Section {
            if !source.isEmpty {
                let size = entries.reduce(UInt64(0)) { $0 + $1.size }
                LabeledContent(source.folder?.lastPathComponent ?? LP("mng_up_files_chosen", source.files.count)) {
                    Text(
                        LP("mng_up_files_count", entries.count) + " • "
                            + ByteCountFormatter.string(fromByteCount: Int64(size), countStyle: .file)
                    )
                }
            }
            Button(L("mng_up_choose_folder")) {
                picksFolder = true
                picks = true
            }
            Button(L("mng_up_choose_files")) {
                picksFolder = false
                picks = true
            }
        } header: {
            Text(L("mng_up_what"))
        } footer: {
            Text(L("mng_up_what_about"))
        }
    }

    /// Where in the directory it lands.
    private var where_: some View {
        SwiftUI.Section {
            if source.folder != nil {
                Toggle(isOn: Binding(get: { withoutFolder }, set: {
                    withoutFolder = $0
                    preview = nil
                })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L("mng_up_without_folder"))
                        Text(L("mng_up_without_folder_about")).font(.footnote).foregroundStyle(.secondary)
                    }
                }
            }
            if !withoutFolder {
                LabeledContent(L("mng_up_name")) {
                    TextField(L("mng_up_name"), text: Binding(get: { name }, set: {
                        name = $0
                        preview = nil
                    }))
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
                    .autocorrectionDisabled()
                }
            }
            LabeledContent(L("mng_up_under")) {
                TextField(L("mng_up_under_hint"), text: Binding(get: { under }, set: {
                    under = $0
                    preview = nil
                }))
                .labelsHidden()
                .multilineTextAlignment(.trailing)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            }
            Toggle(isOn: Binding(get: { overwrite }, set: {
                overwrite = $0
                preview = nil
            })) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(L("mng_up_overwrite"))
                    Text(L("mng_up_overwrite_about")).font(.footnote).foregroundStyle(.secondary)
                }
            }
        } header: {
            Text(L("mng_up_where"))
        } footer: {
            Text(L("mng_up_under_about"))
        }
    }

    /// What the server makes of it, and the button that sends it.
    @ViewBuilder
    private var looked: some View {
        SwiftUI.Section {
            Button(L("mng_up_preview")) { look() }
                .disabled(plan == nil || busy)
            if busy {
                ProgressView().frame(maxWidth: .infinity)
            }
            if let previewFailed {
                Label(previewFailed, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            if let preview {
                Text(preview.summary).fontWeight(.semibold)
                Button(L("mng_up_send")) {
                    if let plan {
                        model.sendToLibrary(plan, from: source)
                    }
                }
                .disabled(preview.count == 0 || plan == nil)
            }
        } footer: {
            if directory == nil {
                Text(L("mng_up_choose_directory"))
            }
        }
        if let preview {
            // What is left out or cannot be stored first: that is what to look at.
            let problems = preview.files.filter { $0.tone != .good }
            let taken = preview.files.filter { $0.tone == .good }
            ReportSections(sections: [
                ReportSection(title: L("mng_up_folders"), lines: preview.folders),
                ReportSection(title: L("mng_up_left_out"), lines: problems),
                ReportSection(title: L("mng_up_taken"), lines: taken),
            ].filter { !$0.lines.isEmpty })
        }
    }

    private func choose(_ urls: [URL]) {
        var picked = UploadSource()
        if picksFolder {
            picked.folder = urls[0]
        } else {
            picked.files = urls
        }
        source = picked
        name = picked.name
        withoutFolder = false
        preview = nil
        previewFailed = nil
        entries = []
        Task {
            let held = picked.hold()
            defer { UploadSource.release(held) }
            do {
                entries = try await picked.entries()
            } catch {
                previewFailed = said(error)
            }
        }
    }

    private func look() {
        guard let plan, !busy else { return }
        busy = true
        preview = nil
        previewFailed = nil
        Task {
            do {
                preview = try await bridge.uploadPreview(plan: plan)
            } catch {
                previewFailed = said(error)
            }
            busy = false
        }
    }
}
