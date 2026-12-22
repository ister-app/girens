import Foundation
import Security

/// The preferences of the user, in the defaults of the app.
final class DefaultsSettings: SettingsStore, @unchecked Sendable {
    private let defaults = UserDefaults.standard

    func read(key: String) -> String? {
        defaults.string(forKey: "setting." + key)
    }

    func write(key: String, value: String) {
        defaults.set(value, forKey: "setting." + key)
    }
}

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

final class Storage: Device, @unchecked Sendable {
    func freeSpace(path: String) -> UInt64? {
        let values = try? URL(fileURLWithPath: path)
            .resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage.map { UInt64(max($0, 0)) }
    }
}
