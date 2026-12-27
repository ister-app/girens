import SwiftUI

extension RemoteSession {
    /// Who plays what where, in a line.
    fileprivate var about: String {
        [userName, deviceName].compactMap { $0 }.joined(separator: " · ")
    }

    /// How far it is, from 0 to 1; `nil` where its player tells no length.
    fileprivate var progress: Double? {
        guard let duration = durationMs, duration > 0 else { return nil }
        return min(1, max(0, Double(positionMs) / Double(duration)))
    }
}

/// `ANDROID` as `Android`.
private func platformName(_ platform: String) -> String? {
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

/// The cover of what a session plays, or a note where its player tells none.
private struct SessionCover: View {
    let item: Item?

    var body: some View {
        if let item {
            Cover(item: item)
        } else {
            ZStack {
                Color(.tertiarySystemFill)
                Image(systemName: "play.fill").foregroundStyle(.secondary)
            }
        }
    }
}

/// A small round mark with a word behind it: green for what is on, grey for what is not.
private struct Status: View {
    let on: Bool
    let text: String

    var body: some View {
        HStack(spacing: 6) {
            Circle().fill(on ? Color.green : Color(.systemGray3)).frame(width: 8, height: 8)
            Text(text).font(.footnote).foregroundStyle(.secondary)
        }
    }
}

/// That there is nothing to show, under a picture of what would be.
private struct NothingThere: View {
    let text: String

    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: "laptopcomputer.and.iphone")
                .font(.largeTitle)
                .imageScale(.large)
                .foregroundStyle(.tertiary)
            Text(text).multilineTextAlignment(.center).foregroundStyle(.secondary)
        }
        .padding(.horizontal, 32)
        .frame(maxWidth: .infinity)
    }
}

/// What plays on the server now, to take over the controls of, and the
/// other players of the user.
struct NowPlayingScreen: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Group {
            if let state = model.remote, state.available {
                list(state)
            } else {
                NothingThere(text: L("no_remote")).frame(maxHeight: .infinity)
            }
        }
        .navigationTitle(SettingsPart.nowPlaying.title)
        .navigationBarTitleDisplayMode(.inline)
        // The Chromecasts on the network are looked for while this is shown.
        .onAppear { CastFinder.shared.start() }
        .onDisappear { CastFinder.shared.stop() }
    }

    private func list(_ state: RemoteState) -> some View {
        let sessions = state.sessions.filter { !$0.own }
        // This device first, then the others that are on.
        let devices = state.devices.sorted { one, other in
            if one.own != other.own {
                return one.own
            }
            return one.online && !other.online
        }
        return List {
            SwiftUI.Section {
                if sessions.isEmpty {
                    NothingThere(text: L("nothing_playing")).padding(.vertical, 24)
                }
                ForEach(sessions, id: \.id) { session in
                    SessionCard(session: session, following: state.following == session.id)
                }
            }
            if !devices.isEmpty {
                SwiftUI.Section(L("devices")) {
                    ForEach(devices, id: \.id) { device in
                        DeviceLine(device: device)
                    }
                }
            }
            // They play in place of this device, whatever the server.
            if !state.receivers.isEmpty {
                SwiftUI.Section("Chromecast") {
                    ForEach(state.receivers, id: \.id) { receiver in
                        ReceiverLine(receiver: receiver)
                    }
                }
            }
        }
    }
}

/// A Chromecast, with the button that has it play, or this device again.
private struct ReceiverLine: View {
    @EnvironmentObject private var model: AppModel
    let receiver: RemoteReceiver

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: "tv")
                .font(.callout)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(.secondary)
                .frame(width: 40, height: 40)
                .background(Color(.tertiarySystemFill), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(receiver.name).foregroundStyle(Color.primary).lineLimit(1)
                if !receiver.model.isEmpty {
                    Text(receiver.model).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 8)
            if receiver.chosen {
                Button(L("play_here")) { model.act { try await bridge.leaveReceiver() } }
                    .buttonStyle(.borderedProminent)
            } else {
                Button(L("play_there")) {
                    let id = receiver.id
                    model.act { try await bridge.playOnReceiver(receiverId: id) }
                }
                .buttonStyle(.bordered)
            }
        }
    }
}

/// Something that plays elsewhere: its cover, what and where it is, how
/// far it is, and a button to pause it without opening it.
private struct SessionCard: View {
    @EnvironmentObject private var model: AppModel
    let session: RemoteSession
    let following: Bool

    /// What it plays: the entry of the queue of its player that plays.
    @State private var item: Item?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 14) {
                HStack(spacing: 14) {
                    SessionCover(item: item)
                        .frame(width: 64, height: 64)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(session.title ?? "").font(.headline).lineLimit(1)
                        if let subtitle = item?.subtitle {
                            Text(subtitle).font(.subheadline).lineLimit(1)
                        }
                        Text(session.about).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                        if following {
                            Text(L("watching_along_here")).font(.footnote.weight(.medium)).foregroundStyle(.tint)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
                .onTapGesture { model.open(.remote(session: session.id)) }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isButton)
                .accessibilityAction { model.open(.remote(session: session.id)) }
                if session.controllable {
                    Button {
                        model.act {
                            try await bridge.remoteControl(
                                sessionId: session.id, control: session.paused ? .play : .pause
                            )
                        }
                    } label: {
                        Image(systemName: session.paused ? "play.fill" : "pause.fill")
                            .frame(width: 40, height: 40)
                            .background(Color(.tertiarySystemFill), in: Circle())
                    }
                    .buttonStyle(.borderless)
                    .accessibilityLabel(L(session.paused ? "play" : "pause"))
                } else if session.paused {
                    Image(systemName: "pause.fill")
                        .foregroundStyle(.secondary)
                        .accessibilityLabel(L("pause"))
                }
            }
            if let progress = session.progress {
                ProgressLine(value: progress)
            }
        }
        .padding(.vertical, 4)
        .task(id: [session.id, session.title ?? ""]) {
            item = await playing(of: session.id)
        }
    }
}

/// What the player of a session plays now, when it tells.
@MainActor
private func playing(of session: String) async -> Item? {
    guard let queue = try? await bridge.sessionQueue(sessionId: session), let at = queue.playing else {
        return nil
    }
    return Int(at) < queue.items.count ? queue.items[Int(at)] : nil
}

/// A player of the user: what it is called, whether it is on, and what it is.
private struct DeviceLine: View {
    let device: RemoteDevice

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: "laptopcomputer.and.iphone")
                .font(.callout)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(.secondary)
                .frame(width: 40, height: 40)
                .background(Color(.tertiarySystemFill), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(device.name).foregroundStyle(Color.primary).lineLimit(1)
                HStack(spacing: 0) {
                    Status(on: device.online, text: L(device.online ? "online" : "offline"))
                    if let platform = platformName(device.platform) {
                        Text(" · " + platform).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
            }
            Spacer(minLength: 8)
            if device.own {
                Text(L("this_device"))
                    .font(.caption.weight(.medium))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(Color(.secondarySystemFill), in: Capsule())
            }
        }
    }
}

/// The other players of the user that are on, to choose one of. Shown in
/// a `.sheet`: it brings its own bar with the title.
struct DeviceDialog: View {
    @EnvironmentObject private var model: AppModel
    let title: String
    let onClose: () -> Void
    let onChosen: (RemoteDevice) -> Void

    var body: some View {
        let devices = (model.remote?.devices ?? []).filter { !$0.own && $0.online }
        NavigationStack {
            List {
                if devices.isEmpty {
                    Text(L("nothing_playing")).foregroundStyle(.secondary)
                }
                ForEach(devices, id: \.id) { device in
                    Button {
                        onClose()
                        onChosen(device)
                    } label: {
                        DeviceLine(device: device).contentShape(Rectangle())
                    }
                }
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel"), action: onClose)
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}

/// A slider from 0 to `upTo` that shows `value` until a finger drags it,
/// and tells where the finger let go. With `length` it writes under it
/// where it stands and how long the whole is.
private struct DragSlider: View {
    let value: Double
    let upTo: Double
    let enabled: Bool
    var length: Int64?
    let onDone: (Double) -> Void

    @State private var dragged: Double?

    private var shown: Double {
        min(upTo, max(0, dragged ?? value))
    }

    var body: some View {
        VStack(spacing: 2) {
            Slider(
                value: Binding(get: { shown }, set: { dragged = $0 }),
                in: 0...max(upTo, 1),
                onEditingChanged: { editing in
                    if !editing, let at = dragged {
                        onDone(at)
                        dragged = nil
                    }
                }
            )
            .disabled(!enabled)
            if let length {
                HStack {
                    Text(clock(Int64(shown)))
                    Spacer()
                    Text(clock(length))
                }
                .font(.caption)
                .monospacedDigit()
                .foregroundStyle(.secondary)
            }
        }
    }
}

/// The controls of what plays elsewhere: the sound stays where it plays,
/// what is pressed here is done there. Laid out like the player of this
/// device: the cover, what it is, how far, the buttons, then the queue.
struct RemoteScreen: View {
    @EnvironmentObject private var model: AppModel
    let id: String

    /// What its player has in its queue: the one that plays gives the cover.
    @State private var queue: SessionQueue?
    @State private var shares = false

    private var session: RemoteSession? {
        model.remote?.sessions.first { $0.id == id }
    }

    var body: some View {
        Group {
            if let state = model.remote, let session {
                page(state, session)
            } else {
                NothingThere(text: L("nothing_playing")).frame(maxHeight: .infinity)
            }
        }
        .navigationTitle(session?.deviceName ?? L("now_playing"))
        .navigationBarTitleDisplayMode(.inline)
        .task(id: [id, session?.title ?? ""]) {
            queue = try? await bridge.sessionQueue(sessionId: id)
        }
        .sizedSheet(isPresented: $shares) {
            SessionSharingDialog(id: id).environmentObject(model)
        }
    }

    private func send(_ control: RemoteControl) {
        model.act { try await bridge.remoteControl(sessionId: id, control: control) }
    }

    private func page(_ state: RemoteState, _ session: RemoteSession) -> some View {
        let items = queue?.items ?? []
        let playing = queue?.playing.map { Int($0) }
        let item = playing.flatMap { $0 < items.count ? items[$0] : nil }
        return ScrollView {
            VStack(spacing: 0) {
                SessionCover(item: item)
                    .aspectRatio(1, contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: 20))
                    .frame(maxWidth: 300)
                    .padding(.horizontal, 32)
                Text(session.title ?? "")
                    .font(.title2.bold())
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
                    .padding(.top, 20)
                if let subtitle = item?.subtitle {
                    Text(subtitle)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .lineLimit(1)
                        .padding(.top, 2)
                }
                // Where it plays and for whom, set apart as what this page is about.
                Label(session.about, systemImage: "laptopcomputer.and.iphone")
                    .font(.subheadline.weight(.medium))
                    .lineLimit(1)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .background(Color(.secondarySystemFill), in: Capsule())
                    .padding(.top, 12)
                if session.followers > 0 {
                    Text(L("watching_along", Int(session.followers)))
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .padding(.top, 6)
                }
                if let duration = session.durationMs, duration > 0 {
                    DragSlider(
                        value: Double(session.positionMs),
                        upTo: Double(duration),
                        enabled: session.controllable,
                        length: Int64(duration)
                    ) { at in
                        send(.seek(positionMs: UInt64(max(0, at))))
                    }
                    .padding(.top, 12)
                }
                if session.controllable {
                    controls(session)
                }
                actions(state, session)
                if items.count > 1 {
                    queued(items, playing: playing, controllable: session.controllable)
                }
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 24)
            .padding(.vertical, 16)
            .frame(maxWidth: .infinity)
        }
        .toolbar {
            // Who may control this session of the user, whatever goes for the others.
            if session.ownUser && model.account?.kind == .ister {
                ToolbarItem(placement: .primaryAction) {
                    Button {
                        shares = true
                    } label: {
                        Label(L("session_sharing"), systemImage: "person.2")
                    }
                }
            }
        }
    }

    /// The buttons of its player, and how loud it is where it tells.
    @ViewBuilder
    private func controls(_ session: RemoteSession) -> some View {
        HStack {
            Spacer()
            Button {
                send(.previous)
            } label: {
                Image(systemName: "backward.fill").font(.title).frame(width: 56, height: 56)
            }
            .accessibilityLabel(L("previous"))
            Spacer()
            Button {
                send(session.paused ? .play : .pause)
            } label: {
                Image(systemName: session.paused ? "play.fill" : "pause.fill")
                    .font(.largeTitle)
                    .frame(width: 72, height: 72)
                    .background(girensYellow.opacity(0.18), in: Circle())
            }
            .accessibilityLabel(L(session.paused ? "play" : "pause"))
            Spacer()
            Button {
                send(.next)
            } label: {
                Image(systemName: "forward.fill").font(.title).frame(width: 56, height: 56)
            }
            .accessibilityLabel(L("next"))
            Spacer()
        }
        .padding(.top, 8)
        if let volume = session.volume {
            HStack(spacing: 12) {
                Image(systemName: "speaker.wave.2.fill")
                    .foregroundStyle(.secondary)
                    .accessibilityLabel(L("volume"))
                DragSlider(value: Double(volume), upTo: 100, enabled: true) { at in
                    send(.volume(volume: Int32(at)))
                }
            }
            .padding(.top, 8)
        }
    }

    /// What else can be done with it.
    @ViewBuilder
    private func actions(_ state: RemoteState, _ session: RemoteSession) -> some View {
        VStack(spacing: 8) {
            if state.canFollow {
                let following = state.following == id
                Button {
                    model.act {
                        if following {
                            try await bridge.stopFollowing()
                        } else {
                            try await bridge.follow(sessionId: id)
                        }
                    }
                } label: {
                    Text(L(following ? "stop_watching_along" : "watch_along")).frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
            }
            if session.canFetch {
                Button {
                    model.act { try await bridge.fetch(sessionId: id) }
                } label: {
                    Text(L("bring_here")).frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }
            if session.controllable {
                Button(role: .destructive) {
                    send(.stop)
                } label: {
                    Label(L("stop"), systemImage: "stop.fill").frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered)
            }
        }
        .controlSize(.large)
        .padding(.top, 16)
    }

    /// The queue of its player: a tap goes there.
    private func queued(_ items: [Item], playing: Int?, controllable: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(L("queue")).font(.headline).padding(.top, 24).padding(.bottom, 8)
            VStack(spacing: 0) {
                ForEach(Array(items.enumerated()), id: \.offset) { index, entry in
                    let plays = playing == index
                    Button {
                        model.act { try await bridge.sessionSkipTo(sessionId: id, index: UInt32(index)) }
                    } label: {
                        HStack(spacing: 12) {
                            Cover(item: entry)
                                .frame(width: 44, height: 44)
                                .clipShape(RoundedRectangle(cornerRadius: 6))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(entry.title).fontWeight(plays ? .bold : .regular).lineLimit(1)
                                if let subtitle = entry.subtitle {
                                    Text(subtitle).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                                }
                            }
                            Spacer(minLength: 8)
                            if let duration = entry.durationMs {
                                Text(clock(Int64(duration)))
                                    .font(.footnote)
                                    .monospacedDigit()
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(plays ? Color(.secondarySystemFill) : Color.clear)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(!controllable || plays)
                    if index < items.count - 1 {
                        Divider().padding(.leading, 68)
                    }
                }
            }
            .background(Color(.secondarySystemGroupedBackground))
            .clipShape(RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Color(.separator)))
        }
    }
}

/// Who may control one session: as the settings say, everyone, nobody but
/// the user, or the people that are ticked.
private struct SessionSharingDialog: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    let id: String

    @State private var people: [SharePerson] = []
    /// What was chosen is not told back: the dialog starts at what the settings say.
    @State private var scope: ControlScope?
    @State private var chosen: [String] = []

    var body: some View {
        NavigationStack {
            Form {
                SwiftUI.Section {
                    SettingsChoice(title: L("session_sharing_default"), selected: scope == nil) { scope = nil }
                    SettingsChoice(title: L("session_sharing_everyone"), selected: scope == .everyone) {
                        scope = .everyone
                    }
                    SettingsChoice(title: L("session_sharing_nobody"), selected: scope == .nobody) {
                        scope = .nobody
                    }
                    if !people.isEmpty {
                        SettingsChoice(title: L("session_sharing_people"), selected: scope == .people) {
                            scope = .people
                        }
                    }
                    if scope == .people {
                        ForEach(people, id: \.id) { person in
                            SettingsTick(title: person.name, ticked: chosen.contains(person.id)) {
                                if chosen.contains(person.id) {
                                    chosen.removeAll { $0 == person.id }
                                } else {
                                    chosen.append(person.id)
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle(L("session_sharing"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel")) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("save")) {
                        let (scope, people) = (scope, chosen)
                        dismiss()
                        model.act {
                            try await bridge.setSessionSharing(sessionId: id, scope: scope, people: people)
                        }
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .task {
            people = (try? await bridge.sharingSettings())?.people ?? []
        }
    }
}

/// The sessions there are, to add an item to the queue of one.
struct SessionPicker: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    var body: some View {
        let sessions = (model.remote?.sessions ?? []).filter { !$0.own }
        NavigationStack {
            List {
                if sessions.isEmpty {
                    Text(L("nothing_playing")).foregroundStyle(.secondary)
                }
                ForEach(sessions, id: \.id) { session in
                    Button {
                        model.addsToSession = nil
                        model.act {
                            try await bridge.addToSession(sessionId: session.id, itemId: item.id)
                            model.say(L("added_to_session"))
                        }
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(session.title ?? "").foregroundStyle(Color.primary).lineLimit(1)
                            Text(session.about).font(.footnote).foregroundStyle(Color.secondary)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                }
            }
            .navigationTitle(L("add_to_session"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel")) { model.addsToSession = nil }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
