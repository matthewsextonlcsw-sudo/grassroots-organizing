import Foundation

enum PodClientError: LocalizedError {
    case invalidURL
    case serverError(String)
    case decodingError(String)

    var errorDescription: String? {
        switch self {
        case .invalidURL:
            return "Invalid Pod URL."
        case .serverError(let msg):
            return msg
        case .decodingError(let msg):
            return "Unexpected server response: \(msg)"
        }
    }
}

struct PodClient: Sendable {
    private let session: URLSession

    init() {
        let config = URLSessionConfiguration.default
        config.httpShouldSetCookies = false
        config.timeoutIntervalForRequest = 10
        self.session = URLSession(configuration: config)
    }

    func fetchState(baseURL: String, sessionToken: String?) async throws -> PodStateResponse {
        let data = try await request(
            baseURL: baseURL,
            path: "/api/state",
            method: "GET",
            sessionToken: sessionToken,
            body: Optional<Data>.none
        ).0
        do {
            return try JSONDecoder().decode(PodStateResponse.self, from: data)
        } catch {
            throw PodClientError.decodingError(error.localizedDescription)
        }
    }

    func redeemInvite(baseURL: String, token: String, handle: String, district: String) async throws -> (RedeemInviteResponse, String?) {
        let payload: [String: String] = [
            "token": token,
            "handle": handle,
            "district": district,
        ]
        let body = try JSONEncoder().encode(payload)
        let (data, http) = try await request(
            baseURL: baseURL,
            path: "/api/auth/redeem-invite",
            method: "POST",
            sessionToken: nil,
            body: body
        )
        let decoded = try JSONDecoder().decode(RedeemInviteResponse.self, from: data)
        let cookieToken = extractSessionCookie(from: http)
        return (decoded, cookieToken)
    }

    func logout(baseURL: String, sessionToken: String?) async throws {
        _ = try await request(
            baseURL: baseURL,
            path: "/api/auth/logout",
            method: "POST",
            sessionToken: sessionToken,
            body: Data("{}".utf8)
        )
    }

    func deleteAccount(baseURL: String, sessionToken: String?) async throws {
        _ = try await request(
            baseURL: baseURL,
            path: "/api/account/delete",
            method: "POST",
            sessionToken: sessionToken,
            body: Data("{}".utf8)
        )
    }

    func updateWalkStopStance(
        baseURL: String,
        sessionToken: String?,
        routeId: String,
        stopId: String,
        stance: String
    ) async throws {
        let body = try JSONEncoder().encode(["stance": stance])
        _ = try await request(
            baseURL: baseURL,
            path: "/api/walk-routes/\(routeId)/stops/\(stopId)/stance",
            method: "POST",
            sessionToken: sessionToken,
            body: body
        )
    }

    func checkIn(
        baseURL: String,
        sessionToken: String?,
        handle: String,
        contact: String,
        district: String,
        stance: String,
        roleTag: String,
        orgPk: String? = nil
    ) async throws -> CheckinResponse {
        var payload: [String: String] = [
            "handle": handle,
            "contact": contact,
            "district": district,
            "stance": stance,
            "role_tag": roleTag,
        ]
        if let orgPk, !orgPk.isEmpty {
            let personId = UUID().uuidString.lowercased()
            let inner: [String: String] = [
                "handle": handle,
                "contact": contact,
                "district": district,
                "role_tag": roleTag,
                "stance": stance,
            ]
            if let innerData = try? JSONEncoder().encode(inner),
               let innerStr = String(data: innerData, encoding: .utf8),
               let env = RustBridge.zkSeal(pk: orgPk, aad: "people.zk|\(personId)", plaintext: innerStr) {
                payload = [
                    "person_id": personId,
                    "handle": "",
                    "contact": "",
                    "district": "",
                    "role_tag": roleTag,
                    "stance": stance,
                    "zk_envelope": env,
                ]
            }
        }
        let body = try JSONEncoder().encode(payload)
        let (data, _) = try await request(
            baseURL: baseURL,
            path: "/api/checkin",
            method: "POST",
            sessionToken: sessionToken,
            body: body
        )
        return try JSONDecoder().decode(CheckinResponse.self, from: data)
    }

    func submitPulse(
        baseURL: String,
        sessionToken: String?,
        workload: Int,
        readiness: Int,
        restSwitch: Bool,
        needBackup: Bool
    ) async throws {
        struct PulsePayload: Encodable {
            let workload: Int
            let readiness: Int
            let rest_switch: Bool
            let need_backup: Bool
        }
        let body = try JSONEncoder().encode(
            PulsePayload(
                workload: workload,
                readiness: readiness,
                rest_switch: restSwitch,
                need_backup: needBackup
            )
        )
        _ = try await request(
            baseURL: baseURL,
            path: "/api/pulse",
            method: "POST",
            sessionToken: sessionToken,
            body: body
        )
    }

    func logTestimony(baseURL: String, sessionToken: String?) async throws -> TestimonyResponse {
        let (data, _) = try await request(
            baseURL: baseURL,
            path: "/api/testimony/log",
            method: "POST",
            sessionToken: sessionToken,
            body: Data("{}".utf8)
        )
        return try JSONDecoder().decode(TestimonyResponse.self, from: data)
    }

    func postActivityNote(
        baseURL: String,
        sessionToken: String?,
        category: String,
        message: String
    ) async throws {
        struct NotePayload: Encodable {
            let category: String
            let message: String
        }
        let body = try JSONEncoder().encode(NotePayload(category: category, message: message))
        _ = try await request(
            baseURL: baseURL,
            path: "/api/activity-notes",
            method: "POST",
            sessionToken: sessionToken,
            body: body
        )
    }

    private func request(
        baseURL: String,
        path: String,
        method: String,
        sessionToken: String?,
        body: Data?
    ) async throws -> (Data, HTTPURLResponse) {
        let trimmed = baseURL.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard let url = URL(string: trimmed + path) else {
            throw PodClientError.invalidURL
        }
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        if let token = sessionToken, !token.isEmpty {
            req.setValue("pod_session=\(token)", forHTTPHeaderField: "Cookie")
        }
        let (data, resp) = try await session.data(for: req)
        guard let http = resp as? HTTPURLResponse else {
            throw PodClientError.serverError("Invalid network response.")
        }
        if !(200...299).contains(http.statusCode) {
            if let errObj = try? JSONDecoder().decode([String: String].self, from: data),
               let msg = errObj["error"] {
                throw PodClientError.serverError(msg)
            }
            throw PodClientError.serverError("HTTP \(http.statusCode)")
        }
        return (data, http)
    }

    private func extractSessionCookie(from response: HTTPURLResponse) -> String? {
        for (key, value) in response.allHeaderFields {
            guard String(describing: key).lowercased() == "set-cookie" else { continue }
            let raw = String(describing: value)
            for part in raw.split(separator: ";") {
                let trimmed = part.trimmingCharacters(in: .whitespaces)
                if trimmed.hasPrefix("pod_session=") {
                    let token = String(trimmed.dropFirst("pod_session=".count))
                    if !token.isEmpty {
                        return token
                    }
                }
            }
        }
        return nil
    }
}
