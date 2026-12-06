import CivicProofCore
import Foundation
import Security

/// Keeps the wallet in the iPhone's Keychain: readable only while the phone is
/// unlocked, on this device only, and left out of backups and transfers.
///
/// It is not yet tied to Face ID or the passcode for each use. That is a known gap
/// (see docs/mobile-apps.md).
final class KeychainStore: SecretStore, @unchecked Sendable {
    private static let unreadable = "unreadable"

    private var item: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "io.github.reyiaopen.civicproof.wallet",
            kSecAttrAccount as String: "wallet",
        ]
    }

    func load() -> String? {
        var query = item
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        if status == errSecItemNotFound {
            return nil
        }
        guard status == errSecSuccess, let data = found as? Data, let text = String(data: data, encoding: .utf8) else {
            // The wallet then refuses to open, and the app offers to start over. Saying
            // "nothing saved" here would let an empty wallet overwrite the real one.
            return Self.unreadable
        }
        return text
    }

    func save(wallet: String) {
        let values: [String: Any] = [
            kSecValueData as String: Data(wallet.utf8),
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        ]
        if SecItemUpdate(item as CFDictionary, values as CFDictionary) == errSecItemNotFound {
            SecItemAdd(item.merging(values) { _, new in new } as CFDictionary, nil)
        }
    }

    /// Deletes the saved wallet. Used only when it cannot be read any more.
    func erase() {
        SecItemDelete(item as CFDictionary)
    }
}
