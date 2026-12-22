import SafariServices
import SwiftUI

@main
struct GirensApp: App {
    @StateObject private var model = AppModel.shared

    init() {
        // While the app starts: iOS wants to know then what it may start later.
        PhotoBackup.shared.start()
        PlaybackFeed.start(AppModel.shared)
    }

    var body: some Scene {
        WindowGroup {
            RootView().environmentObject(model).tint(girensYellow)
        }
    }
}

extension Item: Identifiable {}

/// The yellow of the chair: as it is on a dark page, and darker on a light
/// one so that it can be read there.
let girensYellow = Color(UIColor { traits in
    traits.userInterfaceStyle == .dark
        ? UIColor(red: 0xE9 / 255, green: 0xC3 / 255, blue: 0x20 / 255, alpha: 1)
        : UIColor(red: 0x7A / 255, green: 0x5F / 255, blue: 0x00 / 255, alpha: 1)
})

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
        .sheet(item: $model.browserPage) { page in
            BrowserView(url: page.url).ignoresSafeArea()
        }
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
                    .foregroundStyle(Color(.systemBackground))
                    .multilineTextAlignment(.leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .frame(maxWidth: 480, alignment: .leading)
                    .background(Color(.label).opacity(0.92), in: RoundedRectangle(cornerRadius: 12))
                    .padding(.horizontal, 16)
                    .padding(.bottom, 64)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .onTapGesture { model.message = nil }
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

/// A page of the web, in the browser of the system over the app. The app
/// stays in front, so that it hears when a sign-in there is done.
private struct BrowserView: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> SFSafariViewController {
        SFSafariViewController(url: url)
    }

    func updateUIViewController(_ controller: SFSafariViewController, context: Context) {}
}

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
        TabView(selection: Binding(get: { model.tab }, set: { model.select($0) })) {
            ForEach(Tab.allCases, id: \.self) { tab in
                NavigationStack(path: Binding(
                    get: { model.stacks[tab] ?? [] },
                    set: { model.stacks[tab] = $0 }
                )) {
                    first(of: tab)
                        .safeAreaInset(edge: .bottom, spacing: 0) { NowBar() }
                        .navigationDestination(for: Page.self) { page in
                            shown(page).safeAreaInset(edge: .bottom, spacing: 0) { NowBar() }
                        }
                }
                .tabItem { Label(tab.name, systemImage: tab.symbol) }
                .tag(tab)
            }
        }
        .background {
            // Each on a view of its own: one view presents one thing.
            Color.clear.fullScreenCover(isPresented: Binding(
                get: { model.playerOpen && model.playing != nil },
                set: { if !$0 { model.playerOpen = false } }
            )) {
                if let playing = model.playing {
                    PlayerScreen(playing: playing).environmentObject(model)
                }
            }
            Color.clear.fullScreenCover(isPresented: Binding(
                get: { model.viewer != nil },
                set: { if !$0 { model.viewer = nil } }
            )) {
                if let viewer = model.viewer {
                    PhotoViewerScreen(viewer: viewer).environmentObject(model)
                }
            }
            Color.clear.fullScreenCover(isPresented: Binding(
                get: { model.reading != nil },
                set: { if !$0 { model.reading = nil } }
            )) {
                if let reading = model.reading {
                    ReaderScreen(reading: reading).environmentObject(model)
                }
            }
            Color.clear.sheet(item: $model.picksPlaylist) { item in
                PlaylistPicker(item: item).environmentObject(model)
            }
            Color.clear.sheet(item: $model.showsHistory) { item in
                HistorySheet(item: item).environmentObject(model)
            }
            Color.clear.sheet(item: $model.choosesArtwork) { item in
                ArtworkSheet(item: item).environmentObject(model)
            }
            Color.clear.sheet(item: $model.addsToSession) { item in
                SessionPicker(item: item).environmentObject(model)
            }
            ResumeDialog()
        }
    }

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
        case .person(let member):
            PersonScreen(member: member)
        case .settings(let part):
            switch part {
            case .playback: PlaybackSettings(server: server)
            case .sleep: SleepSettings()
            case .language: LanguageSettings()
            case .sharing: SharingSettingsScreen()
            case .downloads: DownloadsScreen()
            case .photoBackup: BackupSettings()
            case .nowPlaying: NowPlayingScreen()
            case .devices: DevicesScreen()
            case .about: AboutScreen()
            case .server: ServerAdminScreen()
            case .users: UsersAdminScreen()
            case .activity: ActivityAdminScreen()
            }
        case .remote(let session):
            RemoteScreen(id: session)
        case .photos(let title, let filter, let album):
            PhotosPage(title: title, filter: filter, album: album)
        case .series(let series):
            SeriesScreen(brief: series)
        }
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
