import SwiftUI

extension AppModel {
    /// What plays in place of this device now, if anything does: a
    /// Chromecast or another player.
    var target: RemoteTarget? {
        remote?.targets.first { $0.chosen }
    }

    /// The name of where what the player shows plays, when that is not
    /// here: what was chosen to play on, or the player of a session whose
    /// controls were taken.
    var elsewhere: String? {
        guard let state = remote else {
            return nil
        }
        if let target {
            return target.name
        }
        guard let steered = state.steered else {
            return nil
        }
        return state.sessions.first { $0.id == steered }.flatMap { $0.deviceName ?? $0.userName }
    }
}

/// `ANDROID` as `Android`.
func platformName(_ platform: String) -> String? {
    if platform.trimmingCharacters(in: .whitespaces).isEmpty {
        return nil
    }
    let lower = platform.lowercased()
    // The names Apple writes in a way of their own.
    if let written = ["ios": "iOS", "ipados": "iPadOS", "macos": "macOS", "tvos": "tvOS"][lower] {
        return written
    }
    return lower.prefix(1).uppercased() + lower.dropFirst()
}

/// The cast button, the same wherever it stands: an outline while this
/// device plays, filled and in the colour that stands out while a
/// Chromecast or another player does. On a page of the app it leads to all
/// of it: what plays elsewhere and what there is to play on. Over the
/// player it opens the list to choose from, or what is connected.
struct CastButton: View {
    @EnvironmentObject private var model: AppModel
    var page = false
    /// Whether the list is open, for controls that leave by themselves:
    /// the button is theirs, and the list would go with it.
    var shown: Binding<Bool>?
    @State private var open = false

    var body: some View {
        let on = model.elsewhere != nil
        let open = shown ?? $open
        Button {
            if page {
                model.open(.settings(part: .nowPlaying))
            } else {
                open.wrappedValue = true
            }
        } label: {
            Image(systemName: on ? "tv.fill" : "tv.badge.wifi")
                .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(L("cast_to"))
        .sheet(isPresented: open) {
            // Not the white of the player it is opened over.
            CastSheet().environmentObject(model).tint(girensYellow)
        }
    }
}

/// Where it plays, when that is not here: said where the player has room
/// for it, and a way to what is connected.
struct CastingPill: View {
    @EnvironmentObject private var model: AppModel
    let name: String
    @State private var open = false

    var body: some View {
        Button {
            open = true
        } label: {
            Label(L("cast_playing_on", name), systemImage: "tv.fill")
                .font(.footnote.weight(.semibold))
                .lineLimit(1)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                // The player is dark and its tint white: the yellow is named,
                // with dark letters on it.
                .background(girensYellowOnDark, in: Capsule())
                .foregroundStyle(.black)
        }
        .buttonStyle(.plain)
        .sheet(isPresented: $open) {
            // Not the white of the player it is opened over.
            CastSheet().environmentObject(model).tint(girensYellow)
        }
    }
}

/// What there is to play on, over the player. Connected, it tells where,
/// what plays there and how loud, with the two ways out; otherwise the
/// Chromecasts and the other players to choose from.
struct CastSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var volume: Double?

    var body: some View {
        let chosen = model.elsewhere
        NavigationStack {
            List {
                if let chosen {
                    SwiftUI.Section {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(model.playing?.item.title ?? L("cast_connected_idle"))
                                .lineLimit(2)
                            Text(L("cast_stop_explained")).font(.footnote).foregroundStyle(.secondary)
                        }
                        HStack(spacing: 12) {
                            Image(systemName: "speaker.wave.2.fill").foregroundStyle(.secondary)
                            Slider(
                                value: Binding(
                                    get: { volume ?? Double(model.player?.volume ?? 50) },
                                    set: { volume = $0 }
                                ),
                                in: 0...100
                            ) { editing in
                                guard !editing, let volume else {
                                    return
                                }
                                model.act { try await bridge.setVolume(volume: Int32(volume)) }
                            }
                            .accessibilityLabel(L("volume"))
                        }
                    } header: {
                        Label(chosen, systemImage: "tv.fill")
                    }
                    // Two ways out: it plays on there, or it goes on here.
                    SwiftUI.Section {
                        Button(L("cast_disconnect")) {
                            dismiss()
                            model.act { try await bridge.leaveThere() }
                        }
                        if model.playing != nil {
                            Button(L("bring_here")) {
                                dismiss()
                                model.act { try await bridge.playHere() }
                            }
                        }
                    }
                } else {
                    let targets = model.remote?.targets ?? []
                    if targets.isEmpty {
                        Searching()
                    }
                    TargetList(targets: targets)
                }
            }
            .navigationTitle(chosen ?? L("cast_to"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("close")) { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
        // The Chromecasts on the network are looked for while this is shown.
        .onAppear { CastFinder.shared.start() }
        .onDisappear { CastFinder.shared.stop() }
    }
}

/// That what to play on is still looked for.
struct Searching: View {
    var body: some View {
        HStack(spacing: 12) {
            ProgressView()
            Text(L("cast_searching")).foregroundStyle(.secondary)
        }
    }
}

/// What there is to play on, as the lines of a list: each with the button
/// that connects to it or lets go of it. Connecting takes a moment: the
/// line tells so, and the others wait for it.
struct TargetList: View {
    @EnvironmentObject private var model: AppModel
    let targets: [RemoteTarget]
    @State private var busy: String?

    var body: some View {
        ForEach(targets, id: \.id) { target in
            TargetLine(target: target, busy: busy == target.id, enabled: busy == nil) {
                let (id, chosen) = (target.id, target.chosen)
                busy = id
                Task {
                    // The core tells what went wrong. Letting go leaves it playing there.
                    if chosen {
                        try? await bridge.leaveThere()
                    } else {
                        try? await bridge.playOnTarget(targetId: id)
                    }
                    busy = nil
                }
            }
        }
        // The other way out: what plays there goes on here.
        if targets.contains(where: \.chosen) && model.playing != nil {
            Button(L("bring_here")) {
                model.act { try await bridge.playHere() }
            }
            .disabled(busy != nil)
        }
    }
}

/// Something to play on, with the button that connects to it, or lets go of it.
private struct TargetLine: View {
    let target: RemoteTarget
    let busy: Bool
    let enabled: Bool
    let onPress: () -> Void

    /// What kind of thing it is: a Chromecast by its model, a player by what it runs on.
    private var kind: String {
        if target.kind == .receiver {
            return target.detail.trimmingCharacters(in: .whitespaces).isEmpty ? "Chromecast" : target.detail
        }
        return ["Girens", platformName(target.detail)].compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        let on = target.chosen
        let receiver = target.kind == .receiver
        HStack(spacing: 14) {
            Image(systemName: receiver ? (on ? "tv.fill" : "tv") : "laptopcomputer.and.iphone")
                .font(.callout)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                .frame(width: 40, height: 40)
                .background(Color(.tertiarySystemFill), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(target.name).foregroundStyle(Color.primary).lineLimit(1)
                Text(busy && !on ? L("cast_connecting") : on ? L("cast_connected") : kind)
                    .font(.footnote)
                    .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            if busy {
                ProgressView()
            } else if on {
                Button(L("cast_disconnect"), action: onPress)
                    .buttonStyle(.bordered)
                    .disabled(!enabled)
            } else {
                Button(L("cast_connect"), action: onPress)
                    .buttonStyle(.borderedProminent)
                    .disabled(!enabled)
            }
        }
    }
}
