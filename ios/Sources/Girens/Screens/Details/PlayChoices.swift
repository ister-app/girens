import SwiftUI

/// What a film or an episode plays with, chosen before it starts: which of
/// its files, which sound and which subtitles. Each is a button that opens a
/// menu with the one in use ticked. Where there is one file or one sound it
/// is told as well, so that its quality shows, as bare words that are no
/// button: nothing can be done with them.
struct PlayChoices: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    @State private var versions: [PlayChoice] = []
    /// Counted up after each choice, to ask what is chosen now.
    @State private var asked = 0

    /// What the player chose of this item while it plays: asked again when
    /// that changes.
    private var playing: String {
        guard let state = model.player, state.current?.id == item.id else { return "" }
        let chosen = (state.audioStreams + state.subtitleStreams).filter(\.selected).map(\.id)
        return ([state.versions.first?.id ?? ""] + chosen).joined(separator: ",")
    }

    var body: some View {
        let version = versions.first(where: \.selected) ?? versions.first
        VStack(alignment: .leading, spacing: 8) {
            if let version {
                PlayChoiceLine(
                    icon: "film",
                    name: L("video_version"),
                    chosen: version.title,
                    options: versions.count > 1 ? versions.map { Option(id: $0.id, title: $0.title) } : [],
                    selected: version.id
                ) { id in
                    choose { try await bridge.chooseVersion(item: item.id, version: id) }
                }
                let audio = version.audioStreams
                if let sound = audio.first(where: \.selected) ?? audio.first {
                    PlayChoiceLine(
                        icon: "speaker.wave.2",
                        name: L("audio"),
                        chosen: sound.title,
                        options: audio.count > 1 ? audio.map { Option(id: $0.id, title: $0.title) } : [],
                        selected: sound.id
                    ) { id in
                        choose { try await bridge.chooseAudioStream(item: item.id, version: version.id, stream: id) }
                    }
                }
                let subtitles = version.subtitleStreams
                if !subtitles.isEmpty {
                    let shown = subtitles.first(where: \.selected)
                    PlayChoiceLine(
                        icon: "captions.bubble",
                        name: L("subtitles"),
                        chosen: shown?.title ?? L("none"),
                        // The first line is for none.
                        options: [Option(id: "", title: L("none"))] + subtitles.map { Option(id: $0.id, title: $0.title) },
                        selected: shown?.id ?? ""
                    ) { id in
                        choose {
                            try await bridge.chooseSubtitleStream(
                                item: item.id, version: version.id, stream: id.isEmpty ? nil : id
                            )
                        }
                    }
                }
            }
        }
        .task(id: "\(item.id)|\(asked)|\(playing)") {
            if let found = try? await bridge.playChoices(id: item.id) {
                versions = found
            }
        }
    }

    private func choose(_ change: @escaping () async throws -> Void) {
        model.act {
            try await change()
            asked += 1
        }
    }
}

/// One of the lines to choose from in a menu of `PlayChoices`.
private struct Option: Identifiable {
    let id: String
    let title: String
}

/// One of the things a video plays with: its name small above what is
/// chosen. With `options` it is a button with a menu; without, the same
/// words bare.
private struct PlayChoiceLine: View {
    let icon: String
    let name: String
    let chosen: String
    let options: [Option]
    let selected: String
    let choose: (String) -> Void

    var body: some View {
        if options.isEmpty {
            words
                .accessibilityElement(children: .combine)
        } else {
            Menu {
                Picker(name, selection: Binding(get: { selected }, set: { choose($0) })) {
                    ForEach(options) { option in
                        Text(option.title).tag(option.id)
                    }
                }
                .pickerStyle(.inline)
            } label: {
                words
                    .padding(.vertical, 7)
                    .padding(.leading, 12)
                    .padding(.trailing, 10)
                    .background(.fill.tertiary, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
            }
            .buttonStyle(.plain)
            #if os(macOS)
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            #endif
        }
    }

    private var words: some View {
        HStack(spacing: 10) {
            Image(systemName: icon)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .frame(width: 22)
            VStack(alignment: .leading, spacing: 1) {
                Text(name).font(.caption2).foregroundStyle(.secondary)
                Text(chosen)
                    .font(.subheadline.weight(options.isEmpty ? .regular : .semibold))
                    .foregroundStyle(options.isEmpty ? Color.secondary : Color.primary)
                    .lineLimit(1)
            }
            if !options.isEmpty {
                Image(systemName: "chevron.up.chevron.down")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .padding(.leading, 4)
            }
        }
        // In line with the buttons: the bare words keep the room the
        // button has around its own.
        .padding(.leading, options.isEmpty ? 12 : 0)
    }
}
