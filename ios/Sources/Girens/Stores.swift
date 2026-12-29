import Foundation
import Security

/// The preferences of the user, in the defaults of the app.
final class DefaultsSettings: SettingsStore, @unchecked Sendable {
    private let defaults = UserDefaults.standard

    /// What holds until the user chooses. The player tells what it plays, so
    /// a file is only converted as far as that is needed.
    private static let preferred = ["play-media-direct": "true"]

    func read(key: String) -> String? {
        defaults.string(forKey: "setting." + key) ?? Self.preferred[key]
    }

    func write(key: String, value: String) {
        defaults.set(value, forKey: "setting." + key)
    }
}

#if os(iOS)
/// The tokens of the servers, in the Keychain of the device.
final class KeychainKeys: KeyStore, @unchecked Sendable {
    private func query(_ key: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "nl.g4d.Girens",
            kSecAttrAccount as String: key,
        ]
    }

    private func failed(_ status: OSStatus) -> HostError {
        let text = SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)"
        return HostError.Failed(reason: text)
    }

    /// Every token there is, by its key: for a watch of the user that
    /// reaches the server by itself.
    func all() -> [String: String] {
        let asked: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "nl.g4d.Girens",
            kSecMatchLimit as String: kSecMatchLimitAll,
            kSecReturnAttributes as String: true,
            kSecReturnData as String: true,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(asked as CFDictionary, &found) == errSecSuccess,
              let items = found as? [[String: Any]] else { return [:] }
        var keys: [String: String] = [:]
        for item in items {
            if let key = item[kSecAttrAccount as String] as? String, let data = item[kSecValueData as String] as? Data,
               let token = String(data: data, encoding: .utf8) {
                keys[key] = token
            }
        }
        return keys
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
        guard status == errSecSuccess, let data = found as? Data else {
            throw failed(status)
        }
        return String(data: data, encoding: .utf8)
    }

    func store(key: String, label: String, token: String) throws {
        SecItemDelete(query(key) as CFDictionary)
        var kept = query(key)
        kept[kSecAttrLabel as String] = label
        kept[kSecValueData as String] = Data(token.utf8)
        // Also for what plays or fetches while the phone is locked.
        kept[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        let status = SecItemAdd(kept as CFDictionary, nil)
        guard status == errSecSuccess else {
            throw failed(status)
        }
    }

    func clear(key: String) throws {
        let status = SecItemDelete(query(key) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw failed(status)
        }
    }
}
#else
/// The tokens of the servers, in a file only the user can read.
///
/// The keychain of a Mac lets a program at what it kept there by its
/// signature, and asks the user for a password for any other. A build that
/// is not signed by a developer is another program every time it is built,
/// so the user would be asked for each token, again and again.
final class KeychainKeys: KeyStore, @unchecked Sendable {
    private let lock = NSLock()
    private let file = ownFolder(.applicationSupportDirectory).appendingPathComponent("keys.json")

    private func read() -> [String: String] {
        guard let data = try? Data(contentsOf: file) else { return [:] }
        return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
    }

    private func write(_ keys: [String: String]) throws {
        do {
            let data = try JSONEncoder().encode(keys)
            // Made for the user alone before anything is in it.
            if !FileManager.default.fileExists(atPath: file.path) {
                FileManager.default.createFile(atPath: file.path, contents: nil, attributes: [.posixPermissions: 0o600])
            }
            try data.write(to: file, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
        } catch {
            throw HostError.Failed(reason: error.localizedDescription)
        }
    }

    func lookup(key: String) throws -> String? {
        lock.lock()
        defer { lock.unlock() }
        return read()[key]
    }

    func store(key: String, label: String, token: String) throws {
        lock.lock()
        defer { lock.unlock() }
        var keys = read()
        keys[key] = token
        try write(keys)
    }

    func clear(key: String) throws {
        lock.lock()
        defer { lock.unlock() }
        var keys = read()
        if keys.removeValue(forKey: key) != nil {
            try write(keys)
        }
    }
}
#endif

final class Storage: Device, @unchecked Sendable {
    func freeSpace(path: String) -> UInt64? {
        let values = try? URL(fileURLWithPath: path)
            .resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage.map { UInt64(max($0, 0)) }
    }
}
