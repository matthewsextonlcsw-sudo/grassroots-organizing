package org.grassrootsorganizing.app

object RustBridge {
    init {
        System.loadLibrary("mobile_ffi")
    }

    external fun generateCodename(seed: Long): String
    external fun isNonpartisan501c3(text: String): Boolean
    external fun haversineMeters(lat1: Double, lng1: Double, lat2: Double, lng2: Double): Double
    external fun compassBearing(lat1: Double, lng1: Double, lat2: Double, lng2: Double): String
    external fun estimateWalkMinutes(meters: Double): Int
    external fun generateDeviceKeyB64(): String
    external fun encryptLocalDraft(keyB64: String, aad: String, plaintext: String): String?
    external fun decryptLocalDraft(keyB64: String, aad: String, ciphertext: String): String?
    external fun zkGenerateKeypairJson(): String?
    external fun zkSeal(pkB64u: String, aad: String, plaintext: String): String?
    external fun zkOpen(skB64u: String, aad: String, envelope: String): String?
    external fun zkSplitKey2of3Json(skB64u: String): String?
    external fun zkRecoverKeyB64u(share1: String, share2: String): String?
}
