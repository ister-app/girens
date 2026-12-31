import SwiftUI
import UniformTypeIdentifiers

/// The largest picture the server takes.
private let largestPicture = 20 * 1024 * 1024

/// The milliseconds of a place in a video that is typed as `1:02:03`,
/// `2:03` or a number of seconds; nothing for what is none of these.
func positionMs(of typed: String) -> UInt64? {
    let parts = typed.trimmingCharacters(in: .whitespaces).split(separator: ":", omittingEmptySubsequences: false)
    guard (1...3).contains(parts.count) else { return nil }
    var seconds = 0.0
    for part in parts {
        guard let value = Double(part.replacingOccurrences(of: ",", with: ".")), value >= 0 else { return nil }
        seconds = seconds * 60 + value
    }
    return UInt64(seconds * 1000)
}

/// The pictures there are for the cover or the background of an item, for
/// who runs the server to choose the one that shows: first the ones the
/// server has, then what the source of its description offers besides.
struct ArtworkSheet: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    @State private var background = false
    /// Counts up to ask again, after a choice.
    @State private var asked = 0
    @State private var choices: [ArtworkChoice]?
    @State private var busy = false
    /// Choosing a picture of this device to send.
    @State private var picks = false
    /// Asking where in the video the picture is taken.
    @State private var frames = false
    @State private var position = ""
    /// The picture that is asked about before it is removed.
    @State private var removes: ArtworkChoice?

    private struct Asking: Hashable {
        var background: Bool
        var asked: Int
    }

    /// A cover is as tall as its kind has it; a background is wide.
    private var shape: CGFloat {
        if background {
            return 16.0 / 9.0
        }
        if item.kind == .album || item.kind == .artist || item.id.hasPrefix("podcast-") {
            return 1
        }
        return 2.0 / 3.0
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Picker(L("choose_artwork"), selection: Binding(
                    get: { background },
                    set: {
                        background = $0
                        asked = 0
                    }
                )) {
                    Text(L("artwork_cover")).tag(false)
                    Text(L("artwork_background")).tag(true)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 16)
                .padding(.vertical, 8)
                found
            }
            .navigationTitle(item.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("close")) { model.choosesArtwork = nil }
                }
                ToolbarItem(placement: .cancellationAction) {
                    Menu {
                        Button {
                            picks = true
                        } label: {
                            Label(L("mng_art_upload"), systemImage: "square.and.arrow.up")
                        }
                        if bridge.hasFrameArtwork(item: item.id) {
                            Button {
                                position = ""
                                frames = true
                            } label: {
                                Label(L("mng_art_frame"), systemImage: "film")
                            }
                        }
                    } label: {
                        Label(L("mng_art_add"), systemImage: "plus")
                    }
                    .disabled(busy)
                }
                ToolbarItem(placement: .belowPage) {
                    if (choices ?? []).contains(where: \.selected) {
                        Button(L("artwork_automatic")) {
                            let id = item.id
                            let background = background
                            change { try await bridge.resetArtwork(item: id, background: background) }
                        }
                        .disabled(busy)
                    }
                }
            }
        }
        .presentationDetents([.large])
        .fileImporter(isPresented: $picks, allowedContentTypes: [.jpeg, .png, .webP]) { result in
            if case .success(let file) = result {
                send(file)
            }
        }
        .alert(L("mng_art_frame"), isPresented: $frames) {
            TextField(L("mng_art_frame_hint"), text: $position)
            Button(L("mng_art_take")) {
                guard let at = positionMs(of: position) else {
                    model.say(L("mng_art_frame_wrong"))
                    return
                }
                let id = item.id
                let background = background
                change { try await bridge.frameArtwork(item: id, background: background, positionMs: at) }
            }
            Button(L("cancel"), role: .cancel) {}
        } message: {
            Text(L("mng_art_frame_about"))
        }
        .alert(
            L("mng_art_remove"), isPresented: Binding(get: { removes != nil }, set: { if !$0 { removes = nil } }),
            presenting: removes
        ) { choice in
            Button(L("remove"), role: .destructive) {
                change { try await bridge.deleteArtwork(key: choice.key) }
            }
            Button(L("cancel"), role: .cancel) {}
        } message: { _ in
            Text(L("mng_art_remove_about"))
        }
        .task(id: Asking(background: background, asked: asked)) {
            if asked == 0 {
                choices = nil
            }
            do {
                choices = try await bridge.artwork(item: item.id, background: background)
            } catch is CancellationError {
                return
            } catch {
                model.say(said(error))
                choices = []
            }
            busy = false
        }
    }

    @ViewBuilder
    private var found: some View {
        if let choices {
            if choices.isEmpty {
                Text(L("artwork_none"))
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .padding(32)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: background ? 150 : 100), spacing: 10, alignment: .top)],
                        spacing: 12
                    ) {
                        ForEach(choices, id: \.key) { choice in
                            card(choice)
                        }
                    }
                    .padding(16)
                }
            }
        } else {
            ScrollView {
                LazyVGrid(
                    columns: [GridItem(.adaptive(minimum: background ? 150 : 100), spacing: 10, alignment: .top)],
                    spacing: 12
                ) {
                    ForEach(0..<6, id: \.self) { _ in
                        VStack(alignment: .leading, spacing: 6) {
                            Bone(corner: 8).aspectRatio(shape, contentMode: .fit)
                            Bone().frame(width: 64, height: 10)
                        }
                    }
                }
                .padding(16)
            }
            .scrollDisabled(true)
        }
    }

    /// Changes which picture shows, and asks what there is again.
    private func change(_ what: @escaping () async throws -> Void) {
        if busy {
            return
        }
        busy = true
        model.act {
            do {
                try await what()
                model.changed()
            } catch {
                asked += 1
                throw error
            }
            asked += 1
        }
    }

    /// Sends a picture of this device to show for the item.
    private func send(_ file: URL) {
        let reachable = file.startAccessingSecurityScopedResource()
        defer {
            if reachable {
                file.stopAccessingSecurityScopedResource()
            }
        }
        guard let bytes = try? Data(contentsOf: file) else {
            model.say(L("mng_art_unreadable"))
            return
        }
        if bytes.count > largestPicture {
            model.say(L("mng_art_too_large"))
            return
        }
        let type = UTType(filenameExtension: file.pathExtension)
        let mime = type?.preferredMIMEType ?? "image/jpeg"
        let id = item.id
        let background = background
        change { try await bridge.uploadArtwork(item: id, background: background, mime: mime, bytes: bytes) }
    }

    private func card(_ choice: ArtworkChoice) -> some View {
        let state = choice.selected ? L("artwork_chosen") : choice.stored ? L("artwork_on_server") : nil
        var size: String?
        if let width = choice.width, let height = choice.height {
            size = "\(width) × \(height)"
        }
        let parts: [String?] = [state, size, choice.language]
        let about = parts.compactMap { $0 }.joined(separator: " · ")
        return Button {
            let id = item.id
            let background = background
            change { try await bridge.chooseArtwork(item: id, background: background, key: choice.key) }
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                picture(choice)
                    .aspectRatio(shape, contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                    .overlay {
                        if choice.selected {
                            RoundedRectangle(cornerRadius: 8).strokeBorder(girensYellow, lineWidth: 3)
                        }
                    }
                if !about.isEmpty {
                    Text(about)
                        .font(.caption2)
                        .foregroundStyle(choice.selected ? girensYellow : Color.secondary)
                        .lineLimit(1)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(busy)
        .accessibilityAddTraits(choice.selected ? .isSelected : [])
        // Only what who runs the server added can be removed again.
        .overlay(alignment: .topTrailing) {
            if choice.added {
                Button {
                    removes = choice
                } label: {
                    Image(systemName: "trash.circle.fill")
                        .font(.title2)
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(.white, .black.opacity(0.6))
                        .padding(4)
                }
                .buttonStyle(.plain)
                .disabled(busy)
                .accessibilityLabel(L("mng_art_remove"))
            }
        }
        .contextMenu {
            if choice.added {
                Button(role: .destructive) {
                    removes = choice
                } label: {
                    Label(L("mng_art_remove"), systemImage: "trash")
                }
            }
        }
    }

    @ViewBuilder
    private func picture(_ choice: ArtworkChoice) -> some View {
        if choice.stored {
            Picture(id: item.id, key: choice.url)
        } else {
            OfferedPicture(address: choice.url)
        }
    }
}

/// A picture from elsewhere on the web that is offered for an item: shown
/// as it is there, over a secure connection only.
private struct OfferedPicture: View {
    let address: String

    var body: some View {
        Color(.secondarySystemFill).overlay {
            if address.hasPrefix("https://"), let url = URL(string: address) {
                AsyncImage(url: url) { phase in
                    if let image = phase.image {
                        image.resizable().aspectRatio(contentMode: .fill)
                    }
                }
            }
        }
        .clipped()
    }
}
