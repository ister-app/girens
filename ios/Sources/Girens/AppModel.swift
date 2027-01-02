import Foundation
import SwiftUI

/// The steps of adding a server: its kind first, then the sign-in that kind has.
enum SignInStep {
    case choose, plex, ister, jellyfin
    #if os(macOS)
    /// The questions a new server on this computer is set up with.
    case local
    #endif
}

/// Where the app is between starting and showing a server.
enum Stage: Hashable {
    case starting
    case signIn
    /// Signing in through the browser; `plex` tells where.
    case waiting(login: BrowserLogin, plex: Bool)
    case chooseServer(servers: [ServerChoice])
    /// The servers that are signed in on this device, to choose from.
    case servers
    /// What is kept on this device, without a server.
    case offline
    case connected(server: ServerInfo)

    var isWaiting: Bool {
        if case .waiting = self { return true }
        return false
    }

    var isConnected: Bool {
        if case .connected = self { return true }
        return false
    }

    var isChoosingServer: Bool {
        if case .chooseServer = self { return true }
        return false
    }
}

/// The parts of a server, each with pages of its own above it.
/// Where a Mac keeps the library its window last showed.
let lastLibraryKey = "last-library"

enum Tab: Hashable, CaseIterable {
    case home, search, library, settings
}

/// A page above the first one of a tab.
enum Page: Hashable {
    case library(section: Section)
    case details(item: Item)
    /// One of the pages behind the settings.
    case settings(part: SettingsPart)
    /// Some of the photos: an album, a folder, a place, the favourites or the trash.
    case photos(title: String, filter: PhotoFilter, album: PhotoAlbum?)
    /// A series of comics with its volumes.
    case series(series: ComicSeries)
    /// All the playlists.
    case playlists
    /// The views the user keeps of a library, and what fits one of them.
    case views(section: Section)
    case view(view: SavedView)
}

/// A book that is being read, and the file of it that is open.
struct Reading: Hashable {
    var book: BookInfo
    var file: BookFile
}

/// The photos that are looked at one by one, and which of them shows.
struct PhotoViewer: Hashable {
    var photos: [Photo]
    var index: Int
    var album: PhotoAlbum?
}

enum SettingsPart: Hashable {
    case playback, sleep, language, sharing, downloads, photoBackup, nowPlaying, devices, about, server,
         users, activity
    /// Finding out what went wrong on the server, and the pages behind it.
    case diagnostics, failedWork, incomplete, upkeep, nodeSettings
    /// Why a file is or is not in a library: that of an item, or one whose path is typed.
    case fileOnServer(item: String?)
    /// How the conversion of a file of the server stands.
    case conversion(file: String)
    /// Who the folders of the photos are for, sending files into a library,
    /// and having a directory checked for files that are gone.
    case photoFolders, libraryUpload, directoryCheck
    #if os(macOS)
    /// What was chosen for the server this app runs on this computer.
    case localServer
    #endif
}

/// What plays, as the pages show it.
struct Playing: Hashable {
    var item: Item
    var video: Bool
    var loading: Bool
    var paused = false
    var positionMs: Int64 = 0
    var skippable: Skippable?
}

/// How far the photos are that are being sent to the server.
struct Uploading: Hashable {
    var done: Int
    var total: Int
}

/// A sentence for the user, shown for a moment.
struct Message: Identifiable, Hashable {
    let id = UUID()
    var text: String
}

/// A page to show in the browser.
struct BrowserPage: Identifiable, Hashable {
    let id = UUID()
    var url: URL
}

/// What a library is browsed by, as a key: its uuid and the kind.
struct SortKey: Hashable {
    var uuid: String
    var of: Kind?
}

/// How near its end an item is when stopping there counts as having played it out.
private let endingMs: Int64 = 8000

/// What the app knows and does apart from its pages: which server is
/// connected, what plays, and where the user is.
/// How good the copy of a video is that the user keeps.
enum KeepQuality: Hashable {
    /// The file as it is.
    case original
    /// Converted by the server to a video so high.
    case height(UInt32)

    static let all: [KeepQuality] = [.original, .height(720), .height(480)]


    var title: String {
        switch self {
        case .original: L("quality_original")
        case .height(let high): L("quality_height", Int(high))
        }
    }
}

/// How many episodes of a series the user may ask to keep.
let keepCounts = [1, 2, 3, 5, 10]

@MainActor
final class AppModel: ObservableObject {
    /// The one model of the app: there before any page is, for a car that
    /// starts the app without its screen.
    static let shared = AppModel()

    @Published private(set) var stage: Stage = .starting

    /// Something is being asked of the server for the whole screen.
    @Published private(set) var busy = false

    /// The servers that are signed in, as the overview lists them.
    @Published private(set) var accounts: [Account] = []

    /// Whether each of them answers; absent while that is being asked.
    @Published private(set) var reachable: [String: Bool] = [:]

    /// The server that is connected, also while the overview is in front.
    @Published private(set) var connectedTo: ServerInfo?

    @Published var tab: Tab = .home

    /// The pages above the first one of each tab.
    @Published var stacks: [Tab: [Page]] = [:]

    /// On a Mac: a page chosen at the side that shows as the first one of
    /// its tab, while that tab shows.
    @Published var aside: Aside?

    struct Aside: Equatable {
        var tab: Tab
        var page: Page
    }

    /// The pages above the first one of the tab that shows.
    var pages: [Page] {
        get { stacks[tab] ?? [] }
        set { stacks[tab] = newValue }
    }

    /// The libraries of the server.
    @Published private(set) var sections: [Section] = []

    /// The library the library tab shows; the first one while `nil`.
    @Published var librarySection: Section?

    /// Whether the library tab shows the whole library, not what to discover.
    @Published var browsing = false

    /// The order each library is browsed in, by its uuid and what it is
    /// browsed by; asked when shown.
    @Published var sorts: [SortKey: String] = [:]

    /// What each library is browsed by, by its uuid; asked when shown.
    @Published var views: [String: Kind] = [:]

    /// Counts up when the library tab is to ask the server again.
    @Published private(set) var libraryVersion = 0

    /// What is being searched for.
    @Published var query = ""
    #if os(macOS)
    /// A window that is asked for from where no window can be opened.
    @Published var windowAsked: String?
    #endif
    /// Counts up when the field to search with is asked for with a key.
    @Published var searchAsked = 0

    /// The library that is searched; all of them while `nil`.
    @Published var searchSection: Section?

    @Published private(set) var playing: Playing?

    /// The player with its queue and streams, renewed when they change.
    @Published private(set) var player: PlayerState?

    /// Whether what plays starts over when it ends.
    @Published private(set) var `repeat` = false

    /// How fast it plays, 1.0 being as it was made.
    @Published private(set) var speed = 1.0

    /// The subtitles that are pictures, to draw over the video now.
    @Published private(set) var subtitles: SubtitlePictures?

    /// When playback pauses by itself.
    @Published private(set) var sleepAt: Date?

    private var sleep: Task<Void, Never>?

    /// How many items still play before playback pauses by itself, the one
    /// that plays among them.
    @Published private(set) var sleepItems: Int?

    /// Whether playback is going to pause by itself.
    var sleeps: Bool { sleepAt != nil || sleepItems != nil }

    /// Whether playback begins from nothing: then the timer may start by itself.
    private var begins = false

    /// The item that began to play last, to count the ones that follow it.
    private var started: String?

    /// Whether the server has photos, and what goes with them.
    @Published private(set) var photoConfig: PhotoConfig?

    /// Whether the library tab shows the photos rather than a library.
    @Published var inPhotos = false

    /// Counts up when photos were changed: marked, moved to the trash, put
    /// in an album.
    @Published var photosVersion = 0

    /// The libraries of comics of the server, which are browsed by series.
    @Published private(set) var comicLibraries: [ComicLibrary] = []

    /// The library of comics the library tab shows, rather than a library of items.
    @Published var inComics: ComicLibrary?

    /// The book that fills the screen, while one is read.
    @Published var reading: Reading?

    /// The last of a queue of music that ran out: what to suggest more after.
    @Published var ended: Item?

    /// The item a session is being chosen for, to add it to its queue.
    @Published var addsToSession: Item?

    /// The item whose cover or background is being chosen.
    @Published var choosesArtwork: Item?

    /// The item whose times it was played are shown.
    @Published var showsHistory: Item?

    /// The item a playlist is being chosen for, to add it to.
    @Published var picksPlaylist: Item?

    /// The photos that fill the screen, when one was opened.
    @Published var viewer: PhotoViewer?

    /// How far the photos are that are being sent to the server; `nil`
    /// when none are.
    @Published var uploading: Uploading?

    /// The files that are being sent into a library; `nil` when none are.
    @Published var libraryUpload: LibraryUpload?

    /// What plays elsewhere and which other players there are.
    @Published private(set) var remote: RemoteState?

    /// Whether copies are being fetched.
    @Published private(set) var downloading = false

    /// How far the copy of each item is, from 0 to 1; absent when not known.
    @Published private(set) var downloadProgress: [String: Double] = [:]

    /// Counts up when what is kept on this device changed.
    @Published private(set) var downloadsVersion = 0

    /// Whether the player fills the screen.
/// The page whose bar lies on a picture, if the one in view does: there
    /// the way back is white.
    @Published var whiteBar: UUID?

        @Published var playerOpen = false

    /// An item that was partly watched and asks where to start.
    @Published private(set) var asksResume: Item?

    /// The sentence for the user that shows now.
    @Published var message: Message?

    /// The page that shows in the browser, over the app.
    @Published var browserPage: BrowserPage?

    /// Counts up when what the start page shows may have changed.
    @Published private(set) var homeVersion = 0

    /// How far adding a server is: choosing its kind, or signing in to one.
    @Published var signInStep: SignInStep = .choose
    /// The address and the name of a Jellyfin account whose session ran out, to sign in again.
    var jellyfinAgain: (String, String)?
    /// The code of a Jellyfin server that waits to be approved on another device.
    @Published private(set) var jellyfinCode: String?

    private var login: Task<Void, Never>?

    #if os(macOS)
    /// What takes a while right now, in words, for the page that waits for it.
    @Published private(set) var working: String?
    #endif

    /// Whether the last start ended on a server that did not answer, rather
    /// than on one that refused.
    private var unreachable = false

    private init() {
        let events = Core.shared.events
        Task { [weak self] in
            for await event in events {
                await self?.hear(event)
            }
        }
        Task { await start() }
    }

    // MARK: Telling the user

    /// Shows the user a sentence.
    func say(_ text: String) {
        if !text.isEmpty {
            message = Message(text: text)
        }
    }

    /// Opens a page in the browser, over the app.
    func browse(_ address: String) {
        if let url = URL(string: address) {
            browserPage = BrowserPage(url: url)
        }
    }

    /// Does `work`, and tells the user when it fails.
    func act(_ work: @escaping () async throws -> Void) {
        Task { await guarded(work) }
    }

    /// Asks the server to fetch an episode it only knows from the feed of
    /// its podcast: it cannot be played before that.
    func fetchPending(_ item: Item) {
        Task {
            do {
                try await bridge.fetchPending(id: item.id)
                say(L("fetching_episode"))
            } catch {
                NSLog("girens: %@", String(describing: error))
                say(L("fetch_episode_failed"))
                return
            }
            // The server needs a moment: then the pages that list the
            // episode ask again, and show it as one that can be played.
            try? await Task.sleep(for: .seconds(5))
            homeVersion += 1
        }
    }

    @discardableResult
    private func guarded(_ work: () async throws -> Void) async -> Bool {
        do {
            try await work()
            return true
        } catch is CancellationError {
            return false
        } catch {
            NSLog("girens: %@", String(describing: error))
            say(said(error))
            return false
        }
    }

    // MARK: The sleep timer

    /// Pauses once so many items have played, the one that plays among
    /// them; `nil` lets it play on.
    func sleepAfter(items: Int?) {
        sleepIn(minutes: nil)
        sleepItems = items
    }

    /// Starts the timer as the user set it for the night, when it is night
    /// and none runs.
    private func sleepByItself() {
        if sleeps || !SleepPrefs.auto || !SleepPrefs.isNight() {
            return
        }
        if SleepPrefs.countsItems {
            sleepAfter(items: SleepPrefs.items)
            say(LP("sleep_started_items", SleepPrefs.items))
        } else {
            sleepIn(minutes: SleepPrefs.minutes)
            say(L("sleep_started", SleepPrefs.minutes))
        }
    }

    /// Pauses what plays after so many minutes; `nil` lets it play on.
    func sleepIn(minutes: Int?) {
        sleep?.cancel()
        sleep = nil
        sleepItems = nil
        sleepAt = minutes.map { Date().addingTimeInterval(Double($0) * 60) }
        guard let minutes else { return }
        sleep = Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(minutes) * 60_000_000_000)
            guard !Task.isCancelled, let self else { return }
            self.sleepAt = nil
            await self.guarded { try await bridge.pause() }
        }
    }

    // MARK: Books

    /// Opens what there is to read of a book: the text rather than the
    /// pictures of its pages.
    func read(_ book: BookInfo) {
        guard let file = book.files.first(where: { $0.format == .epub })
            ?? book.files.first(where: { $0.format != .other }) else {
            return
        }
        reading = Reading(book: book, file: file)
    }

    // MARK: Changing what the server holds

    /// Changes what the server holds (a playlist, say) and has the pages
    /// ask again.
    func change(_ work: @escaping () async throws -> Void) {
        act {
            try await work()
            self.homeVersion += 1
        }
    }

    /// Changes photos and has whoever lists them ask again.
    func changePhotos(_ work: @escaping () async throws -> Void) {
        act {
            try await work()
            self.photosVersion += 1
        }
    }

    /// Something on the server changed that pages show.
    func changed() {
        homeVersion += 1
    }

    // MARK: Copies on this device

    /// What is kept on this device changed: the pages that list it ask again.
    func keptChanged() {
        downloadsVersion += 1
    }

    private func refreshRemote() async {
        remote = try? await bridge.remoteState()
    }

    /// Keeps nothing on this device any more: no item and no book.
    func keepNothing() {
        act {
            try await bridge.cancelDownloads()
            for entry in try await bridge.kept() {
                try await bridge.stopKeeping(id: entry.id)
            }
            for book in bridge.keptBooks() {
                bridge.forgetBook(fileId: book.fileId)
            }
            try await bridge.runDownloads()
            self.downloadsVersion += 1
        }
    }

    /// Keeps an item on this device, or no longer. With `next`, only so
    /// many episodes from where the user is, which make room as they are
    /// watched.
    ///
    /// A video is kept as `quality` says: the file as it is, or converted
    /// to a height. Without one it is music or a book, which goes by the
    /// setting for smaller copies.
    func keep(_ item: Item, keep: Bool, next: Int? = nil, quality: KeepQuality? = nil) {
        act {
            if keep {
                let converted: Bool
                var height: UInt32?
                switch quality {
                case .original: converted = false
                case .height(let high): (converted, height) = (true, high)
                case nil: converted = DownloadPrefs.smaller
                }
                try await bridge.keep(kept: Kept(
                    id: item.id, converted: converted,
                    onlyUnwatched: next != nil, maxItems: next.map(UInt32.init), height: height
                ))
            } else {
                try await bridge.stopKeeping(id: item.id)
            }
            // Taking away needs no network; fetching may have to wait for one.
            if !keep || DownloadPrefs.mayRun() {
                try await bridge.runDownloads()
            } else {
                self.say(L("download_waits_for_wifi"))
            }
            self.downloadsVersion += 1
        }
    }

    private func hear(_ event: DownloadEvent) {
        switch event {
        case .busy(let busy):
            downloading = busy
            if !busy {
                downloadProgress = [:]
            }
            downloadsVersion += 1
        case .progress(let id, let fraction):
            if let fraction {
                downloadProgress[id] = fraction
            }
        case .ended(let item):
            downloadProgress[item.id] = nil
            downloadsVersion += 1
        case .listChanged:
            downloadsVersion += 1
        case .wanted:
            // Something was watched or played that another copy follows.
            if DownloadPrefs.mayRun() {
                act { try await bridge.runDownloads() }
            }
        case .started:
            break
        }
    }

    // MARK: Starting and the servers

    private func start() async {
        unreachable = false
        do {
            try await bridge.prepare()
            await loadAccounts()
            if !accounts.contains(where: \.active) {
                stage = accounts.isEmpty ? .signIn : .servers
                return
            }
            _ = try await bridge.restoreAccount()
            if try await bridge.connectStoredServer() {
                await connected()
                return
            }
        } catch BridgeError.Network(let message) {
            say(message)
            unreachable = true
            toOverview()
            return
        } catch {
            // Choosing or signing in again is what is left.
        }
        await chooseOrSignIn()
    }

    private func loadAccounts() async {
        accounts = (try? await bridge.accounts()) ?? []
    }

    /// Asks each server whether it answers, for the overview.
    private func checkReachable() {
        reachable = [:]
        for account in accounts {
            Task {
                let answers = (try? await bridge.accountReachable(id: account.id)) ?? false
                self.reachable[account.id] = answers
            }
        }
    }

    /// To the overview of the servers; what is connected stays so.
    func toOverview() {
        Task {
            await loadAccounts()
            stage = accounts.isEmpty ? .signIn : .servers
            checkReachable()
        }
    }

    /// Where going back from the overview or from adding a server leads.
    private var behindOverview: Stage? {
        let server = connectedTo.map { Stage.connected(server: $0) }
        switch stage {
        case .servers:
            return server
        case .signIn where signInStep != .choose:
            return .signIn
        case .signIn where !accounts.isEmpty:
            return .servers
        case .chooseServer:
            return server ?? (accounts.count > 1 ? .servers : nil)
        default:
            return nil
        }
    }

    var canLeaveOverview: Bool { behindOverview != nil }

    /// Away from the overview or from adding a server, to where one was.
    func leaveOverview() {
        // From signing in to one kind of server back to choosing the kind.
        if stage == .signIn && signInStep != .choose {
            signInStep = .choose
            return
        }
        if let behind = behindOverview {
            stage = behind
        }
    }

    /// The name of the server that is connected, for the overview.
    var connectedName: String? { connectedTo?.name }

    func addServer() {
        signInStep = .choose
        stage = .signIn
    }

    /// To what is kept on this device, for when no server answers.
    func toOffline() {
        stage = .offline
    }

    /// Opens one of the servers of the overview.
    func openAccount(_ account: Account) {
        if account.active, let server = connectedTo {
            stage = .connected(server: server)
            return
        }
        stage = .starting
        Task {
            forget()
            await guarded { try await bridge.switchAccount(id: account.id) }
            await start()
            // An Ister server that answers but lets nobody in: the sign-in
            // to it ran out, and signing in again is what opens it.
            if stage == .servers, !unreachable, account.kind == .ister, let address = account.serverUrl {
                signInIster(address)
            }
            // A Jellyfin server that no longer takes the session: its
            // address and the name are filled in to sign in again.
            if stage == .servers, !unreachable, account.kind == .jellyfin, let address = account.serverUrl {
                jellyfinAgain = (address, account.name)
                signInStep = .jellyfin
                stage = .signIn
            }
        }
    }

    /// Forgets a server and its sign-in on this device.
    func removeAccount(_ account: Account) {
        Task {
            if account.active {
                forget()
            }
            await guarded { try await bridge.removeAccount(id: account.id) }
            toOverview()
        }
    }

    /// Nothing is connected any more, or is about not to be.
    private func forget() {
        connectedTo = nil
        playing = nil
        playerOpen = false
        sections = []
        librarySection = nil
        searchSection = nil
        sorts = [:]
        views = [:]
        query = ""
        stacks = [:]
        tab = .home
    }

    private func chooseOrSignIn() async {
        let servers = (try? await bridge.servers()) ?? []
        await loadAccounts()
        if servers.count == 1 {
            connect(servers[0].id)
            return
        }
        if !servers.isEmpty {
            stage = .chooseServer(servers: servers)
        } else if !accounts.isEmpty {
            stage = .servers
            checkReachable()
        } else {
            stage = .signIn
        }
    }

    private func connected() async {
        // What another server answered is not what this one has.
        Answers.clear()
        guard let server = (try? await bridge.server()) ?? nil else {
            await chooseOrSignIn()
            return
        }
        forget()
        await loadAccounts()
        connectedTo = server
        stage = .connected(server: server)
        homeVersion += 1
        await refreshPlayer()
        await refreshRemote()
        inPhotos = false
        viewer = nil
        inComics = nil
        reading = nil
        comicLibraries = (try? await bridge.comicLibraries()) ?? []
        photoConfig = try? await bridge.photoConfig()
        downloading = (try? await bridge.downloadsBusy()) ?? false
        sections = (try? await bridge.sections()) ?? []
        #if os(macOS)
        // A computer that was added to this cluster goes on transcoding for it.
        try? await bridge.resumeHelpingTranscode()
        // A window opens on the library it was closed on.
        if tab == .home, pages.isEmpty, let last = UserDefaults.standard.string(forKey: lastLibraryKey),
           let section = sections.first(where: { $0.id == last }) {
            showLibrary(section)
        }
        #endif
    }

    /// Whether the server lets the user keep copies on this device.
    var canDownload: Bool { connectedTo?.canDownload == true }

    /// Whether the server keeps playlists that hold whatever fits their rules.
    var canSmartPlaylists: Bool { connectedTo?.canSmartPlaylists == true }

    /// The account whose server is connected.
    var account: Account? { accounts.first(where: \.active) }

    func connect(_ server: String) {
        Task {
            busy = true
            let done = await guarded { try await bridge.connectServer(id: server) }
            busy = false
            if done {
                await connected()
            }
        }
    }

    func signInPlex() {
        login = Task {
            await guarded {
                let started = try await bridge.startPlexLogin()
                self.stage = .waiting(login: started, plex: true)
                self.browse(started.url)
                while !(try await bridge.finishPlexLogin()) {
                    try await Task.sleep(nanoseconds: 2_000_000_000)
                }
                self.browserPage = nil
                await self.chooseOrSignIn()
            }
            if stage.isWaiting {
                stage = .signIn
            }
        }
    }

    /// Signs in at plex.tv without the browser; `code` is empty without
    /// two-factor authentication.
    func signInPlexPassword(name: String, password: String, code: String) {
        Task {
            busy = true
            let done = await guarded {
                try await bridge.plexPasswordLogin(
                    login: name.trimmingCharacters(in: .whitespaces),
                    password: password,
                    verificationCode: code.trimmingCharacters(in: .whitespaces)
                )
            }
            busy = false
            if done {
                await chooseOrSignIn()
            }
        }
    }

    /// Connects to a Plex server by its address and a token, without a
    /// plex.tv account.
    func connectPlexServer(url: String, token: String) {
        Task {
            busy = true
            let done = await guarded {
                try await bridge.connectUrl(
                    url: url.trimmingCharacters(in: .whitespaces),
                    token: token.trimmingCharacters(in: .whitespaces)
                )
            }
            busy = false
            if done {
                await connected()
            }
        }
    }

    /// The name of the Ister server at `address`, or `nil` when none
    /// answers there.
    func findIster(_ address: String) async -> String? {
        try? await bridge.findIster(address: address.trimmingCharacters(in: .whitespaces))
    }

    func signInIster(_ address: String) {
        login = Task {
            busy = true
            await guarded {
                let started = try await bridge.startIsterLogin(
                    address: address.trimmingCharacters(in: .whitespaces)
                )
                self.busy = false
                self.stage = .waiting(login: started, plex: false)
                self.browse(started.url)
                try await bridge.finishIsterLogin()
                self.browserPage = nil
                await self.connected()
            }
            busy = false
            if stage.isWaiting {
                stage = .signIn
            }
        }
    }

    #if os(macOS)
    /// Whether this app came with a server to run on this computer: whether
    /// to offer "I have no server".
    var hasLocalServer: Bool { bridge.hasLocalServer() }

    /// Starts the server that came with the app on this computer. A new one
    /// goes on to the questions it is set up with; one that was set up
    /// before is signed in to like any other.
    func startLocalServer() {
        guard !busy else { return }
        Task {
            busy = true
            working = L("local_starting")
            var started: LocalServer?
            do {
                started = try await bridge.startLocalServer()
            } catch {
                // What the server says is wrong is written for the user; the
                // rest is in the log of the server, which the message ends with.
                NSLog("girens: %@", String(describing: error))
                say(L("local_not_started", said(error)))
            }
            working = nil
            busy = false
            // The user went elsewhere while it started: the server runs,
            // and is there when asked for again.
            guard let started, stage == .signIn, signInStep == .choose else { return }
            if started.needsSetup {
                signInStep = .local
            } else {
                signInIster(started.address)
            }
        }
    }

    /// Makes the account that runs the new server on this computer, and
    /// gives the server what was chosen for it.
    func setUpLocalServer(username: String, password: String, settings: LocalServerSettings) {
        guard !busy else { return }
        Task {
            busy = true
            working = L("local_setting_up")
            var done = false
            do {
                try await bridge.setUpLocalServer(username: username, password: password, name: "")
                done = true
            } catch {
                NSLog("girens: %@", String(describing: error))
                say(L("local_not_started", said(error)))
            }
            if done {
                // The account is there now; settings that are refused can be
                // put right from the settings, so they do not undo the sign-in.
                do {
                    try await bridge.saveLocalServerSettings(settings: settings)
                } catch {
                    NSLog("girens: %@", String(describing: error))
                    say(L("local_settings_refused") + ": " + said(error))
                }
            }
            working = nil
            busy = false
            if done {
                await connected()
            }
        }
    }
    #endif

    /// The Jellyfin server at `address`, or `nil` when none answers there.
    func findJellyfin(_ address: String) async -> JellyfinFound? {
        try? await bridge.findJellyfin(address: address.trimmingCharacters(in: .whitespaces))
    }

    func signInJellyfin(address: String, name: String, password: String) {
        Task {
            busy = true
            var done = false
            do {
                try await bridge.jellyfinLogin(
                    address: address.trimmingCharacters(in: .whitespaces),
                    name: name.trimmingCharacters(in: .whitespaces),
                    password: password
                )
                done = true
            } catch BridgeError.Unauthorized {
                say(L("jellyfin_refused"))
            } catch {
                NSLog("girens: %@", String(describing: error))
                say(said(error))
            }
            busy = false
            if done {
                jellyfinAgain = nil
                await connected()
            }
        }
    }

    /// Signs in with a code (Quick Connect), which is shown until it was
    /// approved elsewhere.
    func signInJellyfinCode(_ address: String) {
        login = Task {
            busy = true
            await guarded {
                self.jellyfinCode = try await bridge.startJellyfinCode(
                    address: address.trimmingCharacters(in: .whitespaces)
                )
                self.busy = false
                while try await !bridge.finishJellyfinCode() {
                    try await Task.sleep(nanoseconds: 2_000_000_000)
                }
                self.jellyfinCode = nil
                self.jellyfinAgain = nil
                await self.connected()
            }
            busy = false
            jellyfinCode = nil
        }
    }

    func cancelJellyfinCode() {
        login?.cancel()
        jellyfinCode = nil
        busy = false
        act { try await bridge.cancelLogin() }
    }

    func cancelSignIn() {
        login?.cancel()
        browserPage = nil
        stage = .signIn
        act { try await bridge.cancelLogin() }
    }

    /// To the list of servers of the account, to use another.
    func otherServer() {
        Task {
            let servers = (try? await bridge.servers()) ?? []
            if !servers.isEmpty {
                stage = .chooseServer(servers: servers)
            }
        }
    }

    func signOut() {
        if let account {
            removeAccount(account)
        }
    }

    // MARK: Where the user is

    func open(_ page: Page) {
        // A chapter stands for its book, which is what it opens: a book is
        // taken as a whole.
        if case .details(let item) = page, item.id.hasPrefix("chapter-"), let book = item.parentId {
            act { self.pages.append(.details(item: try await bridge.item(id: book))) }
            return
        }
        pages.append(page)
    }

    /// Has the page of `item` show its new name.
    func renamed(_ item: Item, name: String) {
        guard let at = pages.lastIndex(where: {
            if case .details(let shown) = $0 { return shown.id == item.id }
            return false
        }) else {
            return
        }
        var named = item
        named.title = name
        pages[at] = .details(item: named)
    }

    /// To a tab; to its first page when it is showing already.
    func select(_ to: Tab) {
        aside = nil
        if to == tab {
            pages = []
        } else {
            tab = to
        }
    }

    /// The library tab with this library.
    func showLibrary(_ section: Section) {
        librarySection = section
        tab = .library
        pages = []
    }

    /// The search tab, looking in this library.
    func searchIn(_ section: Section) {
        searchSection = section
        tab = .search
        pages = []
    }

    func refreshLibrary() {
        libraryVersion += 1
    }

    /// The kind of items a library is browsed by, when that is not what it
    /// holds itself: the albums or tracks of music, the episodes of series.
    func browsedBy(_ section: Section) -> Kind? {
        guard let kind = views[section.uuid], kind != section.kind, section.kinds.contains(kind) else {
            return nil
        }
        return kind
    }

    /// Browses a library by another kind of items, and remembers that.
    func browseBy(_ section: Section, kind: Kind) {
        views[section.uuid] = kind
        act { try await bridge.setSectionView(uuid: section.uuid, of: kind == section.kind ? nil : kind) }
    }

    /// The order a library is in, for what it is browsed by now.
    func sortOf(_ section: Section) -> String? {
        sorts[SortKey(uuid: section.uuid, of: browsedBy(section))]
    }

    /// Browses a library in another order, and remembers that.
    func sort(_ section: Section, sort: String) {
        let of = browsedBy(section)
        sorts[SortKey(uuid: section.uuid, of: of)] = sort
        act { try await bridge.setSectionSort(uuid: section.uuid, of: of, sort: sort) }
    }

    /// Finds out what a library was browsed by last, and in which order.
    func recallView(_ section: Section) async {
        do {
            let asked = try await bridge.sectionView(uuid: section.uuid)
            let kind = views[section.uuid] ?? asked ?? section.kind
            let of = kind == section.kind ? nil : kind
            let known = SortKey(uuid: section.uuid, of: of)
            if sorts[known] == nil, let sort = try await bridge.sectionSort(uuid: section.uuid, of: of) {
                sorts[known] = sort
            }
            // Last: the library shows from here on, and then in its order.
            if views[section.uuid] == nil {
                views[section.uuid] = kind
            }
        } catch {
            // As the server has it then.
            if views[section.uuid] == nil {
                views[section.uuid] = section.kind
            }
        }
    }

    func shuffle(_ section: Section) {
        play(section, shuffle: true)
    }

    /// Plays a library as it is browsed: in its order, or shuffled.
    func play(_ section: Section, shuffle: Bool) {
        act {
            try await bridge.playSection(
                section: section.id, of: self.browsedBy(section), sort: self.sortOf(section), shuffle: shuffle
            )
        }
    }

    /// One page back within the tab that shows.
    func back() {
        if !pages.isEmpty {
            pages.removeLast()
        }
    }

    // MARK: Playing

    func play(_ item: Item, shuffle: Bool = false, start: Start = .ask) {
        // What the server has yet to fetch cannot be played: it is asked for.
        if item.pending {
            fetchPending(item)
            return
        }
        // The page of a video opens at once: the server takes a moment to make the queue,
        // and until then nothing would tell that the tap was taken. Not when the core is
        // to ask where to start first. The core tells when it does not start after all.
        var asks = false
        if case .ask = start {
            asks = item.viewOffsetMs > 0
        }
        let shown = item.isVideo && playing == nil && !asks
        if shown {
            ended = nil
            begins = true
            playing = Playing(item: item, video: false, loading: true)
            playerOpen = true
        }
        act { try await bridge.play(id: item.id, shuffle: shuffle, start: start, shown: shown) }
    }

    /// Plays one of the lists of tracks of an artist from `track` on.
    func playArtistList(_ artist: String, list: ArtistList, track: Item) {
        act { try await bridge.playArtistList(artist: artist, list: list, track: track.id) }
    }

    func playFromPlaylist(_ playlist: Item, item: Item) {
        if item.pending {
            fetchPending(item)
            return
        }
        act { try await bridge.playPlaylistItem(playlist: playlist.id, item: item.id) }
    }

    func answerResume(_ start: Start?) {
        asksResume = nil
        act {
            if let start {
                try await bridge.startCurrent(start: start)
            } else {
                try await bridge.stop()
            }
        }
    }

    func stop() {
        playerOpen = false
        act { try await bridge.stop() }
    }

    private func refreshPlayer() async {
        player = try? await bridge.playerState()
    }

    private func hear(_ event: Event) async {
        switch event {
        case .message(let text):
            say(text)
        case .player(let event):
            await hear(event)
        case .downloads(let event):
            hear(event)
        case .remoteChanged:
            await refreshRemote()
        case .failure:
            break
        }
    }

    private func hear(_ event: PlayerEvent) async {
        switch event {
        case .busy(let busy):
            self.busy = busy
        case .loading(let item):
            ended = nil
            if playing == nil {
                begins = true
            }
            playing = Playing(item: item, video: playing?.video ?? false, loading: true)
            if item.isVideo {
                playerOpen = true
            }
        case .askResume(let item):
            asksResume = item
        case .started(let item, let video):
            // Another item began: one less to go before playback pauses.
            if let counted = sleepItems, !begins, let before = started, before != item.id {
                if counted <= 1 {
                    sleepItems = nil
                    await guarded { try await bridge.pause() }
                } else {
                    sleepItems = counted - 1
                }
            }
            started = item.id
            if begins {
                begins = false
                sleepByItself()
            }
            playing = Playing(item: item, video: video, loading: false)
            if video {
                playerOpen = true
            }
            await refreshPlayer()
        case .paused(let paused):
            playing?.paused = paused
        case .position(let positionMs):
            playing?.positionMs = Int64(positionMs)
        case .skippable(let part):
            playing?.skippable = part
        case .queueChanged, .streamsChanged:
            await refreshPlayer()
        case .repeatChanged(let `repeat`):
            self.repeat = `repeat`
        case .speedChanged(let speed):
            self.speed = speed
        case .subtitles(let pictures):
            subtitles = pictures
        case .stopped:
            begins = false
            started = nil
            // A queue of music that played to its end, and was not stopped:
            // the last of it was nearly over and nothing came after.
            let last = playing
            let length = Int64(last?.item.durationMs ?? 0)
            if let last, !last.video, !last.loading, player?.hasNext != true, length > 0,
               last.positionMs >= length - endingMs {
                ended = last.item
            } else {
                ended = nil
            }
            playing = nil
            playerOpen = false
            asksResume = nil
            subtitles = nil
            sleepIn(minutes: nil)
            // What was watched moved on the start page.
            homeVersion += 1
            await refreshPlayer()
        case .mpvCreated, .following, .passedThrough, .receiverChanged:
            break
        }
    }
}
