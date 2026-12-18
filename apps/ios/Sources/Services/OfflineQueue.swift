import Foundation

struct QueuedCheckin: Codable, Identifiable, Sendable {
    let id: String
    let handle: String
    let contact: String
    let district: String
    let stance: String
    let roleTag: String
    let createdAt: Date
}

enum OfflineQueue {
    private static let storageKey = "encrypted_offline_checkin_queue_v1"
    private static let aad = "ios.offline.queue.v1"

    static func loadAll() -> [QueuedCheckin] {
        guard let cipher = UserDefaults.standard.string(forKey: storageKey),
              let key = KeychainStore.getOrCreateLocalDraftKey(),
              let json = RustBridge.decryptLocalDraft(keyB64: key, aad: aad, ciphertext: cipher),
              let data = json.data(using: .utf8),
              let items = try? JSONDecoder().decode([QueuedCheckin].self, from: data) else {
            return []
        }
        return items
    }

    static func replaceAll(_ items: [QueuedCheckin]) {
        if items.isEmpty {
            clearAll()
            return
        }
        guard let data = try? JSONEncoder().encode(items),
              let json = String(data: data, encoding: .utf8),
              let key = KeychainStore.getOrCreateLocalDraftKey(),
              let cipher = RustBridge.encryptLocalDraft(keyB64: key, aad: aad, plaintext: json) else {
            return
        }
        UserDefaults.standard.set(cipher, forKey: storageKey)
    }

    static func enqueue(_ item: QueuedCheckin) {
        var current = loadAll()
        current.append(item)
        replaceAll(current)
    }

    static func clearAll() {
        UserDefaults.standard.removeObject(forKey: storageKey)
    }
}
