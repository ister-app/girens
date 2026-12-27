import SwiftUI

extension AppModel {
    /// The Chromecast that plays in place of this device now, if one does.
    var receiver: RemoteReceiver? {
        remote?.receivers.first { $0.chosen }
    }
}

/// The cast button, the same wherever it stands: an outline while this
/// device plays, filled and in the colour that stands out while a
/// Chromecast does. It opens the list to choose from, or what is connected.
struct CastButton: View {
    @EnvironmentObject private var model: AppModel
    @State private var open = false

    var body: some View {
        let on = model.receiver != nil
        Button {
            open = true
        } label: {
            Image(systemName: on ? "tv.fill" : "tv.badge.wifi")
                .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(L("cast_to"))
        .sheet(isPresented: $open) {
            CastSheet().environmentObject(model)
        }
    }
}

/// Where it plays, when that is not here: said where the player has room
/// for it, and a way to what is connected.
struct CastingPill: View {
    @EnvironmentObject private var model: AppModel
    let receiver: RemoteReceiver
    @State private var open = false

    var body: some View {
        Button {
            open = true
        } label: {
            Label(L("cast_playing_on", receiver.name), systemImage: "tv.fill")
                .font(.footnote.weight(.semibold))
                .lineLimit(1)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(.tint, in: Capsule())
                .foregroundStyle(.white)
        }
        .buttonStyle(.plain)
        .sheet(isPresented: $open) {
            CastSheet().environmentObject(model)
        }
    }
}

/// The Chromecasts to play on. Connected, it tells which one, what it
/// plays and how loud, with the way out; otherwise the ones to choose from.
struct CastSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var volume: Double?

    var body: some View {
        NavigationStack {
            List {
                if let receiver = model.receiver {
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
                        Label(receiver.name, systemImage: "tv.fill")
                    }
                    SwiftUI.Section {
                        Button(L("cast_stop"), role: .destructive) {
                            dismiss()
                            model.act { try await bridge.leaveReceiver() }
                        }
                    }
                } else {
                    let receivers = model.remote?.receivers ?? []
                    if receivers.isEmpty {
                        HStack(spacing: 12) {
                            ProgressView()
                            Text(L("cast_searching")).foregroundStyle(.secondary)
                        }
                    }
                    ForEach(receivers, id: \.id) { receiver in
                        ReceiverLine(receiver: receiver)
                    }
                }
            }
            .navigationTitle(model.receiver?.name ?? L("cast_to"))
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

/// A Chromecast, with the button that connects to it, or lets go of it.
/// Connecting takes a moment: the line tells so.
struct ReceiverLine: View {
    @EnvironmentObject private var model: AppModel
    let receiver: RemoteReceiver
    @State private var busy = false

    var body: some View {
        let on = receiver.chosen
        HStack(spacing: 14) {
            Image(systemName: on ? "tv.fill" : "tv")
                .font(.callout)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                .frame(width: 40, height: 40)
                .background(Color(.tertiarySystemFill), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(receiver.name).foregroundStyle(Color.primary).lineLimit(1)
                let under = busy && !on ? L("cast_connecting") : on ? L("cast_connected") : receiver.model
                if !under.isEmpty {
                    Text(under)
                        .font(.footnote)
                        .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                        .lineLimit(1)
                }
            }
            Spacer(minLength: 8)
            if busy {
                ProgressView()
            } else if on {
                Button(L("cast_disconnect")) { act { try await bridge.leaveReceiver() } }
                    .buttonStyle(.bordered)
            } else {
                Button(L("cast_connect")) {
                    let id = receiver.id
                    act { try await bridge.playOnReceiver(receiverId: id) }
                }
                .buttonStyle(.borderedProminent)
            }
        }
    }

    private func act(_ work: @escaping () async throws -> Void) {
        busy = true
        Task {
            // The core tells what went wrong.
            try? await work()
            busy = false
        }
    }
}
