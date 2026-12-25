import Foundation
#if canImport(UIKit)
import UIKit
#endif

/// The core of Girens, started once for the application.
@MainActor
final class Core {
    static let shared = Core()

    let bridge: Bridge

    /// What the core reports, in the order it happened, for the one who
    /// reads it: the model of the app.
    let events: AsyncStream<Event>

    private init() {
        let support = ownFolder(.applicationSupportDirectory)
        let caches = ownFolder(.cachesDirectory)
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
        let (events, reported) = AsyncStream.makeStream(
            of: Event.self, bufferingPolicy: .bufferingNewest(512)
        )
        self.events = events
        DownloadPrefs.start()
        // Before the first request: where the core may open no connection
        // of its own, the system makes its requests.
        if httpIsCarried() {
            carryHttpBy(host: SystemHttp.shared)
        }
        do {
            bridge = try Bridge.start(
                config: Config(
                    configDir: support.appendingPathComponent("config").path,
                    cacheDir: caches.appendingPathComponent("cache").path,
                    version: version ?? "0",
                    deviceName: deviceName,
                    languages: Locale.preferredLanguages
                ),
                settings: DefaultsSettings(),
                keys: KeychainKeys(),
                device: Storage(),
                listener: Relay(reported)
            )
        } catch {
            // It starts once in a process and has nothing that can fail but
            // making its thread: without it there is no app.
            fatalError("The core did not start: \(said(error))")
        }
        PlayerEngine.shared.connect(to: bridge)
    }
}

/// The core, for whoever asks something of it.
@MainActor var bridge: Bridge { Core.shared.bridge }

/// Takes what the core reports, on its thread, to whoever reads the events.
private final class Relay: Listener, @unchecked Sendable {
    private let reported: AsyncStream<Event>.Continuation

    init(_ reported: AsyncStream<Event>.Continuation) {
        self.reported = reported
    }

    func event(event: Event) {
        reported.yield(event)
    }
}
