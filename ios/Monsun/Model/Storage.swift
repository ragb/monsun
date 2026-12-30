// What the app remembers: the server and settings in UserDefaults, the sign-in in the Keychain.

import Foundation
import Security

/// The sign-in, kept in the Keychain under the server's ID, for this device only.
enum Keychain {
    private static let service = "io.github.ragb.monsun.sign-in"

    static func token(for server: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: server,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var found: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess,
              let data = found as? Data
        else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func save(_ token: String, for server: String) {
        forget(server)
        let item: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: server,
            kSecValueData as String: Data(token.utf8),
            // Readable once the phone has been unlocked, so that Siri can play while it's locked.
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        SecItemAdd(item as CFDictionary, nil)
    }

    static func forget(_ server: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: server,
        ]
        SecItemDelete(query as CFDictionary)
    }
}

/// The settings, in UserDefaults.
struct Preferences {
    private let defaults = UserDefaults.standard

    var serverURL: String? {
        get { defaults.string(forKey: "serverURL") }
        nonmutating set { defaults.set(newValue, forKey: "serverURL") }
    }

    var serverID: String? {
        get { defaults.string(forKey: "serverID") }
        nonmutating set { defaults.set(newValue, forKey: "serverID") }
    }

    var serverName: String? {
        get { defaults.string(forKey: "serverName") }
        nonmutating set { defaults.set(newValue, forKey: "serverName") }
    }

    var selectedPlayer: String? {
        get { defaults.string(forKey: "selectedPlayer") }
        nonmutating set { defaults.set(newValue, forKey: "selectedPlayer") }
    }

    /// Whether this phone is a player too. On unless turned off.
    var localPlayerEnabled: Bool {
        get { defaults.object(forKey: "localPlayerEnabled") as? Bool ?? true }
        nonmutating set { defaults.set(newValue, forKey: "localPlayerEnabled") }
    }

    var localPlayerName: String? {
        get { defaults.string(forKey: "localPlayerName") }
        nonmutating set { defaults.set(newValue, forKey: "localPlayerName") }
    }

    var localPlayerVolume: Int {
        get { defaults.object(forKey: "localPlayerVolume") as? Int ?? 100 }
        nonmutating set { defaults.set(newValue, forKey: "localPlayerVolume") }
    }

    /// The server and its sign-in, if both are there.
    var signIn: (url: String, server: String, token: String)? {
        guard let url = serverURL, let server = serverID, let token = Keychain.token(for: server)
        else { return nil }
        return (url, server, token)
    }

    /// Where the phone's player keeps its key, so the server knows it again.
    static var playerDirectory: URL {
        URL.applicationSupportDirectory.appending(path: "Sendspin", directoryHint: .isDirectory)
    }
}
