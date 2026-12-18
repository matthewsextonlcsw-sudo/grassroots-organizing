import XCTest
@testable import GrassrootsOrganizing

final class GrassrootsOrganizingTests: XCTestCase {
    func testCodenameGenerationUsesNatureWordAndNumber() {
        let code = RustBridge.generateCodename(seed: 424242)
        XCTAssertTrue(code.contains("-"))
        XCTAssertGreaterThan(code.count, 4)
    }

    func testNonpartisan501c3Guardrail() {
        XCTAssertTrue(RustBridge.isNonpartisan501c3("Adopt clean water testing resolution for local schools"))
        XCTAssertFalse(RustBridge.isNonpartisan501c3("Vote for candidate Jane Doe on Tuesday"))
    }

    func testWalkMetricsAndBearing() {
        let meters = RustBridge.haversineMeters(lat1: 40.7062, lng1: -73.6187, lat2: 40.7107, lng2: -73.6187)
        XCTAssertGreaterThan(meters, 450)
        XCTAssertLessThan(meters, 550)
        XCTAssertEqual(RustBridge.compassBearing(lat1: 40.7062, lng1: -73.6187, lat2: 40.7107, lng2: -73.6187), "N")
        XCTAssertEqual(RustBridge.estimateWalkMinutes(meters: meters), 6)
    }

    func testLocalDraftEncryptionRoundTripAndWrongAADRejects() throws {
        let key = try XCTUnwrap(RustBridge.generateDeviceKeyB64())
        let aad = "ios.testimony.draft"
        let message = "Hempstead Village Board should publish monthly lead test results."
        let cipher = try XCTUnwrap(RustBridge.encryptLocalDraft(keyB64: key, aad: aad, plaintext: message))
        XCTAssertTrue(cipher.hasPrefix("v2."))
        let decrypted = try XCTUnwrap(RustBridge.decryptLocalDraft(keyB64: key, aad: aad, ciphertext: cipher))
        XCTAssertEqual(decrypted, message)
        XCTAssertNil(RustBridge.decryptLocalDraft(keyB64: key, aad: "wrong.aad", ciphertext: cipher))
    }

    func testBilingualTranslationsProvideDistinctEnglishAndSpanish() {
        let keys = ["tab_home", "tab_checkin", "tab_map", "tab_speak", "tab_vault", "delete_account_btn", "scan_qr"]
        for key in keys {
            let en = L10n.t(key, lang: .en)
            let es = L10n.t(key, lang: .es)
            XCTAssertFalse(en.isEmpty)
            XCTAssertFalse(es.isEmpty)
            XCTAssertNotEqual(en, es)
        }
    }

    func testOfflineQueueEncryptsAndClearsCleanly() {
        OfflineQueue.clearAll()
        let sample = QueuedCheckin(
            id: "q1",
            handle: "Oak-214",
            contact: "",
            district: "Hempstead",
            stance: "with_us",
            roleTag: "volunteer",
            createdAt: Date()
        )
        OfflineQueue.enqueue(sample)
        let loaded = OfflineQueue.loadAll()
        XCTAssertEqual(loaded.count, 1)
        XCTAssertEqual(loaded.first?.handle, "Oak-214")
        OfflineQueue.clearAll()
        XCTAssertTrue(OfflineQueue.loadAll().isEmpty)
    }

    func testQRParserHandlesFullInviteURLAndRawToken() {
        let parsedURL = PodStore.parseScannedQR("https://hempstead.grassrootsorganizing.org/join?invite=TOK_123")
        XCTAssertEqual(parsedURL.podURL, "https://hempstead.grassrootsorganizing.org")
        XCTAssertEqual(parsedURL.inviteToken, "TOK_123")

        let parsedRaw = PodStore.parseScannedQR("RAW_INVITE_999")
        XCTAssertNil(parsedRaw.podURL)
        XCTAssertEqual(parsedRaw.inviteToken, "RAW_INVITE_999")
    }

    func testPrivacyManifestIncludedInAppBundle() {
        let url = Bundle.main.url(forResource: "PrivacyInfo", withExtension: "xcprivacy")
        XCTAssertNotNil(url)
    }
}
