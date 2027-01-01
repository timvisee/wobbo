// Keeps the accounts in the keychain, and not in backups that go to another device. Widgets and the
// share sheet can use them too.

import Foundation
import Security
import WobboCore

enum Vault {
    private static var item: [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: "account"] }
    private static var shared: [CFString: Any] { item.merging([kSecAttrAccessGroup: Home.group]) { $1 } }

    /** Without signing, such as for tests, nothing can be shared. */
    private static func ask(_ work: ([CFString: Any]) -> OSStatus) -> OSStatus {
        let status = work(shared)
        return status == errSecMissingEntitlement ? work(item) : status
    }

    static func load() -> [Account] {
        var found: CFTypeRef?
        let status = ask { SecItemCopyMatching($0.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitAll]) { $1 } as CFDictionary, &found) }
        guard status == errSecSuccess, let all = found as? [Data] else { return [] }
        return all.compactMap { try? JSONDecoder().decode(Account.self, from: $0) }.sorted { ($0.name, $0.key) < ($1.name, $1.key) }
    }

    static func save(_ account: Account) throws {
        let value: [CFString: Any] = [kSecValueData: try JSONEncoder().encode(account), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        let status = ask { base in
            let one = base.merging([kSecAttrAccount: account.key]) { $1 }
            let status = SecItemUpdate(one as CFDictionary, value as CFDictionary)
            return status == errSecItemNotFound ? SecItemAdd(one.merging(value) { $1 } as CFDictionary, nil) : status
        }
        guard status == errSecSuccess else { throw VaultError(status: status) }
    }

    static func remove(_ key: String) { _ = ask { SecItemDelete($0.merging([kSecAttrAccount: key]) { $1 } as CFDictionary) } }
}

struct VaultError: LocalizedError {
    let status: OSStatus
    var errorDescription: String? { "The keychain of this device didn’t keep your account (\(status))" }
}
