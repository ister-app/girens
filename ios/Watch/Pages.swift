import SwiftUI
import WatchKit
import WatchLink

/// A page above the first one.
enum Place: Hashable {
    /// What plays where, to choose which of it to control.
    case sessions
    case queue(session: String)
    /// What the watch carries, to play by itself.
    case carried
    /// What there is to take along.
    case shelf
    /// What is in something of the library; the libraries without one.
    case browse(Entry?)
}

/// The watch: what plays, or why nothing shows.
struct RootPage: View {
    @EnvironmentObject private var store: WatchStore
    @State private var path: [Place] = []
    /// Which of the pages that lie side by side shows.
    @State private var side = Side.playing
    @State private var entered = false

    /// The pages that lie side by side, turned with a finger: what there is
    /// to go on with, what plays, and the library.
    private enum Side: Hashable {
        case home, playing, library
    }

    /// Something was started: it shows.
    private func started() {
        path.removeAll()
        side = .playing
    }

    var body: some View {
        NavigationStack(path: $path) {
            first
                .navigationDestination(for: Place.self) { place in
                    switch place {
                    case .sessions:
                        SessionsPage { started() }
                    case .queue(let session):
                        QueuePage(session: session)
                    case .carried:
                        CarriedPage { started() }
                    case .shelf:
                        ShelfPage { path = [.carried] }
                    case .browse(let entry):
                        BrowsePage(inside: entry, done: { started() }, taken: { path = [.carried] })
                    }
                }
        }
        .overlay(alignment: .bottom) { MessageBar() }
    }

    @ViewBuilder
    private var first: some View {
        let now = store.now
        let notice = store.state.notice(at: now)
        if let notice, notice != .nothingPlays {
            // Without the phone there is still what the watch carries.
            if !store.luggage.isEmpty, notice != .update {
                CarriedPage(notice: notice) { started() }
            } else {
                NoticePage(notice: notice)
            }
        } else {
            let session = store.state.current(at: now)
            TabView(selection: $side) {
                DeckPage(nothingPlays: session == nil) { started() }
                    .tag(Side.home)
                Group {
                    if let session {
                        PlayerPage(session: session)
                    } else {
                        // Nothing to control: something to start is a page away.
                        VStack(spacing: 8) {
                            Image(systemName: "play.slash").font(.title2).foregroundStyle(.secondary)
                            Text(L("nothing_plays")).font(.footnote).multilineTextAlignment(.center)
                        }
                    }
                }
                .tag(Side.playing)
                BrowsePage(inside: nil, done: { started() }, taken: { path = [.carried] })
                    .tag(Side.library)
            }
            .tabViewStyle(.page)
            .onAppear {
                if !entered {
                    entered = true
                    side = session == nil ? .home : .playing
                }
            }
            .onChange(of: session?.id) { before, after in
                // What starts to play shows.
                if before == nil, after != nil {
                    side = .playing
                }
            }
        }
    }
}

/// A sentence for the user, for a few seconds over the bottom of the page.
private struct MessageBar: View {
    @EnvironmentObject private var store: WatchStore

    var body: some View {
        if let message = store.state.message {
            Text(message)
                .font(.footnote)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .frame(maxWidth: .infinity)
                .background(Color(white: 0.2), in: RoundedRectangle(cornerRadius: 12))
                .padding(.horizontal, 4)
                .onTapGesture { store.clearMessage() }
                .accessibilityIdentifier("message")
                .task(id: message) {
                    try? await Task.sleep(nanoseconds: 4_000_000_000)
                    if !Task.isCancelled {
                        store.clearMessage()
                    }
                }
        }
    }
}

/// Why there is nothing to show, and a way to ask again.
private struct NoticePage: View {
    @EnvironmentObject private var store: WatchStore
    let notice: Notice

    private var text: String {
        switch notice {
        case .waiting: return L("watch_waiting")
        case .unreachable: return L("watch_unreachable")
        case .notInstalled: return L("watch_not_installed")
        case .signedOut: return L("watch_signed_out")
        case .update: return L("watch_update")
        case .nothingPlays: return L("nothing_plays")
        }
    }

    private var symbol: String {
        switch notice {
        case .waiting, .nothingPlays: return "iphone"
        case .unreachable: return "iphone.slash"
        case .notInstalled: return "arrow.down.circle"
        case .signedOut: return "person.crop.circle"
        case .update: return "arrow.triangle.2.circlepath"
        }
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 8) {
                if notice == .waiting {
                    ProgressView()
                } else {
                    Image(systemName: symbol).font(.title2).foregroundStyle(.secondary)
                }
                Text(text)
                    .font(.footnote)
                    .multilineTextAlignment(.center)
                    .accessibilityIdentifier("notice")
                if notice != .waiting {
                    Button(L("retry")) {
                        Task { await store.refresh() }
                    }
                    .accessibilityIdentifier("retry")
                }
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 4)
        }
    }
}

// MARK: The player

/// What plays: its name, how far it is and the buttons of a player.
private struct PlayerPage: View {
    @EnvironmentObject private var store: WatchStore
    let session: Session

    /// Whether it is the watch itself that plays.
    private var own: Bool { session.id == WatchState.ownSession }

    var body: some View {
        VStack(spacing: 4) {
            VStack(spacing: 1) {
                Text(session.title)
                    .font(.headline)
                    .lineLimit(2)
                    .minimumScaleFactor(0.85)
                    .multilineTextAlignment(.center)
                    .accessibilityIdentifier("title")
                if store.state.stale, !own {
                    Text(L("watch_out_of_reach"))
                        .font(.caption2)
                        .foregroundStyle(.orange)
                        .lineLimit(1)
                        .accessibilityIdentifier("stale")
                } else if let subtitle = session.subtitle, !subtitle.isEmpty {
                    Text(subtitle).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity)
            Spacer(minLength: 0)
            Progress(session: session.id)
            Buttons(session: session)
            HStack {
                NavigationLink(value: Place.queue(session: session.id)) {
                    Image(systemName: "list.bullet").frame(width: 36, height: 30)
                }
                .disabled(!session.hasQueue)
                .accessibilityLabel(L("queue"))
                .accessibilityIdentifier("queue")
                Spacer(minLength: 0)
                Volume(session: session).frame(height: 30)
                Spacer(minLength: 0)
                // As wide as the button on the other side, to keep the volume
                // in the middle.
                Color.clear.frame(width: 36, height: 30)
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 6)
        .background { Backdrop(session: session) }
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                NavigationLink(value: Place.sessions) {
                    // Dark on the yellow the system gives the button.
                    Image(systemName: own ? "applewatch" : session.here ? "iphone" : "tv").foregroundStyle(.black)
                }
                .accessibilityLabel(own ? L("watch_this_watch") : session.device ?? L("watch_phone"))
                .accessibilityIdentifier("sessions")
            }
        }
    }
}

/// The picture of what plays, dark and out of focus behind the page.
private struct Backdrop: View {
    let session: Session

    var body: some View {
        if let item = session.item, let picture = session.picture {
            Picture(item: item, picture: picture, pixels: 200)
                .blur(radius: 12)
                .overlay(Color.black.opacity(0.6))
                .ignoresSafeArea()
        }
    }
}

/// How far a session is, moving on by itself between the words of the
/// phone. A finger on the bar, or drawn along it, goes to that place.
private struct Progress: View {
    @EnvironmentObject private var store: WatchStore
    let session: String

    /// Where the finger is along the bar, from 0 to 1, while it is on it.
    @State private var finger: Double?

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { time in
            let now = time.date.timeIntervalSince1970
            if let session = store.state.sessions(at: now).first(where: { $0.id == session }) {
                let length = session.durationMs ?? 0
                let seeks = length > 0 && session.controllable
                let position = finger.map { Int64($0 * Double(length)) } ?? session.positionMs
                VStack(spacing: 1) {
                    ProgressView(value: finger ?? session.progress ?? 0)
                        .progressViewStyle(.linear)
                        .tint(girensYellow)
                        .opacity(session.progress == nil ? 0.3 : 1)
                        .scaleEffect(y: finger == nil ? 1 : 2)
                    HStack {
                        Text(clock(position))
                        Spacer()
                        if length > 0 {
                            Text("-" + clock(max(0, length - position)))
                        }
                    }
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(finger == nil ? Color.secondary : girensYellow)
                }
                .overlay {
                    GeometryReader { bar in
                        Color.clear
                            .contentShape(Rectangle())
                            .gesture(
                                DragGesture(minimumDistance: 0)
                                    .onChanged { drag in
                                        finger = min(1, max(0, drag.location.x / max(1, bar.size.width)))
                                    }
                                    .onEnded { drag in
                                        let to = min(1, max(0, drag.location.x / max(1, bar.size.width)))
                                        finger = nil
                                        store.send(.seekTo, to: session, value: Int64(to * Double(length)))
                                    },
                                including: seeks ? .all : .none
                            )
                    }
                    // The bar is thin: the times under it and some room
                    // above it take the finger too.
                    .padding(.top, -8)
                }
                .accessibilityElement(children: .combine)
                .accessibilityLabel(L("timeline"))
                .accessibilityValue(clock(position))
                .accessibilityIdentifier("progress")
                .accessibilityAdjustableAction { direction in
                    guard seeks else { return }
                    store.send(.seekBy, to: session, value: direction == .increment ? 30 : -10)
                }
            }
        }
    }
}

/// Back, play or pause, and on: by item for music, by seconds for a film.
private struct Buttons: View {
    @EnvironmentObject private var store: WatchStore
    let session: Session

    var body: some View {
        HStack(spacing: 0) {
            if session.video {
                side("gobackward.10", L("back_10"), "previous") { store.send(.seekBy, to: session, value: -10) }
            } else {
                side("backward.fill", L("previous"), "previous") { store.send(.previous, to: session) }
                    .disabled(!session.hasPrevious)
            }
            Spacer(minLength: 0)
            Button {
                store.send(session.paused ? .play : .pause, to: session)
            } label: {
                ZStack {
                    Circle().fill(girensYellow)
                    if session.loading {
                        ProgressView().tint(.black)
                    } else {
                        Image(systemName: session.paused ? "play.fill" : "pause.fill")
                            .font(.title3)
                            .foregroundStyle(.black)
                    }
                }
                .frame(width: 46, height: 46)
            }
            .accessibilityLabel(session.paused ? L("play") : L("pause"))
            .accessibilityIdentifier("playPause")
            Spacer(minLength: 0)
            if session.video {
                side("goforward.30", L("forward_30"), "next") { store.send(.seekBy, to: session, value: 30) }
            } else {
                side("forward.fill", L("next"), "next") { store.send(.next, to: session) }
                    .disabled(!session.hasNext)
            }
        }
        .buttonStyle(.plain)
        .disabled(!session.controllable)
    }

    private func side(_ symbol: String, _ name: String, _ id: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.title3).frame(width: 52, height: 46)
        }
        .accessibilityLabel(name)
        .accessibilityIdentifier(id)
    }
}

/// How loud it is, turned with the crown: the iPhone itself by the system,
/// another player by telling it.
private struct Volume: View {
    @EnvironmentObject private var store: WatchStore
    let session: Session

    @State private var level = 0.0
    @State private var turned = Date.distantPast
    /// How loud it was before a tap took the sound away.
    @State private var before: Double?
    @FocusState private var focused: Bool

    var body: some View {
        if session.here, session.volume == nil {
            // An iPhone with an older Girens does not tell how loud it is.
            PhoneVolume().frame(width: 30, height: 30)
        } else if let volume = session.volume {
            HStack(spacing: 2) {
                Image(systemName: level < 1 ? "speaker.slash.fill" : "speaker.wave.2.fill")
                Text("\(Int(level))").monospacedDigit()
            }
            .font(.system(size: 12))
            .foregroundStyle(focused ? girensYellow : .secondary)
            .focusable()
            .focused($focused)
            .digitalCrownRotation(
                $level, from: 0, through: 100, by: 1, sensitivity: .low, isContinuous: false,
                isHapticFeedbackEnabled: true
            )
            .frame(minWidth: 44, maxHeight: .infinity)
            .contentShape(Rectangle())
            .onTapGesture {
                // A tap takes the sound away, and the next one gives it back.
                focused = true
                if level >= 1 {
                    before = level
                    level = 0
                } else {
                    level = before ?? 50
                }
            }
            .accessibilityLabel(L("volume"))
            .accessibilityValue("\(Int(level))")
            .accessibilityIdentifier("volume")
            .accessibilityAddTraits(.isButton)
            .onAppear {
                level = Double(volume)
                focused = true
            }
            .onChange(of: level) { _, level in
                guard Int(level) != volume else { return }
                turned = Date()
                store.turn(volume: Int(level), of: session)
            }
            .onChange(of: volume) { _, volume in
                // What the player says, unless the crown is still being turned.
                if Date().timeIntervalSince(turned) > 2 {
                    level = Double(volume)
                }
            }
        }
    }
}

/// The volume of the iPhone, as the system shows and turns it.
private struct PhoneVolume: WKInterfaceObjectRepresentable {
    func makeWKInterfaceObject(context: Context) -> WKInterfaceVolumeControl {
        let control = WKInterfaceVolumeControl(origin: .companion)
        control.setTintColor(UIColor(girensYellow))
        // The crown turns it once it has the focus.
        DispatchQueue.main.async { control.focus() }
        return control
    }

    func updateWKInterfaceObject(_ control: WKInterfaceVolumeControl, context: Context) {}
}

// MARK: Lists

/// The picture of an item, asked of the phone.
struct Picture: View {
    @EnvironmentObject private var store: WatchStore
    let item: String
    let picture: String
    let pixels: Int

    @State private var image: UIImage?

    var body: some View {
        ZStack {
            Color(white: 0.15)
            if let image {
                Image(uiImage: image).resizable().aspectRatio(contentMode: .fill)
            }
        }
        .task(id: "\(item)|\(picture)") {
            image = await store.picture(item: item, picture: picture, pixels: pixels)
        }
    }
}

/// An item in a list: its picture, its name, and how far the user is in it.
private struct EntryLine: View {
    let entry: Entry
    var marked = false
    /// Whether the watch carries it already.
    var carried = false

    var body: some View {
        HStack(spacing: 8) {
            if let picture = entry.picture {
                Picture(item: entry.id, picture: picture, pixels: 80)
                    .frame(width: 34, height: 34)
                    .clipShape(RoundedRectangle(cornerRadius: 5))
            }
            VStack(alignment: .leading, spacing: 1) {
                Text(entry.title)
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(marked ? girensYellow : .primary)
                    .lineLimit(2)
                if let subtitle = entry.subtitle, !subtitle.isEmpty {
                    Text(subtitle).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                }
                if let progress = entry.progress {
                    ProgressView(value: progress).progressViewStyle(.linear).tint(girensYellow)
                }
            }
            Spacer(minLength: 0)
            if marked {
                Image(systemName: "speaker.wave.2.fill").font(.caption2).foregroundStyle(girensYellow)
            }
            if carried {
                Image(systemName: "checkmark.circle.fill").font(.caption2).foregroundStyle(girensYellow)
            }
        }
    }
}

/// What the user was watching or listening to, to go on with: on the
/// iPhone, or on another player when there is one.
private struct DeckPage: View {
    @EnvironmentObject private var store: WatchStore
    var nothingPlays = false
    /// Something was started.
    let done: () -> Void

    @State private var asked: Entry?

    var body: some View {
        Group {
            if let deck = store.deck {
                if deck.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "play.slash").font(.title2).foregroundStyle(.secondary)
                        Text(nothingPlays ? L("nothing_plays") : L("watch_nothing_to_continue"))
                            .font(.footnote)
                            .multilineTextAlignment(.center)
                            .accessibilityIdentifier("empty")
                    }
                } else {
                    List {
                        ForEach(deck) { entry in
                            Button {
                                if store.state.devices.isEmpty {
                                    store.play(entry, on: nil, done: done)
                                } else {
                                    asked = entry
                                }
                            } label: {
                                EntryLine(entry: entry).opacity(store.starting == entry.id ? 0.4 : 1)
                            }
                            .accessibilityIdentifier("entry-\(entry.id)")
                        }
                    }
                }
            } else if !store.state.reachable {
                Text(L("watch_out_of_reach")).font(.footnote).foregroundStyle(.orange)
            } else {
                ProgressView()
            }
        }
        .navigationTitle(L("continue_watching"))
        .onAppear { store.loadDeck() }
        .onChange(of: store.state.reachable) { _, reachable in
            if reachable, store.deck == nil {
                store.loadDeck()
            }
        }
        .confirmationDialog(L("play_on"), isPresented: Binding(
            get: { asked != nil }, set: { if !$0 { asked = nil } }
        ), titleVisibility: .visible) {
            if let entry = asked {
                Button(L("watch_phone")) { store.play(entry, on: nil, done: done) }
                ForEach(store.state.devices) { device in
                    Button(device.name) { store.play(entry, on: device, done: done) }
                }
            }
        }
    }
}

/// What plays where: the user chooses which of it the watch controls.
private struct SessionsPage: View {
    @EnvironmentObject private var store: WatchStore
    let done: () -> Void

    var body: some View {
        let now = store.now
        let current = store.state.current(at: now)?.id
        List(store.state.choices(at: now)) { session in
            Button {
                store.choose(session.id)
                done()
            } label: {
                HStack(spacing: 8) {
                    let own = session.id == WatchState.ownSession
                    Image(systemName: own ? "applewatch" : session.here ? "iphone" : "tv")
                        .foregroundStyle(session.id == current ? girensYellow : .secondary)
                        .frame(width: 22)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(own ? L("watch_this_watch") : session.device ?? L("watch_phone")).font(.footnote.weight(.semibold)).lineLimit(1)
                        Text(session.title).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        if let user = session.user {
                            Text(user).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                    if session.id == current {
                        Image(systemName: "checkmark").font(.caption).foregroundStyle(girensYellow)
                    }
                }
            }
            .accessibilityIdentifier("session-\(session.id)")
        }
        .navigationTitle(L("now_playing"))
    }
}

/// The queue of a player; an entry that is tapped plays.
private struct QueuePage: View {
    @EnvironmentObject private var store: WatchStore
    let session: String

    var body: some View {
        Group {
            if let queue = store.queue, store.queueOf == session {
                ScrollViewReader { list in
                    List(Array(queue.entries.enumerated()), id: \.offset) { index, entry in
                        Button {
                            store.skip(to: queue.place(of: index), in: session)
                        } label: {
                            EntryLine(entry: entry, marked: index == queue.playing)
                        }
                        .id(index)
                        .accessibilityIdentifier("queued-\(index)")
                    }
                    .onAppear {
                        if let playing = queue.playing {
                            list.scrollTo(playing, anchor: .center)
                        }
                    }
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle(L("queue"))
        .onAppear { store.loadQueue(of: session) }
    }
}

// MARK: The library

/// What is in something of the library, as the iPhone tells it. What holds
/// more is walked into; what plays is played where the user says: on the
/// iPhone, on another player, or on the watch itself, which then gets it.
private struct BrowsePage: View {
    @EnvironmentObject private var store: WatchStore
    /// What it shows the inside of; the libraries without it.
    let inside: Entry?
    /// Something was started.
    let done: () -> Void
    /// Something was sent for, to be on the watch.
    let taken: () -> Void

    @State private var asked: Entry?

    /// A library or the lists are walked through, not played as a whole.
    private var whole: Entry? {
        guard let inside, !inside.id.hasPrefix("section:"), inside.id != "playlists" else { return nil }
        return inside
    }

    var body: some View {
        Group {
            if inside == nil, store.found[""] == nil, !store.state.reachable {
                // Without the iPhone there is what the watch has itself.
                List {
                    CarriedLink()
                    Text(L("watch_out_of_reach"))
                        .font(.footnote)
                        .foregroundStyle(.orange)
                        .listRowBackground(Color.clear)
                }
            } else if let found = store.found[inside?.id ?? ""] {
                List {
                    if inside == nil {
                        CarriedLink()
                    }
                    if let whole {
                        // All of it: played, or put on the watch.
                        HStack(spacing: 8) {
                            Button {
                                play(whole)
                            } label: {
                                Image(systemName: "play.fill").frame(maxWidth: .infinity)
                            }
                            .tint(girensYellow)
                            .accessibilityLabel(L("play"))
                            .accessibilityIdentifier("play-all")
                            if whole.carries == true {
                                Download(entry: whole, taken: taken)
                            }
                        }
                        .buttonStyle(.bordered)
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets())
                    }
                    ForEach(found) { entry in
                        if entry.opens == true {
                            NavigationLink(value: Place.browse(entry)) {
                                EntryLine(entry: entry, carried: store.carries(entry))
                            }
                            .accessibilityIdentifier("open-\(entry.id)")
                        } else {
                            Button {
                                play(entry)
                            } label: {
                                EntryLine(entry: entry, carried: store.carries(entry))
                                    .opacity(store.starting == entry.id ? 0.4 : 1)
                            }
                            .accessibilityIdentifier("found-\(entry.id)")
                        }
                    }
                    if store.hasMore.contains(inside?.id ?? "") {
                        // Shown when the end of the list is reached.
                        ProgressView()
                            .frame(maxWidth: .infinity)
                            .listRowBackground(Color.clear)
                            .onAppear { store.browse(inside?.id, more: true) }
                    }
                    if found.isEmpty {
                        Text(L("watch_nothing_found"))
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                            .listRowBackground(Color.clear)
                            .accessibilityIdentifier("nothing-found")
                    }
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle(inside?.title ?? L("library"))
        .onAppear {
            // Once: coming back to it leaves the list where it was.
            if store.found[inside?.id ?? ""] == nil {
                store.browse(inside?.id)
            }
        }
        .onChange(of: store.state.reachable) { _, reachable in
            // The iPhone is back: what it could not tell before.
            if reachable, store.found[inside?.id ?? ""] == nil {
                store.browse(inside?.id)
            }
        }
        .confirmationDialog(L("play_on"), isPresented: Binding(
            get: { asked != nil }, set: { if !$0 { asked = nil } }
        ), titleVisibility: .visible) {
            if let entry = asked {
                Button(L("watch_phone")) { store.play(entry, on: nil, done: done) }
                ForEach(store.state.devices) { device in
                    Button(device.name) { store.play(entry, on: device, done: done) }
                }
                if store.carries(entry) {
                    Button(L("watch_this_watch")) {
                        if store.playCarried(entry) {
                            done()
                        }
                    }
                } else if entry.carries == true {
                    // It has to get there first: it plays once it is there, and
                    // until then shows with what the watch has.
                    // Where the watch reaches the server it plays at once.
                    Button(L("watch_this_watch")) {
                        store.carry(entry, thenPlay: true, started: done, fetched: taken)
                    }
                }
            }
        }
    }

    /// Plays it where the user says; on the iPhone where there is nowhere
    /// else it could.
    private func play(_ entry: Entry) {
        if store.state.devices.isEmpty, entry.carries != true {
            store.play(entry, on: nil, done: done)
        } else {
            asked = entry
        }
    }
}

/// Puts something on the watch, and shows whether it is there.
private struct Download: View {
    @EnvironmentObject private var store: WatchStore
    let entry: Entry
    /// It was sent for.
    let taken: () -> Void

    var body: some View {
        let busy = store.carrying.contains {
            $0.id == entry.id && ($0.stage == .fetching || $0.stage == .sending)
        }
        let here = store.luggage.group(entry.id) != nil
        Button {
            store.carry(entry)
            taken()
        } label: {
            Group {
                if busy {
                    ProgressView()
                } else {
                    Image(systemName: here ? "checkmark.circle.fill" : "arrow.down.circle")
                }
            }
            .frame(maxWidth: .infinity)
        }
        .disabled(busy || here)
        .accessibilityLabel(L("watch_download"))
        .accessibilityValue(here ? L("watch_downloaded") : "")
        .accessibilityIdentifier("download")
    }
}

// MARK: What the watch carries

/// The way to what the watch carries and plays by itself.
private struct CarriedLink: View {
    var body: some View {
        NavigationLink(value: Place.carried) {
            Label(L("watch_on_watch"), systemImage: "arrow.down.circle").font(.footnote.weight(.semibold))
        }
        .accessibilityIdentifier("carried")
    }
}

/// How much room something takes, as a watch says it.
private func size(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
}

/// What the watch carries: a group that is tapped plays, on the watch
/// itself. It is also what shows when the phone is out of reach.
private struct CarriedPage: View {
    @EnvironmentObject private var store: WatchStore
    /// Why the phone has nothing to show, where this page stands in for it.
    var notice: Notice?
    /// Something was started.
    let done: () -> Void

    private var why: String? {
        switch notice {
        case .waiting: return L("watch_waiting")
        case .unreachable: return L("watch_out_of_reach")
        case .notInstalled: return L("watch_not_installed")
        case .signedOut: return L("watch_signed_out")
        case .update, .nothingPlays, nil: return nil
        }
    }

    var body: some View {
        let playing = store.state.own?.item
        List {
            if let why {
                Text(why)
                    .font(.caption2)
                    .foregroundStyle(.orange)
                    .listRowBackground(Color.clear)
                    .accessibilityIdentifier("notice")
            }
            ForEach(store.carrying.filter { $0.stage == .fetching || $0.stage == .sending || $0.stage == .failed }) { state in
                CarryingLine(state: state)
            }
            ForEach(store.luggage.groups) { group in
                Button {
                    store.play(group: group.id)
                    done()
                } label: {
                    EntryLine(entry: Entry(
                        id: group.id, title: group.title, subtitle: group.subtitle ?? size(group.bytes),
                        picture: WatchStore.carriedPicture, progress: group.progress
                    ), marked: group.id == playing)
                }
                .swipeActions {
                    Button(role: .destructive) {
                        store.remove(group: group.id)
                    } label: {
                        Label(L("remove"), systemImage: "trash")
                    }
                }
                .accessibilityIdentifier("group-\(group.id)")
            }
            if store.luggage.isEmpty {
                Text(L("watch_nothing_carried"))
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .listRowBackground(Color.clear)
                    .accessibilityIdentifier("empty")
            }
            if !store.luggage.isEmpty {
                Text(L("watch_room", size(store.luggage.groups.reduce(0) { $0 + $1.bytes })))
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .listRowBackground(Color.clear)
            }
            if store.state.reachable {
                NavigationLink(value: Place.shelf) {
                    Label(L("watch_take_along"), systemImage: "plus").font(.footnote.weight(.semibold))
                }
                .accessibilityIdentifier("shelf")
            } else if notice == nil {
                Text(L("watch_need_phone"))
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .listRowBackground(Color.clear)
            }
        }
        .navigationTitle(L("watch_on_watch"))
    }
}

/// How far the phone is with something it sends along.
private struct CarryingLine: View {
    @EnvironmentObject private var store: WatchStore
    let state: Carrying

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(state.title).font(.footnote.weight(.semibold)).lineLimit(1)
            switch state.stage {
            case .failed:
                Text(state.message ?? L("watch_no_answer")).font(.caption2).foregroundStyle(.orange).lineLimit(3)
            case .fetching:
                Text(L("watch_fetching")).font(.caption2).foregroundStyle(.secondary)
                ProgressView().progressViewStyle(.linear).tint(girensYellow)
            default:
                // What is here already, not what the iPhone handed to the
                // system: that may take a while to come.
                let count = max(state.count, state.done, 1)
                let here = min(store.luggage.group(state.id)?.pieces.count ?? 0, count)
                Text(L("watch_coming", here, count))
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                ProgressView(value: Double(here), total: Double(count))
                    .progressViewStyle(.linear)
                    .tint(girensYellow)
            }
        }
        .accessibilityIdentifier("carrying-\(state.id)")
    }
}

/// What there is to take along: what is tapped the phone sends to the
/// watch, which takes a while.
private struct ShelfPage: View {
    @EnvironmentObject private var store: WatchStore
    /// Something was sent for, to be on the watch.
    let taken: () -> Void

    var body: some View {
        Group {
            if let shelf = store.shelf {
                if shelf.isEmpty {
                    Text(L("watch_nothing_to_take"))
                        .font(.footnote)
                        .multilineTextAlignment(.center)
                        .accessibilityIdentifier("empty")
                } else {
                    List {
                        Text(L("watch_add_how"))
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .listRowBackground(Color.clear)
                        ForEach(shelf) { entry in
                        let carried = store.luggage.group(entry.id) != nil
                        let busy = store.carrying.first {
                            $0.id == entry.id && ($0.stage == .fetching || $0.stage == .sending)
                        }
                        Button {
                            store.carry(entry)
                            taken()
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                EntryLine(entry: entry, carried: carried && busy == nil)
                                if let busy {
                                    CarryingLine(state: busy)
                                }
                            }
                        }
                        .disabled(busy != nil)
                        .accessibilityIdentifier("take-\(entry.id)")
                        }
                    }
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle(L("watch_add"))
        .onAppear { store.loadShelf() }
    }
}
