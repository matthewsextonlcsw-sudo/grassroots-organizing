import Foundation

struct ZkStateSummary: Codable, Sendable {
    let zkMode: Bool
    let initialized: Bool
    let orgPk: String?

    enum CodingKeys: String, CodingKey {
        case zkMode = "zk_mode"
        case initialized
        case orgPk = "org_pk"
    }
}

struct PodStateResponse: Codable, Sendable {
    let session: SessionInfo
    let zk: ZkStateSummary?
    let pack: PackInfo
    let campaigns: [CampaignItem]
    let loops: [MobiusLoopItem]
    let walkRoutes: [WalkRouteItem]
    let activityNotes: [ActivityNoteItem]
    let ring3Briefs: [Ring3BriefItem]

    enum CodingKeys: String, CodingKey {
        case session, zk, pack, campaigns, loops
        case walkRoutes = "walk_routes"
        case activityNotes = "activity_notes"
        case ring3Briefs = "ring3_briefs"
    }
}

struct SessionInfo: Codable, Sendable {
    let authenticated: Bool
    let trustRing: Int
    let handle: String?
    let demoMode: Bool?

    enum CodingKeys: String, CodingKey {
        case authenticated
        case trustRing = "trust_ring"
        case handle
        case demoMode = "demo_mode"
    }
}

struct PackInfo: Codable, Sendable {
    let id: String
    let name: String
    let place: String
    let tagline: String
    let anonymousMode: Bool?
    let youthMode: Bool?
    let mapCenterLat: Double
    let mapCenterLng: Double

    enum CodingKeys: String, CodingKey {
        case id, name, place, tagline
        case anonymousMode = "anonymous_mode"
        case youthMode = "youth_mode"
        case mapCenterLat = "map_center_lat"
        case mapCenterLng = "map_center_lng"
    }
}

struct CampaignItem: Codable, Identifiable, Sendable {
    let id: String
    let title: String
    let targetName: String?
    let goalSentence: String?
    let status: String?

    enum CodingKeys: String, CodingKey {
        case id, title, status
        case targetName = "target_name"
        case goalSentence = "goal_sentence"
    }
}

struct MobiusLoopItem: Codable, Identifiable, Sendable {
    let id: String
    let title: String
    let loopNumber: Int?
    let actionDate: String?
    let ask: String?
    let status: String?

    enum CodingKeys: String, CodingKey {
        case id, title, ask, status
        case loopNumber = "loop_number"
        case actionDate = "action_date"
    }
}

struct WalkRouteItem: Codable, Identifiable, Sendable {
    let id: String
    let title: String
    let stops: [WalkStopItem]
}

struct WalkStopItem: Codable, Identifiable, Sendable {
    let id: String
    let order: Int
    let label: String
    let address: String
    let lat: Double
    let lng: Double
    let stance: String?
}

struct ActivityNoteItem: Codable, Identifiable, Sendable {
    let id: String
    let category: String
    let message: String
    let author: String?
    let createdAt: String?

    enum CodingKeys: String, CodingKey {
        case id, category, message, author
        case createdAt = "created_at"
    }
}

struct Ring3BriefItem: Codable, Identifiable, Sendable {
    let id: String
    let title: String
    let renderedBody: String
    let watermark: String
    let holdToView: Bool
    let expiresAt: String

    enum CodingKeys: String, CodingKey {
        case id, title, watermark
        case renderedBody = "rendered_body"
        case holdToView = "hold_to_view"
        case expiresAt = "expires_at"
    }
}

struct CheckinResponse: Codable, Sendable {
    let id: String
    let handle: String
    let trustRing: Int

    enum CodingKeys: String, CodingKey {
        case id, handle
        case trustRing = "trust_ring"
    }
}

struct RedeemInviteResponse: Codable, Sendable {
    let ok: Bool
    let trustRing: Int

    enum CodingKeys: String, CodingKey {
        case ok
        case trustRing = "trust_ring"
    }
}

struct TestimonyResponse: Codable, Sendable {
    let testimoniesLogged: Int

    enum CodingKeys: String, CodingKey {
        case testimoniesLogged = "testimonies_logged"
    }
}
