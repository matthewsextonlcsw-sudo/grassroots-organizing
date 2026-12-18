import Foundation
import Observation

@Observable
@MainActor
final class PodStore {
    var podBaseURL: String {
        didSet {
            UserDefaults.standard.set(podBaseURL, forKey: "pod_base_url")
        }
    }
    var language: AppLanguage {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: "app_language")
        }
    }
    var state: PodStateResponse?
    var isLoading = false
    var isOffline = false
    var queuedCheckinCount: Int = 0
    var statusBanner: String?
    var errorMessage: String?

    /// Optional on-device AI Helper stays 100% OFF by default.
    var offlineHelperEnabled: Bool = false

    private let client = PodClient()
    private(set) var sessionToken: String?

    init() {
        self.podBaseURL = UserDefaults.standard.string(forKey: "pod_base_url") ?? "http://127.0.0.1:8790"
        if let savedLang = UserDefaults.standard.string(forKey: "app_language"),
           let parsed = AppLanguage(rawValue: savedLang) {
            self.language = parsed
        } else {
            self.language = AppLanguage.systemDefault
        }
        self.sessionToken = KeychainStore.read(account: "pod_session_token")
        self.queuedCheckinCount = OfflineQueue.loadAll().count
    }

    var currentRing: Int {
        state?.session.trustRing ?? 1
    }

    var currentHandle: String {
        state?.session.handle ?? "Guest (Ring 1)"
    }

    var isPrivacyLockedMode: Bool {
        (state?.pack.anonymousMode ?? false) || (state?.pack.youthMode ?? false)
    }

    func toggleLanguage() {
        language = language.toggleNext
    }

    func refresh() async {
        isLoading = true
        errorMessage = nil
        defer { isLoading = false }
        do {
            state = try await client.fetchState(baseURL: podBaseURL, sessionToken: sessionToken)
            isOffline = false
            await syncOfflineQueue()
        } catch {
            isOffline = true
            errorMessage = error.localizedDescription
        }
    }

    func redeemInvite(token: String, handle: String, district: String) async -> Bool {
        errorMessage = nil
        do {
            let (res, cookie) = try await client.redeemInvite(
                baseURL: podBaseURL,
                token: token,
                handle: handle,
                district: district
            )
            if let cookie {
                sessionToken = cookie
                KeychainStore.save(cookie, account: "pod_session_token")
            }
            statusBanner = language == .es
                ? "Sesión iniciada en Anillo \(res.trustRing)."
                : "Signed in at Trust Ring \(res.trustRing)."
            await refresh()
            return true
        } catch {
            errorMessage = error.localizedDescription
            return false
        }
    }

    func logout() async {
        try? await client.logout(baseURL: podBaseURL, sessionToken: sessionToken)
        sessionToken = nil
        KeychainStore.delete(account: "pod_session_token")
        statusBanner = language == .es ? "Sesión cerrada." : "Signed out."
        await refresh()
    }

    func deleteAccountAndWipeLocalData() async {
        if sessionToken != nil {
            try? await client.deleteAccount(baseURL: podBaseURL, sessionToken: sessionToken)
        }
        sessionToken = nil
        KeychainStore.delete(account: "pod_session_token")
        KeychainStore.delete(account: "local_draft_key_b64")
        OfflineQueue.clearAll()
        UserDefaults.standard.removeObject(forKey: "encrypted_testimony_draft_v2")
        queuedCheckinCount = 0
        state = nil
        statusBanner = language == .es
            ? "Cuenta y datos locales eliminados."
            : "Account and local data deleted."
        await refresh()
    }

    func checkIn(handle: String, contact: String, district: String, stance: String, roleTag: String) async -> String? {
        errorMessage = nil
        do {
            let res = try await client.checkIn(
                baseURL: podBaseURL,
                sessionToken: sessionToken,
                handle: handle,
                contact: contact,
                district: district,
                stance: stance,
                roleTag: roleTag,
                orgPk: state?.zk?.orgPk
            )
            isOffline = false
            statusBanner = language == .es ? "Registrado como \(res.handle)." : "Checked in as \(res.handle)."
            await refresh()
            return res.handle
        } catch {
            // Save encrypted offline check-in when network is unreachable
            let item = QueuedCheckin(
                id: UUID().uuidString,
                handle: handle,
                contact: contact,
                district: district,
                stance: stance,
                roleTag: roleTag,
                createdAt: Date()
            )
            OfflineQueue.enqueue(item)
            queuedCheckinCount = OfflineQueue.loadAll().count
            isOffline = true
            statusBanner = L10n.t("saved_offline_msg", lang: language)
            return handle
        }
    }

    func syncOfflineQueue() async {
        let items = OfflineQueue.loadAll()
        guard !items.isEmpty else {
            queuedCheckinCount = 0
            return
        }
        var remaining: [QueuedCheckin] = []
        var syncedCount = 0
        for item in items {
            do {
                _ = try await client.checkIn(
                    baseURL: podBaseURL,
                    sessionToken: sessionToken,
                    handle: item.handle,
                    contact: item.contact,
                    district: item.district,
                    stance: item.stance,
                    roleTag: item.roleTag,
                    orgPk: state?.zk?.orgPk
                )
                syncedCount += 1
            } catch {
                remaining.append(item)
            }
        }
        OfflineQueue.replaceAll(remaining)
        queuedCheckinCount = remaining.count
        if syncedCount > 0 {
            statusBanner = language == .es
                ? "Sincronizados \(syncedCount) registro(s) sin conexión."
                : "Synced \(syncedCount) offline check-in(s)."
        }
    }

    func updateStopStance(routeId: String, stopId: String, stance: String) async -> Bool {
        errorMessage = nil
        do {
            try await client.updateWalkStopStance(
                baseURL: podBaseURL,
                sessionToken: sessionToken,
                routeId: routeId,
                stopId: stopId,
                stance: stance
            )
            await refresh()
            return true
        } catch {
            errorMessage = error.localizedDescription
            return false
        }
    }

    func submitPulse(workload: Int, readiness: Int, restSwitch: Bool, needBackup: Bool) async -> Bool {
        errorMessage = nil
        do {
            try await client.submitPulse(
                baseURL: podBaseURL,
                sessionToken: sessionToken,
                workload: workload,
                readiness: readiness,
                restSwitch: restSwitch,
                needBackup: needBackup
            )
            statusBanner = restSwitch
                ? (language == .es ? "Modo descanso activado. Tómate un respiro." : "Rest switch activated. Take a breather.")
                : (language == .es ? "Pulso guardado." : "Pulse saved.")
            return true
        } catch {
            errorMessage = error.localizedDescription
            return false
        }
    }

    func logTestimony() async -> Int? {
        errorMessage = nil
        do {
            let res = try await client.logTestimony(baseURL: podBaseURL, sessionToken: sessionToken)
            statusBanner = language == .es
                ? "Testimonio registrado (\(res.testimoniesLogged) en total)."
                : "Testimony logged (\(res.testimoniesLogged) total)."
            return res.testimoniesLogged
        } catch {
            errorMessage = error.localizedDescription
            return nil
        }
    }

    func reportScreenshotAlert() async {
        guard currentRing >= 2 else { return }
        try? await client.postActivityNote(
            baseURL: podBaseURL,
            sessionToken: sessionToken,
            category: "safety",
            message: "Ring 3 screenshot event detected on iOS device for \(currentHandle)."
        )
    }

    func scheduleShiftReminder(
        shiftId: String,
        eventTitle: String,
        shiftLabel: String,
        neighborhood: String,
        shiftStart: Date
    ) async {
        let count = await ShiftReminderScheduler.scheduleShiftReminders(
            shiftId: shiftId,
            eventTitle: eventTitle,
            shiftLabel: shiftLabel,
            neighborhood: neighborhood,
            shiftStart: shiftStart
        )
        if count > 0 {
            statusBanner = language == .es
                ? "Recordatorios locales programados (24h y 2h antes)."
                : "Local shift reminders scheduled (24h & 2h before)."
        }
    }

    nonisolated static func parseScannedQR(_ raw: String) -> (podURL: String?, inviteToken: String?) {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return (nil, nil) }
        if let url = URL(string: trimmed),
           let scheme = url.scheme?.lowercased(),
           (scheme == "http" || scheme == "https"),
           let host = url.host {
            let portPart = url.port.map { ":\($0)" } ?? ""
            let base = "\(scheme)://\(host)\(portPart)"
            let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems
            let invite = items?.first(where: { $0.name == "invite" || $0.name == "token" })?.value
            return (base, invite)
        }
        return (nil, trimmed)
    }
}
