#if os(macOS)
import AppKit
import SwiftUI

/// What the menu bar of a Mac has for the app: playing, and looking again
/// at what the server has.
struct MacCommands: Commands {
    @ObservedObject var model: AppModel

    var body: some Commands {
        // One window, so nothing to make a new one of.
        CommandGroup(replacing: .newItem) {}
        CommandGroup(replacing: .appSettings) {
            Button(L("settings") + "…") { model.select(.settings) }
                .keyboardShortcut(",")
                .disabled(!model.stage.isConnected)
        }
        CommandGroup(after: .toolbar) {
            Button(L("refresh")) { model.refreshLibrary() }
                .keyboardShortcut("r")
                .disabled(!model.stage.isConnected)
            Button(L("search")) { model.searchAsked += 1 }
                .keyboardShortcut("f")
                .disabled(!model.stage.isConnected)
            Button(L("back")) { model.back() }
                .keyboardShortcut("[")
                .disabled(model.pages.isEmpty)
            Divider()
            Button(L("home")) {
                model.select(.home)
                model.pages = []
            }
            .keyboardShortcut("0")
            .disabled(!model.stage.isConnected)
            // The libraries by their place down the side.
            ForEach(Array(model.sections.prefix(9).enumerated()), id: \.element.id) { place, section in
                Button(section.title.capitalizedFirst) {
                    if section.id != (model.librarySection ?? model.sections.first)?.id {
                        model.browsing = false
                    }
                    model.inPhotos = false
                    model.inComics = nil
                    model.showLibrary(section)
                }
                .keyboardShortcut(KeyEquivalent(Character(String(place + 1))))
            }
        }
        CommandMenu(L("playback")) {
            let playing = model.playing
            Button(playing?.paused == false ? L("pause") : L("play")) {
                model.act { try await bridge.playPause() }
            }
            .keyboardShortcut("p")
            .disabled(playing == nil)
            Button(L("next")) { model.act { try await bridge.next() } }
                .keyboardShortcut(.rightArrow)
                .disabled(model.player?.hasNext != true)
            Button(L("previous")) { model.act { try await bridge.previous() } }
                .keyboardShortcut(.leftArrow)
                .disabled(playing == nil)
            Divider()
            Button(L("stop")) { model.stop() }
                .keyboardShortcut(".")
                .disabled(playing == nil)
        }
    }
}

/// The parts of a server down the side of the window: the start, the
/// search, each library, and the settings.
struct MacSidebar: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    /// What a line of the side stands for.
    private enum Place: Hashable {
        case home, search, settings, photos, playlists, devices, admin
        case library(String)
        case comics(String)
    }

    /// Who runs the server gets the page to do so.
    @State private var admin = false

    /// The page chosen here that shows in place of the first one of the tab.
    private var aside: Page? {
        model.aside?.tab == model.tab ? model.aside?.page : nil
    }

    /// Shows a page as the first one of a tab.
    private func show(_ page: Page, in tab: Tab) {
        model.select(tab)
        model.pages = []
        model.aside = AppModel.Aside(tab: tab, page: page)
    }

    private var place: Place {
        switch model.tab {
        case .home: return aside == .playlists ? .playlists : .home
        case .search: return .search
        case .settings:
            switch aside {
            case .settings(part: .devices): return .devices
            case .settings(part: .server): return .admin
            default: return .settings
            }
        case .library:
            if model.inPhotos {
                return .photos
            }
            if let comics = model.inComics {
                return .comics(comics.id)
            }
            return (model.librarySection ?? model.sections.first).map { .library($0.id) } ?? .home
        }
    }

    var body: some View {
        List(selection: Binding<Place?>(get: { place }, set: { if let to = $0 { go(to) } })) {
            line(L("home"), "house", Place.home)
            SwiftUI.Section(L("libraries")) {
                ForEach(model.sections, id: \.id) { section in
                    line(section.title.capitalizedFirst, section.symbol, Place.library(section.id))
                }
                ForEach(model.comicLibraries, id: \.id) { comics in
                    line(comics.title.capitalizedFirst, "book.pages", Place.comics(comics.id))
                }
                if model.photoConfig?.available == true {
                    line(L("photos"), "photo.on.rectangle", Place.photos)
                }
            }
            SwiftUI.Section(L("more")) {
                line(L("playlists"), "music.note.list", Place.playlists)
                if model.account?.kind == .ister {
                    line(L("devices"), "laptopcomputer.and.iphone", Place.devices)
                }
                if admin {
                    line(L("admin_server"), "server.rack", Place.admin)
                }
                // A line as the others: it is chosen and coloured as they are.
                line(L("settings"), "gearshape", Place.settings)
            }
        }
        .listStyle(.sidebar)
        .task(id: server.id) {
            admin = (try? await bridge.isAdmin()) ?? false
        }
        .navigationTitle(server.name ?? "Girens")
        .navigationSplitViewColumnWidth(min: 180, ideal: 210, max: 280)
    }

    /// A line of the side, as a button: the list tells only of a change of
    /// what is chosen, and a click on the line that is chosen already has to
    /// go back to its first page.
    private func line(_ title: String, _ symbol: String, _ to: Place) -> some View {
        Button {
            go(to)
        } label: {
            Label(title, systemImage: symbol)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .tag(to)
    }

    private func go(_ to: Place) {
        switch to {
        case .home:
            model.select(.home)
            model.pages = []
        case .search: model.select(.search)
        case .settings:
            model.select(.settings)
            model.pages = []
        case .playlists: show(.playlists, in: .home)
        case .devices: show(.settings(part: .devices), in: .settings)
        case .admin: show(.settings(part: .server), in: .settings)
        case .photos:
            model.inPhotos = true
            model.inComics = nil
            model.select(.library)
        case .comics(let id):
            model.inComics = model.comicLibraries.first { $0.id == id }
            model.inPhotos = false
            model.select(.library)
        case .library(let id):
            guard let section = model.sections.first(where: { $0.id == id }) else { return }
            if section.id != (model.librarySection ?? model.sections.first)?.id {
                model.browsing = false
            }
            model.inPhotos = false
            model.inComics = nil
            model.showLibrary(section)
        }
    }
}

private extension Section {
    /// The picture of a library by what it holds.
    var symbol: String {
        if id.hasPrefix("book-") { return "book" }
        if id.hasPrefix("podcast-") { return "mic" }
        switch kind {
        case .movie: return "film"
        case .show: return "tv"
        case .artist: return "music.note"
        case .photo: return "photo"
        default: return "square.stack"
        }
    }
}


/// The keys of a player on a Mac: space plays or pauses, the arrows go
/// back and on, F fills the screen and Escape leaves it or the player.
struct PlayerKeys: ViewModifier {
    @EnvironmentObject private var model: AppModel
    @FocusState private var focused: Bool

    func body(content: Content) -> some View {
        content
            .focusable()
            .focusEffectDisabled()
            .focused($focused)
            .onAppear { focused = true }
            .onKeyPress(.space) {
                model.act { try await bridge.playPause() }
                return .handled
            }
            .onKeyPress(.leftArrow) {
                model.act { try await bridge.seekBy(seconds: -10) }
                return .handled
            }
            .onKeyPress(.rightArrow) {
                model.act { try await bridge.seekBy(seconds: 30) }
                return .handled
            }
            .onKeyPress(characters: CharacterSet(charactersIn: "fF")) { _ in
                NSApp.keyWindow?.toggleFullScreen(nil)
                return .handled
            }
            .onKeyPress(.escape) {
                if let window = NSApp.keyWindow, window.styleMask.contains(.fullScreen) {
                    window.toggleFullScreen(nil)
                } else {
                    model.playerOpen = false
                }
                return .handled
            }
    }
}
#endif
