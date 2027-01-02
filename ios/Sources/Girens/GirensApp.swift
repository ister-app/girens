#if os(iOS)
import SafariServices
#endif
import SwiftUI

@main
struct GirensApp: App {
    @StateObject private var model = AppModel.shared
    #if os(macOS)
    @NSApplicationDelegateAdaptor(MacDelegate.self) private var delegate
    @StateObject private var background = MacBackground.shared
    #endif

    init() {
        // While the app starts: iOS wants to know then what it may start later.
        #if os(iOS)
        PhotoBackup.shared.start()
        // And at once: a watch that asks something starts the app for it.
        WatchHost.shared.start(AppModel.shared)
        #endif
        PlaybackFeed.start(AppModel.shared)
        MacProbe.start(AppModel.shared)
    }

    var body: some Scene {
        #if os(macOS)
        // One window: there is one player and it shows in it.
        Window("Girens", id: "main") {
            RootView().environmentObject(model)
                // Settings in groups, as the settings of the system are.
                .formStyle(.grouped)
                // On or off is a switch, also outside a form.
                .toggleStyle(.switch)
                // A menu behind three dots is those dots, not a box around them.
                .menuStyle(.borderlessButton)
                // A button is what it shows, as on an iPhone, not a box.
                .buttonStyle(.borderless)
                .menuIndicator(.hidden)
                .frame(minWidth: 720, minHeight: 480)
                .modifier(WindowOpener())
        }
        .defaultSize(width: 1180, height: 780)
        // One height on every page: left to itself the bar is lower on a
        // page that shows no title in it, and the window jumps between them.
        .windowToolbarStyle(.unified)
        .commands { MacCommands(model: model) }
        // What plays in a small window above the others; only when asked for.
        Window(L("mini_player"), id: "mini") {
            MiniWindow().environmentObject(model)
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentSize)
        .windowLevel(.floating)
        .defaultPosition(.topTrailing)
        .defaultLaunchBehavior(.suppressed)
        .restorationBehavior(.disabled)
        .keyboardShortcut("m", modifiers: [.command, .option])
        // The settings in a window of their own: the menu of the app has
        // the line for it, with ⌘ and a comma.
        Settings {
            MacSettings().environmentObject(model)
        }
        // In the menu bar for as long as this computer serves others, also
        // with the window closed: it tells that Girens still runs.
        MenuBarExtra(
            "Girens", systemImage: "sofa.fill",
            isInserted: Binding(get: { background.status != nil }, set: { _ in })
        ) {
            BackgroundMenu()
        }
        #else
        WindowGroup {
            RootView().environmentObject(model).tint(girensYellow)
        }
        #endif
    }
}

extension Item: Identifiable {}

/// The yellow of the chair: as it is on a dark page, and darker on a light
/// one so that it can be read there.
/// On a Mac the colour the user chose for the system is used in its place,
/// for as long as the app has no accent colour that the system knows of.
#if os(macOS)
let girensYellow = Color.accentColor
#else
let girensYellow = Color(
    dark: (0xE9 / 255, 0xC3 / 255, 0x20 / 255), light: (0x7A / 255, 0x5F / 255, 0x00 / 255)
)
#endif

/// The yellow on what is dark whatever the system is, like a player.
#if os(macOS)
let girensYellowOnDark = Color.accentColor
#else
let girensYellowOnDark = Color(red: 0xE9 / 255, green: 0xC3 / 255, blue: 0x20 / 255)
#endif

/// The whole app: what is between starting and a server, or a server.
struct RootView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Group {
            switch model.stage {
            case .starting:
                StartingScreen()
            case .servers:
                Before { ServersScreen() }
            case .offline:
                OfflineScreen()
            case .signIn:
                Before { SignInScreen() }
            case .waiting(let login, let plex):
                Before { WaitingScreen(login: login, plex: plex) }
            case .chooseServer(let servers):
                Before { ChooseServerScreen(servers: servers) }
            case .connected(let server):
                Shell(server: server)
            }
        }
        .overlay(alignment: .bottom) { MessageBar() }
        #if os(iOS)
        .sheet(item: $model.browserPage) { page in
            BrowserView(url: page.url).ignoresSafeArea()
                .onAppear { MacProbe.asked(page.url) }
        }
        #else
        // On a Mac a page of the web opens in the browser of the user.
        .onReceive(model.$browserPage) { page in
            guard let page else { return }
            MacProbe.asked(page.url)
            openOutside(page.url)
            model.browserPage = nil
        }
        #endif
    }
}

/// A page that shows before a server does, with the way back to where one
/// was when there is one.
private struct Before<Content: View>: View {
    @EnvironmentObject private var model: AppModel
    @ViewBuilder let content: Content

    var body: some View {
        NavigationStack {
            content.toolbar {
                if model.canLeaveOverview {
                    ToolbarItem(placement: .cancellationAction) {
                        Button {
                            model.leaveOverview()
                        } label: {
                            Label(L("back"), systemImage: "chevron.backward")
                        }
                    }
                }
            }
        }
    }
}

/// What shows while the app finds out where to begin.
struct StartingScreen: View {
    var body: some View {
        ProgressView().controlSize(.large).frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// The sentence for the user, for a few seconds over the bottom of the screen.
private struct MessageBar: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        ZStack {
            if let message = model.message {
                Text(message.text)
                    .font(.subheadline)
                    .foregroundStyle(Color.pageBackground)
                    .multilineTextAlignment(.leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .frame(maxWidth: 480, alignment: .leading)
                    .background(Color.pageText.opacity(0.92), in: RoundedRectangle(cornerRadius: 12))
                    .padding(.horizontal, 16)
                    .padding(.bottom, 64)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .onTapGesture { model.message = nil }
                    // Pressed away as a button is, also by who does not see it.
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction { model.message = nil }
                    .task(id: message.id) {
                        try? await Task.sleep(nanoseconds: 4_000_000_000)
                        if !Task.isCancelled, model.message?.id == message.id {
                            model.message = nil
                        }
                    }
            }
        }
        .animation(.easeInOut(duration: 0.2), value: model.message)
    }
}

#if os(iOS)
/// A page of the web, in the browser of the system over the app. The app
/// stays in front, so that it hears when a sign-in there is done.
private struct BrowserView: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> SFSafariViewController {
        SFSafariViewController(url: url)
    }

    func updateUIViewController(_ controller: SFSafariViewController, context: Context) {}
}
#endif

extension Tab {
    var name: String {
        switch self {
        case .home: return L("home")
        case .search: return L("search")
        case .library: return L("library")
        case .settings: return L("settings")
        }
    }

    var symbol: String {
        switch self {
        case .home: return "house"
        case .search: return "magnifyingglass"
        case .library: return "square.stack"
        case .settings: return "gearshape"
        }
    }
}

/// A server: its four tabs, each with its own pages above it, and what
/// plays above the bar of the tabs.
private struct Shell: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    var body: some View {
        tabs
        .covered(Binding(
            get: { model.playerOpen && model.playing != nil },
            set: { if !$0 { model.playerOpen = false } }
        ), backed: model.playing.map { $0.video || ($0.loading && $0.item.isVideo) } ?? true) {
            if let playing = model.playing {
                PlayerScreen(playing: playing).environmentObject(model)
            }
        }
        .covered(Binding(
            get: { model.viewer != nil },
            set: { if !$0 { model.viewer = nil } }
        )) {
            if let viewer = model.viewer {
                PhotoViewerScreen(viewer: viewer).environmentObject(model)
            }
        }
        .covered(Binding(
            get: { model.reading != nil },
            set: { if !$0 { model.reading = nil } }
        )) {
            if let reading = model.reading {
                ReaderScreen(reading: reading).environmentObject(model)
            }
        }
        .background {
            // Each on a view of its own: one view presents one thing.
            Color.clear.sizedSheet(item: $model.picksPlaylist) { item in
                PlaylistPicker(item: item).environmentObject(model)
            }
            Color.clear.sizedSheet(item: $model.showsHistory) { item in
                HistorySheet(item: item).environmentObject(model)
            }
            Color.clear.sizedSheet(item: $model.choosesArtwork) { item in
                ArtworkSheet(item: item).environmentObject(model)
            }
            Color.clear.sizedSheet(item: $model.addsToSession) { item in
                SessionPicker(item: item).environmentObject(model)
            }
            ResumeDialog()
        }
    }

    /// Whether a film, a photo or a book fills the window.
    private var covered: Bool {
        (model.playerOpen && model.playing != nil) || model.viewer != nil || model.reading != nil
    }

    #if os(macOS)
    /// The side of the window shows until the user puts it away.
    @State private var side = NavigationSplitViewVisibility.all
    /// The library that shows, to open on next time; none on another part.
    private var lastLibrary: String {
        guard model.tab == .library, !model.inPhotos, model.inComics == nil else { return "" }
        return (model.librarySection ?? model.sections.first)?.id ?? ""
    }

    /// Whether the field to search with has the keys.
    @FocusState private var searching: Bool

    /// On a Mac: the parts of the server and its libraries down the side,
    /// and beside them the pages of the part that is chosen.
    private var tabs: some View {
        NavigationSplitView(columnVisibility: $side) {
            MacSidebar(server: server)
        } detail: {
            NavigationStack(path: Binding(
                get: { model.stacks[model.tab] ?? [] },
                set: { model.stacks[model.tab] = $0 }
            )) {
                Group {
                    if let aside = model.aside, aside.tab == model.tab {
                        shown(aside.page)
                    } else {
                        first(of: model.tab)
                    }
                }
                .safeAreaInset(edge: .bottom, spacing: 0) { NowBar() }
                // Every page on the colour of the window: a form has one of its own.
                .scrollContentBackground(.hidden)
                .background(Color.pageBackground)
                .navigationDestination(for: Page.self) { page in
                    shown(page).safeAreaInset(edge: .bottom, spacing: 0) { NowBar() }
                        .scrollContentBackground(.hidden)
                        // Nothing of the page under it shows through.
                        .background(Color.pageBackground)
                }
            }
            // Each part has pages of its own.
            .id(model.aside?.tab == model.tab ? "aside \(String(describing: model.aside?.page))" : "\(model.tab)")
        }
        .modifier(BarUnderCover(covered: covered))
        // To search from any page: what is typed shows on the page that searches.
        .searchable(text: $model.query, placement: .toolbar, prompt: L("search_hint"))
        .searchFocused($searching)
        .onChange(of: lastLibrary, initial: false) { _, last in
            UserDefaults.standard.set(last, forKey: lastLibraryKey)
        }
        .onChange(of: model.searchAsked) { _, _ in searching = true }
        .autocorrectionDisabled()
        .onChange(of: model.query) { _, query in
            if !query.isEmpty, model.tab != .search {
                model.select(.search)
            }
        }
        // What was searched for stays with the search: elsewhere the field
        // is empty again.
        .onChange(of: model.tab) { _, tab in
            if tab != .search, !model.query.isEmpty {
                model.query = ""
            }
        }
    }
    #else
    private var tabs: some View {
        TabView(selection: Binding(get: { model.tab }, set: { model.select($0) })) {
            ForEach(Tab.allCases, id: \.self) { tab in
                NavigationStack(path: Binding(
                    get: { model.stacks[tab] ?? [] },
                    set: { model.stacks[tab] = $0 }
                )) {
                    first(of: tab)
                        .safeAreaInset(edge: .bottom, spacing: 0) { NowBar() }
                        .modifier(BarUnderCover(covered: covered))
                        .tint(girensYellow)
                        .navigationDestination(for: Page.self) { page in
                            shown(page).safeAreaInset(edge: .bottom, spacing: 0) { NowBar() }
                                .modifier(BarUnderCover(covered: covered))
                                .tint(girensYellow)
                        }
                }
                // The way back of a bar that lies on a picture is white; the
                // pages themselves keep the yellow.
                .tint(model.whiteBar != nil && model.tab == tab ? Color.white : girensYellow)
                .tabItem { Label(tab.name, systemImage: tab.symbol) }
                .tag(tab)
            }
        }
    }
    #endif

    @ViewBuilder
    private func first(of tab: Tab) -> some View {
        switch tab {
        case .home: HomeScreen(server: server)
        case .search: SearchScreen()
        case .library: LibraryTab(server: server)
        case .settings: SettingsScreen(server: server)
        }
    }

    @ViewBuilder
    private func shown(_ page: Page) -> some View {
        switch page {
        case .library(let section):
            LibraryScreen(section: section)
        case .details(let item):
            DetailsScreen(opened: item)
        case .settings(let part):
            switch part {
            case .playback: PlaybackSettings(server: server)
            case .sleep: SleepSettings()
            case .language: LanguageSettings()
            case .sharing: SharingSettingsScreen()
            case .downloads: DownloadsScreen()
            case .photoBackup:
                #if os(iOS)
                BackupSettings()
                #else
                EmptyView()
                #endif
            case .nowPlaying: NowPlayingScreen()
            case .devices: DevicesScreen()
            case .about: AboutScreen()
            case .server: ServerAdminScreen()
            case .users: UsersAdminScreen()
            case .activity: ActivityAdminScreen()
            case .diagnostics: DiagnosticsScreen()
            case .failedWork: FailedWorkScreen()
            case .incomplete: IncompleteScreen()
            case .upkeep: UpkeepScreen()
            case .nodeSettings: NodeSettingsScreen()
            case .fileOnServer(let item): FileOnServerScreen(item: item)
            case .conversion(let file): ConversionScreen(file: file)
            case .photoFolders: PhotoFoldersScreen()
            case .libraryUpload: LibraryUploadScreen()
            case .directoryCheck: DirectoryCheckScreen()
            #if os(macOS)
            case .localServer: LocalServerScreen()
            #endif
            }
        case .photos(let title, let filter, let album):
            PhotosPage(title: title, filter: filter, album: album)
        case .series(let series):
            SeriesScreen(brief: series)
        case .playlists:
            PlaylistsScreen()
        case .views(let section):
            ViewsScreen(section: section)
        case .view(let view):
            ViewItemsScreen(opened: view)
        }
    }
}

/// Takes the bar of the window away while something fills the window: on a
/// Mac the bar would stay above what covers the pages. The window is asked
/// itself: a page that hides its bar loses its place among the pages, and
/// then shows through the one above it.
private struct BarUnderCover: ViewModifier {
    let covered: Bool
    #if os(macOS)
    @MainActor private static var filled = false
    #endif

    func body(content: Content) -> some View {
        #if os(macOS)
        content
            .onChange(of: covered, initial: true) { _, covered in
                for window in NSApp.windows where window.toolbar != nil && window.canBecomeMain {
                    window.toolbar?.isVisible = !covered
                    // Without its bar the window still has a strip with its name.
                    window.titleVisibility = covered ? .hidden : .visible
                    window.titlebarAppearsTransparent = covered
                    // A film that was closed leaves the whole screen with it.
                    if !covered, window.styleMask.contains(.fullScreen), Self.filled {
                        window.toggleFullScreen(nil)
                    }
                    Self.filled = covered && window.styleMask.contains(.fullScreen)
                }
            }
        #else
        content
        #endif
    }
}

/// What plays, or what to play after a queue of music ran out, above the
/// bar of the tabs.
private struct NowBar: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        if let playing = model.playing {
            if !model.playerOpen {
                MiniPlayer(playing: playing)
            }
        } else if let ended = model.ended {
            QueueEnded(last: ended)
        }
    }
}
