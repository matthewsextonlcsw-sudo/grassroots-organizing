import Foundation

enum RustBridge {
    private static func takeString(_ ptr: UnsafeMutablePointer<CChar>?) -> String? {
        guard let ptr else { return nil }
        defer { gr_ffi_free_string(ptr) }
        return String(cString: ptr)
    }

    static func generateCodename(seed: UInt64 = UInt64.random(in: 1...UInt64.max)) -> String {
        takeString(gr_generate_codename(seed)) ?? "Oak-100"
    }

    /// Returns true if the text passes 501(c)(3) nonpartisan checks, false if electioneering words are detected.
    static func isNonpartisan501c3(_ text: String) -> Bool {
        let code = text.withCString { cStr in
            gr_validate_c3_text(cStr)
        }
        return code == 0
    }

    static func haversineMeters(lat1: Double, lng1: Double, lat2: Double, lng2: Double) -> Double {
        gr_haversine_meters(lat1, lng1, lat2, lng2)
    }

    static func compassBearing(lat1: Double, lng1: Double, lat2: Double, lng2: Double) -> String {
        takeString(gr_compass_bearing(lat1, lng1, lat2, lng2)) ?? "N"
    }

    static func estimateWalkMinutes(meters: Double) -> Int {
        Int(gr_estimate_walk_minutes(meters))
    }

    static func generateDeviceKeyB64() -> String? {
        takeString(gr_generate_device_key_b64())
    }

    static func encryptLocalDraft(keyB64: String, aad: String, plaintext: String) -> String? {
        keyB64.withCString { keyPtr in
            aad.withCString { aadPtr in
                plaintext.withCString { ptPtr in
                    takeString(gr_encrypt_local_draft(keyPtr, aadPtr, ptPtr))
                }
            }
        }
    }

    static func decryptLocalDraft(keyB64: String, aad: String, ciphertext: String) -> String? {
        keyB64.withCString { keyPtr in
            aad.withCString { aadPtr in
                ciphertext.withCString { ctPtr in
                    takeString(gr_decrypt_local_draft(keyPtr, aadPtr, ctPtr))
                }
            }
        }
    }

    static func zkGenerateKeypair() -> (pk: String, sk: String)? {
        guard let json = takeString(gr_zk_generate_keypair_json()),
              let data = json.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: String],
              let pk = obj["pk"],
              let sk = obj["sk"] else {
            return nil
        }
        return (pk, sk)
    }

    static func zkSeal(pk: String, aad: String, plaintext: String) -> String? {
        pk.withCString { pkPtr in
            aad.withCString { aadPtr in
                plaintext.withCString { ptPtr in
                    takeString(gr_zk_seal(pkPtr, aadPtr, ptPtr))
                }
            }
        }
    }

    static func zkOpen(sk: String, aad: String, envelope: String) -> String? {
        sk.withCString { skPtr in
            aad.withCString { aadPtr in
                envelope.withCString { envPtr in
                    takeString(gr_zk_open(skPtr, aadPtr, envPtr))
                }
            }
        }
    }

    static func zkSplitKey2of3(sk: String) -> [String]? {
        let json = sk.withCString { skPtr in
            takeString(gr_zk_split_key_2_of_3_json(skPtr))
        }
        guard let json,
              let data = json.data(using: .utf8),
              let shares = try? JSONDecoder().decode([String].self, from: data) else {
            return nil
        }
        return shares
    }

    static func zkRecoverKey(share1: String, share2: String) -> String? {
        share1.withCString { s1Ptr in
            share2.withCString { s2Ptr in
                takeString(gr_zk_recover_key_b64u(s1Ptr, s2Ptr))
            }
        }
    }
}
