import SwiftUI
import WatchLink

/// Girens on an Apple Watch: what plays on the iPhone and on the other
/// players, to pause it, turn it up or choose something else. The watch
/// asks the app on the iPhone (`WatchHost` there), in the words of
/// `WatchLink`. What the iPhone sent along it plays by itself, with the
/// iPhone out of reach (`Carrier.swift`). A newer watch also has the core
/// of Girens, and reaches the server without the iPhone (`WatchCore`).
@main
struct GirensWatchApp: App {
    @StateObject private var store = GirensWatchApp.store()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            RootPage()
                .environmentObject(store)
                .tint(girensYellow)
                .onChange(of: phase, initial: true) { _, phase in
                    store.shows(phase == .active)
                }
        }
    }

    /// What the watch knows, with the iPhone and what the watch carries
    /// behind it; with `-fixture <name>` both are made up, for whoever
    /// tries the pages where there is no iPhone.
    @MainActor
    private static func store() -> WatchStore {
        if let name = UserDefaults.standard.string(forKey: "fixture"), let fixture = Fixture(rawValue: name) {
            return WatchStore(
                phone: MadeUpPhone(fixture), trunk: Trunk(madeUp: fixture.luggage), player: MadeUpPlayer()
            )
        }
        #if CORE
        let phone: Phone = DirectPhone()
        let player: OwnPlayer = BothPlayers(files: SoundPlayer(), stream: StreamPlayer.shared)
        #else
        let phone: Phone = PairedPhone()
        let player: OwnPlayer = SoundPlayer()
        #endif
        SystemPlaying.control(player)
        return WatchStore(phone: phone, trunk: Trunk(), player: player)
    }
}

/// The yellow of the chair, as it is on a dark page.
let girensYellow = Color(red: 0xE9 / 255, green: 0xC3 / 255, blue: 0x20 / 255)

/// The text `name` in the language of the user, with `values` in it.
func L(_ name: String, _ values: CVarArg...) -> String {
    let text = NSLocalizedString(name, comment: "")
    return values.isEmpty ? text : String(format: text, arguments: values)
}
