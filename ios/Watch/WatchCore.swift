#if CORE
import CryptoKit
import Foundation
import Security
import WatchKit
import WatchLink

/// The core of Girens on the watch itself, for a watch that reaches the
/// server without the iPhone.
///
/// It is the same core as in the app for the iPhone, with its requests
/// made by the system (`SystemHttp`): a watch lets an application open no
/// connection of its own. Who the user is it has from the iPhone, once
/// (`Passport`); to the server the watch is a device of its own.
///
/// Only in the app for a watch the core is built for: the newer ones. An
/// older watch asks the iPhone everything, as before.
@MainActor
final class WatchCore {
    static let shared = WatchCore()

    private var bridge: Bridge?
    private var connecting: Task<Bridge?, Never>?
    /// Why the server was not reached, for whoever looks into it.
    private(set) var trouble: String?

    private static func folder(_ kind: FileManager.SearchPathDirectory, _ name: String) -> URL {
        let folder = FileManager.default.urls(for: kind, in: .userDomainMask)[0].appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    private static let config = folder(.applicationSupportDirectory, "config")

    /// Whether the iPhone told who the user is.
    var hasPassport: Bool { UserDefaults.standard.string(forKey: "passport") != nil }

    /// What the server knows this watch by: the core makes it up the first
    /// time it starts, and keeps it with its settings.
    var ownDevice: String? {
        UserDefaults.standard.string(forKey: "setting.client-identifier").flatMap { $0.isEmpty ? nil : $0 }
    }

    /// What tells one passport from another, without keeping what is in it
    /// where it does not belong.
    private static func mark(of passport: Passport) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        let data = (try? encoder.encode(passport)) ?? Data()
        return SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    /// Takes over who the user is from the iPhone. The core reads that when
    /// it starts: one that runs already goes on as it was until the app is
    /// opened again.
    func take(_ passport: Passport) {
        let mark = Self.mark(of: passport)
        guard UserDefaults.standard.string(forKey: "passport") != mark else { return }
        for (key, value) in passport.settings where !Passport.ownSettings.contains(key) {
            UserDefaults.standard.set(value, forKey: "setting." + key)
        }
        let keys = WatchKeys()
        for (key, token) in passport.keys {
            try? keys.store(key: key, label: "Girens", token: token)
        }
        for (name, data) in passport.files where !name.contains("..") {
            let file = Self.config.appendingPathComponent(name)
            try? FileManager.default.createDirectory(
                at: file.deletingLastPathComponent(), withIntermediateDirectories: true
            )
            try? data.write(to: file, options: .atomic)
        }
        UserDefaults.standard.set(mark, forKey: "passport")
        NSLog("girens: core: took the account of the iPhone over")
    }

    /// The core, connected to the server of the user; `nil` when the iPhone
    /// has not told who that is, or the server is not reached.
    func connected() async -> Bridge? {
        guard hasPassport else { return nil }
        if let connecting {
            return await connecting.value
        }
        let task = Task { () -> Bridge? in
            do {
                let bridge = try self.started()
                try await bridge.prepare()
                _ = try await bridge.restoreAccount()
                guard try await bridge.connectStoredServer() else {
                    self.trouble = "no server to connect to"
                    return nil
                }
                self.trouble = nil
                return bridge
            } catch {
                self.trouble = String(describing: error)
                NSLog("girens: core: %@", String(describing: error))
                return nil
            }
        }
        connecting = task
        let bridge = await task.value
        if bridge == nil {
            // Asked again the next time: the network may be back by then.
            connecting = nil
        }
        return bridge
    }

    private func started() throws -> Bridge {
        if let bridge {
            return bridge
        }
        carryHttpBy(host: SystemHttp.shared)
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
        let bridge = try Bridge.start(
            config: Config(
                configDir: Self.config.path,
                cacheDir: Self.folder(.cachesDirectory, "cache").path,
                version: version ?? "0",
                deviceName: WKInterfaceDevice.current().name,
                languages: Locale.preferredLanguages
            ),
            settings: WatchSettings(),
            keys: WatchKeys(),
            device: WatchDevice(),
            listener: WatchListener()
        )
        self.bridge = bridge
        WatchEngine.shared.connect(to: bridge)
        StreamPlayer.shared.bridge = bridge
        return bridge
    }

    private static func said(_ error: Error) -> String {
        (error as? LocalizedError)?.errorDescription ?? String(describing: error)
    }

    /// How things stand for a watch that asks the server: nothing plays
    /// but what the watch plays itself, which it knows.
    private var snapshot: Snapshot { Snapshot(stage: .ready) }

    /// The answer the iPhone would give, from the server; `nil` when the
    /// watch does not reach it.
    func answer(_ ask: Ask) async -> Reply? {
        guard let bridge = await connected() else { return nil }
        do {
            switch ask {
            case .state:
                return Reply(snapshot: snapshot, carrying: carrying)
            case .browse(let item, let offset):
                let found = try await WatchBrowse.found(bridge, in: item, from: offset, lists: L("playlists"))
                return Reply(snapshot: snapshot, found: found.entries, more: found.more)
            case .deck:
                return Reply(snapshot: snapshot, deck: try await WatchBrowse.deck(bridge))
            case .shelf:
                return Reply(snapshot: snapshot, shelf: [], carrying: carrying)
            case .cover(let item, let picture, let pixels):
                guard let file = try await bridge.cover(
                    item: item, picture: picture, width: UInt32(pixels), height: UInt32(pixels)
                ), let data = try? Data(contentsOf: URL(fileURLWithPath: file)) else {
                    return Reply(refusal: .failed)
                }
                return Reply(image: data)
            case .play, .control, .queue, .skipTo:
                // Those are of the iPhone and of the other players.
                return Reply(snapshot: snapshot, refusal: .failed, message: L("watch_need_phone"))
            case .carry, .heard, .passport:
                return nil
            }
        } catch {
            NSLog("girens: core: %@", String(describing: error))
            return Reply(snapshot: snapshot, refusal: .failed, message: Self.said(error))
        }
    }

    // MARK: Fetching from the server

    /// A piece the watch fetched is there, with the picture of its group.
    var carried: ((Carried, Data?) -> Void)?
    var carryingChanged: (() -> Void)?
    /// What the watch is fetching, or just did: the newest last.
    private(set) var carrying: [Carrying] = []
    private var busy: [String: Task<Void, Never>] = [:]
    private static let made = folder(.cachesDirectory, "made")

    private func change(_ id: String, _ change: (inout Carrying) -> Void) {
        guard let index = carrying.firstIndex(where: { $0.id == id }) else { return }
        change(&carrying[index])
        carryingChanged?()
    }

    /// Fetches `id` from the server to keep on the watch: an album, a
    /// book, a list, or one piece. `nil` when the watch does not reach it.
    func carry(_ id: String) async -> Reply? {
        guard let bridge = await connected() else { return nil }
        guard busy[id] == nil else {
            return Reply(snapshot: snapshot, carrying: carrying)
        }
        do {
            let found = try await WatchBrowse.pieces(bridge, of: id)
            guard !found.items.isEmpty else {
                return Reply(snapshot: snapshot, refusal: .failed, message: L("watch_cannot_carry"))
            }
            carrying.removeAll { $0.id == id }
            carrying.append(Carrying(id: id, title: found.title, stage: .fetching, count: found.items.count))
            if carrying.count > 12 {
                carrying.removeFirst(carrying.count - 12)
            }
            busy[id] = Task {
                do {
                    try await self.fetch(bridge, found.items, as: id, title: found.title)
                    self.change(id) { $0.stage = .done }
                } catch {
                    NSLog("girens: core: fetching %@: %@", id, String(describing: error))
                    self.change(id) {
                        $0.stage = .failed
                        $0.message = Self.said(error)
                    }
                }
                self.busy[id] = nil
            }
            return Reply(snapshot: snapshot, carrying: carrying)
        } catch {
            return Reply(snapshot: snapshot, refusal: .failed, message: Self.said(error))
        }
    }

    private func fetch(_ bridge: Bridge, _ items: [Item], as group: String, title: String) async throws {
        try await WatchBrowse.fetch(bridge, items, as: group)
        var cover: Data?
        if let picture = items[0].cover,
           let file = try? await bridge.cover(item: items[0].id, picture: picture, width: 160, height: 160) {
            cover = try? Data(contentsOf: URL(fileURLWithPath: file))
        }
        for (index, item) in items.enumerated() {
            try await WatchBrowse.copied(bridge, item)
            let packed = try await WatchBrowse.pack(bridge, item, in: Self.made)
            let piece = WatchBrowse.carried(
                item, group: group, title: title, index: index, ending: packed.ending, bytes: packed.bytes,
                durationMs: packed.durationMs
            )
            try Task.checkCancellation()
            // The copy of the core under a second name, or what was made of it.
            guard Trunk.keep(packed.file, as: piece, linked: !packed.made) else {
                throw WatchBrowse.Trouble.noCopy
            }
            carried?(piece, cover)
            change(group) {
                $0.stage = .sending
                $0.done = index + 1
            }
        }
    }

    /// Tells the server how far the user got in what the watch fetched
    /// itself. `nil` when not all of it could be told from here: what the
    /// iPhone sent along is for the iPhone to tell.
    func heard(_ marks: [Mark]) async -> Reply? {
        guard let bridge = await connected() else { return nil }
        var all = true
        for mark in marks {
            guard (try? await bridge.isDownloaded(id: mark.item)) == true else {
                all = false
                continue
            }
            try? await bridge.copyPlayed(
                id: mark.item, positionMs: UInt64(max(0, mark.positionMs)),
                durationMs: mark.durationMs.map { UInt64(max(0, $0)) }
            )
        }
        return all ? Reply(snapshot: snapshot) : nil
    }

    // MARK: Playing from the server

    /// Plays `item` as the server sends it, from where the user was.
    func stream(_ item: String) async -> Bool {
        guard let bridge = await connected() else { return false }
        do {
            try await bridge.play(id: item, shuffle: false, start: .resume, shown: false)
            StreamPlayer.shared.look()
            return true
        } catch {
            NSLog("girens: core: playing %@: %@", item, String(describing: error))
            trouble = String(describing: error)
            return false
        }
    }

    /// What is in something of the library, asked of the server by the
    /// watch itself; `nil` when it does not reach the server.
    func found(in id: String?, from offset: Int, lists: String) async -> (entries: [Entry], more: Bool)? {
        guard let bridge = await connected() else { return nil }
        do {
            return try await WatchBrowse.found(bridge, in: id, from: offset, lists: lists)
        } catch {
            trouble = String(describing: error)
            NSLog("girens: core: %@", String(describing: error))
            return nil
        }
    }
}

/// The preferences of the core, in the defaults of the app.
private final class WatchSettings: SettingsStore, @unchecked Sendable {
    func read(key: String) -> String? {
        UserDefaults.standard.string(forKey: "setting." + key)
    }

    func write(key: String, value: String) {
        UserDefaults.standard.set(value, forKey: "setting." + key)
    }
}

/// The tokens of the servers, in the Keychain of the watch.
private final class WatchKeys: KeyStore, @unchecked Sendable {
    private func query(_ key: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "nl.g4d.Girens",
            kSecAttrAccount as String: key,
        ]
    }

    private func failed(_ status: OSStatus) -> HostError {
        HostError.Failed(reason: "Keychain error \(status)")
    }

    func lookup(key: String) throws -> String? {
        var asked = query(key)
        asked[kSecReturnData as String] = true
        asked[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: CFTypeRef?
        let status = SecItemCopyMatching(asked as CFDictionary, &found)
        if status == errSecItemNotFound {
            return nil
        }
        guard status == errSecSuccess, let data = found as? Data else { throw failed(status) }
        return String(data: data, encoding: .utf8)
    }

    func store(key: String, label: String, token: String) throws {
        SecItemDelete(query(key) as CFDictionary)
        var item = query(key)
        item[kSecAttrLabel as String] = label
        item[kSecValueData as String] = Data(token.utf8)
        // Also with the wrist down and the watch locked, once it was
        // unlocked: what it plays goes on then.
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw failed(status) }
    }

    func clear(key: String) throws {
        let status = SecItemDelete(query(key) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw failed(status) }
    }
}

private final class WatchDevice: Device, @unchecked Sendable {
    func freeSpace(path: String) -> UInt64? {
        let values = try? URL(fileURLWithPath: path).resourceValues(forKeys: [.volumeAvailableCapacityKey])
        return values?.volumeAvailableCapacity.map(UInt64.init)
    }
}

/// What the core reports: that its player changed is what the pages
/// want to know.
private final class WatchListener: Listener, @unchecked Sendable {
    func event(event: Event) {
        if case .player = event {
            Task { @MainActor in StreamPlayer.shared.look() }
        }
    }
}
#endif
