// How a Swift application uses girens-bridge. `build-aux/swift-bindings.sh`
// has the Swift compiler check this against the generated bindings, so it
// keeps telling the truth.
//
// The four classes are what the application brings: where settings and
// tokens are kept, how much room the disk has, and who hears what happens.
// A real application keeps settings in UserDefaults and tokens in the
// Keychain; these keep them only for as long as the program runs.

import Foundation

final class Memory: SettingsStore, KeyStore, @unchecked Sendable {
    private let lock = NSLock()
    private var values: [String: String] = [:]

    func read(key: String) -> String? {
        lock.withLock { values[key] }
    }

    func write(key: String, value: String) {
        lock.withLock { values[key] = value }
    }

    func lookup(key: String) throws -> String? {
        read(key: key)
    }

    func store(key: String, label: String, token: String) throws {
        write(key: key, value: token)
    }

    func clear(key: String) throws {
        lock.withLock { _ = values.removeValue(forKey: key) }
    }
}

final class Disk: Device {
    func freeSpace(path: String) -> UInt64? {
        let values = try? URL(fileURLWithPath: path).resourceValues(forKeys: [.volumeAvailableCapacityKey])
        return values?.volumeAvailableCapacity.map(UInt64.init)
    }
}

/// Events come on the thread of the core: hand them to the main thread
/// before touching the interface.
final class Printer: Listener {
    func event(event: Event) {
        switch event {
        case .message(let text):
            print("message: \(text)")
        case .failure:
            print("something failed")
        case .player(.mpvCreated(let handle)):
            // An `mpv_handle *`, to make a render context on for the video.
            print("mpv is at \(UnsafeRawPointer(bitPattern: UInt(handle))!)")
        case .player(.started(let item, let video)):
            print("playing \(item.title)\(video ? "" : " (sound only)")")
        case .player(.position(let positionMs)):
            print("at \(positionMs / 1000) s")
        case .player, .downloads, .remoteChanged:
            break
        }
    }
}

func example(url: String, token: String) async throws {
    let home = FileManager.default.temporaryDirectory.appendingPathComponent("girens-example")
    let memory = Memory()
    let bridge = try Bridge.start(
        config: Config(
            configDir: home.appendingPathComponent("config").path,
            cacheDir: home.appendingPathComponent("cache").path,
            version: "1.0",
            deviceName: "Example",
            languages: ["en"]
        ),
        settings: memory,
        keys: memory,
        device: Disk(),
        listener: Printer()
    )
    try await bridge.prepare()

    do {
        try await bridge.connectUrl(url: url, token: token)
    } catch BridgeError.Unauthorized(let message) {
        print("the server does not take this token: \(message)")
        return
    }

    for section in try await bridge.sections() {
        print("\(section.title) (\(section.kind))")
    }
    if let first = try await bridge.onDeck().first {
        try await bridge.play(id: first.id, shuffle: false, start: .resume, shown: false)
        try await Task.sleep(nanoseconds: 10_000_000_000)
        let state = try await bridge.playerState()
        print("\(state.current?.title ?? "nothing") at \(state.positionMs) ms")
    }
    try await bridge.shutdown()
}
