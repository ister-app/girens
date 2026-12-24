import SwiftUI
import WatchLink

/// Girens on an Apple Watch: what plays on the iPhone and on the other
/// players, to pause it, turn it up or choose something else. The watch
/// knows no server: it asks the app on the iPhone (`WatchHost` there), in
/// the words of `WatchLink`.
@main
struct GirensWatchApp: App {
    @StateObject private var store = WatchStore(phone: GirensWatchApp.phone())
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

    /// The iPhone, or with `-fixture <name>` a made-up one: for whoever
    /// tries the pages where there is no iPhone.
    @MainActor
    private static func phone() -> Phone {
        if let name = UserDefaults.standard.string(forKey: "fixture"), let fixture = Fixture(rawValue: name) {
            return MadeUpPhone(fixture)
        }
        return PairedPhone()
    }
}

/// The yellow of the chair, as it is on a dark page.
let girensYellow = Color(red: 0xE9 / 255, green: 0xC3 / 255, blue: 0x20 / 255)

/// The text `name` in the language of the user, with `values` in it.
func L(_ name: String, _ values: CVarArg...) -> String {
    let text = NSLocalizedString(name, comment: "")
    return values.isEmpty ? text : String(format: text, arguments: values)
}
