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

/// What plays on the server now, to take over the controls of, and under
/// it what there is to play on: the Chromecasts and the other players of
/// the user that are on. Players that are off are with the devices in the
/// settings.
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
        return List {
            SwiftUI.Section {
                if sessions.isEmpty {
                    NothingThere(text: L("nothing_playing")).padding(.vertical, 24)
                }
                ForEach(sessions, id: \.id) { session in
                    SessionCard(state: state, session: session)
                }
            }
            SwiftUI.Section(L("play_on_heading")) {
                if state.targets.isEmpty {
                    Searching()
                }
                TargetList(targets: state.targets)
            }
        }
    }
}

/// Buttons side by side, on a next line where the page is too narrow for them.
private struct ButtonFlow: Layout {
    var spacing: CGFloat = 8

    private func place(_ subviews: Subviews, in width: CGFloat) -> (size: CGSize, at: [CGPoint]) {
        var at: [CGPoint] = []
        var (x, y, line, widest): (CGFloat, CGFloat, CGFloat, CGFloat) = (0, 0, 0, 0)
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0 && x + size.width > width {
                x = 0
                y += line + spacing
                line = 0
            }
            at.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x - spacing)
        }
        return (CGSize(width: widest, height: y + line), at)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        place(subviews, in: proposal.width ?? .infinity).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let at = place(subviews, in: bounds.width).at
        for (subview, point) in zip(subviews, at) {
            // The size it was measured at, and no wider than the row: left
            // to itself a button with a picture stands its text on end.
            let size = subview.sizeThatFits(.unspecified)
            subview.place(
                at: CGPoint(x: bounds.minX + point.x, y: bounds.minY + point.y),
                proposal: ProposedViewSize(width: min(size.width, bounds.width), height: size.height)
            )
        }
    }
}

/// Something that plays elsewhere: its cover, what and where it is, how
/// far it is, and a button to pause it without opening it. A tap takes its
/// controls: the player here then shows it, and what is pressed there is
/// done where it plays. Under it what else can be done with it.
private struct SessionCard: View {
    @EnvironmentObject private var model: AppModel
    let state: RemoteState
    let session: RemoteSession

    /// What it plays: the entry of the queue of its player that plays.
    @State private var item: Item?
    @State private var shares = false

    private var following: Bool { state.following == session.id }
    private var steered: Bool { state.steered == session.id }

    /// Who may control this session of the user, whatever goes for the others.
    private var shared: Bool { session.ownUser && model.account?.kind == .ister }

    private func take() {
        let (id, steered) = (session.id, steered)
        model.act {
            if !steered {
                try await bridge.steer(sessionId: id)
            }
            model.playerOpen = true
        }
    }

    private func send(_ control: RemoteControl) {
        let id = session.id
        model.act { try await bridge.remoteControl(sessionId: id, control: control) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 14) {
                about
                if session.controllable {
                    Button {
                        send(session.paused ? .play : .pause)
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
            // What a server cannot do is not there, rather than greyed out.
            if state.canFollow || session.canFetch || steered || shared || session.controllable {
                actions
            }
        }
        .padding(.vertical, 4)
        .task(id: [session.id, session.title ?? ""]) {
            item = await playing(of: session.id)
        }
        .sizedSheet(isPresented: $shares) {
            SessionSharingDialog(id: session.id).environmentObject(model)
        }
    }

    @ViewBuilder
    private var about: some View {
        let line = HStack(spacing: 14) {
            SessionCover(item: item)
                .frame(width: 64, height: 64)
                .clipShape(RoundedRectangle(cornerRadius: 10))
            VStack(alignment: .leading, spacing: 2) {
                Text(session.title ?? "").font(.headline).lineLimit(1)
                if let subtitle = item?.subtitle {
                    Text(subtitle).font(.subheadline).lineLimit(1)
                }
                Text(session.about).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                if following || steered {
                    Text(L(following ? "watching_along_here" : "steered_here"))
                        .font(.footnote.weight(.medium))
                        .foregroundStyle(.tint)
                }
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
        if session.controllable {
            line
                .contentShape(Rectangle())
                .onTapGesture { take() }
                .accessibilityAddTraits(.isButton)
                .accessibilityAction { take() }
        } else {
            line
        }
    }

    private var actions: some View {
        ButtonFlow {
            if state.canFollow {
                Button(L(following ? "stop_watching_along" : "watch_along")) {
                    let (id, following) = (session.id, following)
                    model.act {
                        if following {
                            try await bridge.stopFollowing()
                        } else {
                            try await bridge.follow(sessionId: id)
                        }
                    }
                }
            }
            // Hands the controls back; it plays on where it plays.
            if steered {
                Button(L("cast_disconnect")) {
                    model.act { try await bridge.leaveThere() }
                }
            }
            if session.canFetch {
                Button(L("bring_here")) {
                    let (id, steered) = (session.id, steered)
                    model.act {
                        // What is steered is let go of as it comes here.
                        if steered {
                            try await bridge.playHere()
                        } else {
                            try await bridge.fetch(sessionId: id)
                        }
                    }
                }
            }
            if shared {
                Button(L("session_sharing")) { shares = true }
            }
            if session.controllable {
                Button(role: .destructive) {
                    send(.stop)
                } label: {
                    Label(L("stop"), systemImage: "stop.fill").labelStyle(.titleAndIcon).lineLimit(1).fixedSize()
                }
            }
        }
        .buttonStyle(.bordered)
        .controlSize(.small)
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
