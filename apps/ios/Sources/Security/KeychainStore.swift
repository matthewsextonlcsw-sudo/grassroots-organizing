import Foundation
import LocalAuthentication
import Security

enum KeychainStore {
    private static let service = "org.grassrootsorganizing.app"

    @discardableResult
    static func save(_ value: String, account: String) -> Bool {
        guard let data = value.data(using: .utf8) else { return false }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
        var attrs = query
        attrs[kSecValueData as String] = data
        attrs[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        let status = SecItemAdd(attrs as CFDictionary, nil)
        if status == errSecSuccess {
            return true
        }
        #if targetEnvironment(simulator)
        if status == errSecMissingEntitlement {
            UserDefaults.standard.set(value, forKey: "sim_kc_\(account)")
            return true
        }
        #endif
        return false
    }

    static func read(account: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecSuccess, let data = result as? Data {
            return String(data: data, encoding: .utf8)
        }
        #if targetEnvironment(simulator)
        if status == errSecMissingEntitlement {
            return UserDefaults.standard.string(forKey: "sim_kc_\(account)")
        }
        #endif
        return nil
    }

    @discardableResult
    static func delete(account: String) -> Bool {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let status = SecItemDelete(query as CFDictionary)
        #if targetEnvironment(simulator)
        UserDefaults.standard.removeObject(forKey: "sim_kc_\(account)")
        if status == errSecMissingEntitlement {
            return true
        }
        #endif
        return status == errSecSuccess || status == errSecItemNotFound
    }

    static func getOrCreateLocalDraftKey() -> String? {
        let account = "local_draft_key_b64"
        if let existing = read(account: account), !existing.isEmpty {
            return existing
        }
        guard let generated = RustBridge.generateDeviceKeyB64() else { return nil }
        _ = save(generated, account: account)
        return generated
    }
}

enum BiometricGate {
    @MainActor
    static func authenticate(reason: String) async -> (unlocked: Bool, note: String?) {
        let context = LAContext()
        var error: NSError?
        if context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) {
            do {
                let ok = try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
                return (ok, ok ? nil : "Authentication canceled.")
            } catch {
                return (false, error.localizedDescription)
            }
        }
        // Simulator or device without passcode enrolled
        return (true, "Simulator / no device passcode enrolled — unlocked for local testing.")
    }
}
