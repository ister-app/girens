import SwiftUI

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
                ToolbarItem(placement: .bottomBar) {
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
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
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
                            RoundedRectangle(cornerRadius: 8).strokeBorder(Color.accentColor, lineWidth: 3)
                        }
                    }
                if !about.isEmpty {
                    Text(about)
                        .font(.caption2)
                        .foregroundStyle(choice.selected ? Color.accentColor : Color.secondary)
                        .lineLimit(1)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(busy)
        .accessibilityAddTraits(choice.selected ? .isSelected : [])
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
