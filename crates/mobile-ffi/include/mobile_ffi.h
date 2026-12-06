#ifndef GRASSROOTS_MOBILE_FFI_H
#define GRASSROOTS_MOBILE_FFI_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Frees a NUL-terminated UTF-8 string allocated by mobile-ffi. */
void gr_ffi_free_string(char *ptr);

/** Generates a deterministic nature-word + 3-digit anonymous codename (caller must free). */
char *gr_generate_codename(uint64_t seed);

/**
 * Checks text against 501(c)(3) nonpartisan rules.
 * Returns 0 if valid/nonpartisan, 1 if electioneering language is detected, -1 on null/invalid UTF-8.
 */
int32_t gr_validate_c3_text(const char *text);

/** Great-circle distance in meters between two WGS84 coordinates. */
double gr_haversine_meters(double lat1, double lng1, double lat2, double lng2);

/** 8-point compass bearing label ("N", "NE", ..., "NW") from point 1 to point 2 (caller must free). */
char *gr_compass_bearing(double lat1, double lng1, double lat2, double lng2);

/** Estimated walking minutes at ~80 meters/minute (minimum 1 minute). */
uint32_t gr_estimate_walk_minutes(double meters);

/** Generates a random 32-byte key encoded as standard Base64 (caller must free). */
char *gr_generate_device_key_b64(void);

/**
 * Encrypts plaintext with XChaCha20-Poly1305 bound to `aad` using a 32-byte Base64 key.
 * Returns NULL on invalid input/key or encryption failure (caller must free non-NULL return).
 */
char *gr_encrypt_local_draft(const char *key_b64, const char *aad, const char *plaintext);

/**
 * Decrypts ciphertext produced by `gr_encrypt_local_draft` with matching `key_b64` and `aad`.
 * Returns NULL on invalid input, wrong key/AAD, or tampered ciphertext (caller must free non-NULL return).
 */
char *gr_decrypt_local_draft(const char *key_b64, const char *aad, const char *ciphertext);

/** Generates a Zero-Knowledge P-256 keypair as JSON {"pk":"...","sk":"..."} (caller must free). */
char *gr_zk_generate_keypair_json(void);

/** Seals plaintext to a recipient's P-256 public key (base64url) bound to aad (Envelope v3). */
char *gr_zk_seal(const char *pk_b64u, const char *aad, const char *plaintext);

/** Opens a v3 sealed envelope with the recipient's 32-byte P-256 secret scalar (base64url) and aad. */
char *gr_zk_open(const char *sk_b64u, const char *aad, const char *envelope);

/** Splits a 32-byte secret key into a JSON array of 3 unbiased 2-of-3 Shamir shares (caller must free). */
char *gr_zk_split_key_2_of_3_json(const char *sk_b64u);

/** Recovers a 32-byte secret key (base64url) from 2 distinct MO-SHARE-... Shamir shares (caller must free). */
char *gr_zk_recover_key_b64u(const char *share1, const char *share2);

#ifdef __cplusplus
}
#endif

#endif /* GRASSROOTS_MOBILE_FFI_H */
