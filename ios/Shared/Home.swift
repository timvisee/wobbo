// What the app, its widgets and the share sheet have in common.

import Foundation
import WobboCore

// Ours is something to do, and not something that runs.
typealias Task = WobboCore.Task

enum Home {
    static let group = "group.com.timvisee.wobbo"
    private static let folder = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) ?? .applicationSupportDirectory

    static func storage(_ key: String) -> Storage { Storage(folder: folder.appending(path: "accounts/\(key)")) }

    /** The key of the account that is open in the app. */
    static var current: String? {
        get { UserDefaults(suiteName: group)?.string(forKey: "account") }
        set { UserDefaults(suiteName: group)?.set(newValue, forKey: "account") }
    }

    /** What was chosen in the app, for the widgets: system, light or dark. */
    static var theme: String {
        get { UserDefaults(suiteName: group)?.string(forKey: "theme") ?? "system" }
        set { UserDefaults(suiteName: group)?.set(newValue, forKey: "theme") }
    }
}

enum Device {
    /** What the server shows in the list of devices, see `web/src/lib/device.ts`. */
    static let userAgent: String = {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        let system = ProcessInfo.processInfo.operatingSystemVersion
        return "Wobbo/\(version) (iOS \(system.majorVersion).\(system.minorVersion); iPhone)"
    }()
}
