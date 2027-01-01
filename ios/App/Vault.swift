// Keeps the session in the keychain, and not in backups that go to another device.

import Foundation
import Security
import WobboCore

enum Vault {
    private static var item: [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: "account", kSecAttrAccount: "current"] }

    static func load() -> Account? {
        var found: CFTypeRef?
        let query = item.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 }
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data else { return nil }
        return try? JSONDecoder().decode(Account.self, from: data)
    }

    static func save(_ account: Account) throws {
        clear()
        let data = try JSONEncoder().encode(account)
        let status = SecItemAdd(item.merging([kSecValueData: data, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 } as CFDictionary, nil)
        guard status == errSecSuccess else { throw VaultError(status: status) }
    }

    static func clear() { SecItemDelete(item as CFDictionary) }
}

struct VaultError: LocalizedError {
    let status: OSStatus
    var errorDescription: String? { "The keychain of this device didn’t keep your account (\(status))" }
}
