pub mod zk;
pub use zk::{
    is_valid_zk_envelope_format, zk_generate_keypair, zk_open_envelope, zk_public_key_from_secret,
    zk_seal_envelope, zk_unwrap_org_secret_for_device, zk_validate_public_key,
    zk_wrap_org_secret_for_device, ZkKeypair,
};

use std::collections::HashSet;
use std::io::{Error, ErrorKind, Read, Write};
use std::path::Path;

use base64::{
    engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL},
    Engine as _,
};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Key, Nonce, XChaCha20Poly1305, XNonce,
};
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zeroize::Zeroizing;

type HmacSha256 = Hmac<Sha256>;

/// Errors from audited cryptographic primitives.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VaultError {
    #[error("Encryption failed")]
    EncryptFailed,
    #[error("Decryption failed or ciphertext tampered")]
    DecryptFailed,
    #[error("Invalid or expired token signature")]
    InvalidSignature,
    #[error("Recovery requires at least 2 distinct valid shares")]
    RecoveryFailed,
}

/// Generate a fresh 32-byte master key from the OS CSPRNG.
pub fn generate_master_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    OsRng.fill_bytes(&mut k);
    k
}

/// Load a persistent 32-byte master key from `POD_MASTER_KEY_B64` or `path` (mode 0600 on Unix).
/// If `db_has_existing_data` is true and no key exists, fails closed instead of silently generating a new key.
pub fn load_or_create_master_key(
    path: &Path,
    db_has_existing_data: bool,
) -> std::io::Result<Zeroizing<[u8; 32]>> {
    if let Ok(b64) = std::env::var("POD_MASTER_KEY_B64") {
        let raw = B64
            .decode(b64.trim())
            .or_else(|_| B64URL.decode(b64.trim()))
            .map_err(|_| Error::new(ErrorKind::InvalidData, "invalid POD_MASTER_KEY_B64"))?;
        let arr: [u8; 32] = raw
            .try_into()
            .map_err(|_| Error::new(ErrorKind::InvalidData, "master key must be 32 bytes"))?;
        return Ok(Zeroizing::new(arr));
    }

    let mut key = Zeroizing::new([0u8; 32]);
    match std::fs::File::open(path) {
        Ok(mut f) => {
            let meta = f.metadata()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o077 != 0 {
                    return Err(Error::new(
                        ErrorKind::PermissionDenied,
                        "key file must be mode 0600",
                    ));
                }
            }
            if meta.len() != 32 {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "key file must be exactly 32 bytes",
                ));
            }
            f.read_exact(&mut key[..])?;
            Ok(key)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if db_has_existing_data {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    "master key missing for existing database; restore via split-key recovery",
                ));
            }
            OsRng.fill_bytes(&mut key[..]);
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            #[cfg(unix)]
            let mut f = {
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(path)?
            };
            #[cfg(not(unix))]
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
            f.write_all(&key[..])?;
            f.sync_all()?;
            Ok(key)
        }
        Err(e) => Err(e),
    }
}

/// Derive a domain-separated 32-byte subkey from the master key using HMAC-SHA256.
pub fn derive_subkey(master_key: &[u8; 32], purpose_label: &str) -> Zeroizing<[u8; 32]> {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(master_key).expect("HMAC accepts any key length");
    mac.update(purpose_label.as_bytes());
    let bytes: [u8; 32] = mac.finalize().into_bytes().into();
    Zeroizing::new(bytes)
}

/// Encrypt sensitive plaintext with XChaCha20-Poly1305 (192-bit nonce) bound to `aad`.
pub fn encrypt_field_aad(
    master_key: &[u8; 32],
    aad: &str,
    plaintext: &str,
) -> Result<String, VaultError> {
    let subkey = derive_subkey(master_key, "pod/field/v2");
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&*subkey));
    let mut nonce_bytes = [0u8; 24];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext.as_bytes(),
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| VaultError::EncryptFailed)?;
    let mut out = Vec::with_capacity(24 + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(format!("v2.{}", B64URL.encode(out)))
}

/// Decrypt ciphertext produced by `encrypt_field_aad` (or legacy v1 `encrypt_field` when `aad` is empty).
pub fn decrypt_field_aad(
    master_key: &[u8; 32],
    aad: &str,
    encoded: &str,
) -> Result<String, VaultError> {
    if let Some(rest) = encoded.strip_prefix("v2.") {
        let raw = B64URL.decode(rest).map_err(|_| VaultError::DecryptFailed)?;
        // 24-byte XNonce + 16-byte Poly1305 tag minimum
        if raw.len() < 40 {
            return Err(VaultError::DecryptFailed);
        }
        let (nonce_bytes, ct) = raw.split_at(24);
        let subkey = derive_subkey(master_key, "pod/field/v2");
        let cipher = XChaCha20Poly1305::new(Key::from_slice(&*subkey));
        let pt = cipher
            .decrypt(
                XNonce::from_slice(nonce_bytes),
                Payload {
                    msg: ct,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| VaultError::DecryptFailed)?;
        return String::from_utf8(pt).map_err(|_| VaultError::DecryptFailed);
    }

    // Legacy v1 ChaCha20-Poly1305 (12-byte nonce + 16-byte tag = 28 bytes min)
    if !aad.is_empty() {
        return Err(VaultError::DecryptFailed);
    }
    let raw = B64.decode(encoded).map_err(|_| VaultError::DecryptFailed)?;
    if raw.len() < 28 {
        return Err(VaultError::DecryptFailed);
    }
    let (nonce_bytes, ct) = raw.split_at(12);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(master_key));
    let pt = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ct)
        .map_err(|_| VaultError::DecryptFailed)?;
    String::from_utf8(pt).map_err(|_| VaultError::DecryptFailed)
}

/// Encrypt sensitive plaintext with XChaCha20-Poly1305 (empty AAD convenience wrapper).
pub fn encrypt_field(master_key: &[u8; 32], plaintext: &str) -> Result<String, VaultError> {
    encrypt_field_aad(master_key, "", plaintext)
}

/// Decrypt ciphertext produced by `encrypt_field` (empty AAD convenience wrapper).
pub fn decrypt_field(master_key: &[u8; 32], encoded: &str) -> Result<String, VaultError> {
    decrypt_field_aad(master_key, "", encoded)
}

/// Sign a short invite or relay token with domain-separated HMAC-SHA256 (URL-safe base64).
pub fn sign_token(secret: &[u8; 32], payload: &str) -> Result<String, VaultError> {
    let subkey = derive_subkey(secret, "pod/token/v1");
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(&*subkey).map_err(|_| VaultError::InvalidSignature)?;
    mac.update(payload.as_bytes());
    let sig = B64URL.encode(mac.finalize().into_bytes());
    Ok(format!("{}.{}", payload, sig))
}

/// Verify an HMAC-SHA256 signed token, enforce any `exp=<unix_secs>` claim, and return its payload.
pub fn verify_token(secret: &[u8; 32], token: &str) -> Result<String, VaultError> {
    verify_token_at(secret, token, current_unix_secs())
}

/// Verify an HMAC-SHA256 signed token against an explicit `now_unix` timestamp (for deterministic tests).
pub fn verify_token_at(secret: &[u8; 32], token: &str, now_unix: i64) -> Result<String, VaultError> {
    let (payload, sig_b64) = token.rsplit_once('.').ok_or(VaultError::InvalidSignature)?;
    let sig = B64URL
        .decode(sig_b64)
        .map_err(|_| VaultError::InvalidSignature)?;
    let subkey = derive_subkey(secret, "pod/token/v1");
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(&*subkey).map_err(|_| VaultError::InvalidSignature)?;
    mac.update(payload.as_bytes());
    mac.verify_slice(&sig)
        .map_err(|_| VaultError::InvalidSignature)?;

    // Enforce embedded `exp=<unix>` claim if present
    for part in payload.split([':', '|', ';']) {
        if let Some(exp_str) = part.strip_prefix("exp=") {
            let exp: i64 = exp_str.parse().map_err(|_| VaultError::InvalidSignature)?;
            if exp <= now_unix {
                return Err(VaultError::InvalidSignature);
            }
        }
    }
    Ok(payload.to_string())
}

/// Keyed deterministic canary variant index using HMAC-SHA256 (prevents unkeyed FNV forgery).
pub fn canary_variant_index(
    master_key: &[u8; 32],
    brief_id: &str,
    viewer_id: &str,
    num_variants: usize,
) -> usize {
    if num_variants == 0 {
        return 0;
    }
    let subkey = derive_subkey(master_key, "pod/canary/v1");
    let mut mac = <HmacSha256 as Mac>::new_from_slice(&*subkey).expect("HMAC accepts any key");
    mac.update(brief_id.as_bytes());
    mac.update(&[0u8]);
    mac.update(viewer_id.as_bytes());
    let digest = mac.finalize().into_bytes();
    let mut w = [0u8; 8];
    w.copy_from_slice(&digest[..8]);
    (u64::from_be_bytes(w) % num_variants as u64) as usize
}

fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------- Unbiased 2-of-3 GF(256) Shamir Secret Sharing (AES polynomial 0x11b) ----------

fn gf256_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

fn gf256_inv(a: u8) -> u8 {
    // a^254 in GF(256) via repeated squaring
    if a == 0 {
        return 0;
    }
    let mut res = 1u8;
    let mut base = a;
    let mut exp = 254u8;
    while exp > 0 {
        if (exp & 1) != 0 {
            res = gf256_mul(res, base);
        }
        base = gf256_mul(base, base);
        exp >>= 1;
    }
    res
}

fn share_checksum(x: u8, y: &[u8; 32]) -> [u8; 4] {
    let mut hasher = Sha256::new();
    hasher.update(b"MO-SHARE-V2");
    hasher.update([x]);
    hasher.update(y);
    let d = hasher.finalize();
    [d[0], d[1], d[2], d[3]]
}

/// Generate 32 random GF(256) slopes for a single 2-of-3 split-key ceremony.
pub fn new_share_slopes() -> Zeroizing<[u8; 32]> {
    let mut slopes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut slopes[..]);
    slopes
}

/// Compute a single checksummed Shamir share for index `x` (1..=3) from a ceremony's `slopes`.
pub fn share_for_index(
    master_key: &[u8; 32],
    slopes: &[u8; 32],
    x: u8,
) -> Result<String, VaultError> {
    if !(1..=3).contains(&x) {
        return Err(VaultError::RecoveryFailed);
    }
    let mut y = Zeroizing::new([0u8; 32]);
    for i in 0..32 {
        // f(x) = s + slope * x in GF(256); uniform slope in 0..=255 => zero bias
        y[i] = master_key[i] ^ gf256_mul(slopes[i], x);
    }
    let csum = share_checksum(x, &y);
    let mut buf = Zeroizing::new(Vec::with_capacity(1 + 32 + 4));
    buf.push(x);
    buf.extend_from_slice(&*y);
    buf.extend_from_slice(&csum);
    Ok(format!("MO-SHARE-{}-{}", x, B64URL.encode(&*buf)))
}

/// Split a 32-byte master key into 3 unbiased GF(256) Shamir shares (any 2 recover the key).
/// Each share carries a 4-byte SHA-256 integrity checksum.
pub fn split_master_key_2_of_3(master_key: &[u8; 32]) -> Vec<String> {
    let slopes = new_share_slopes();
    (1u8..=3u8)
        .map(|x| share_for_index(master_key, &slopes, x).expect("valid index 1..=3"))
        .collect()
}

/// Recover a 32-byte master key from 2 or more distinct, checksum-verified Shamir shares.
pub fn recover_master_key(encoded_shares: &[String]) -> Result<[u8; 32], VaultError> {
    if encoded_shares.len() < 2 {
        return Err(VaultError::RecoveryFailed);
    }
    let mut seen_x = HashSet::new();
    let mut parsed: Vec<(u8, [u8; 32])> = Vec::with_capacity(encoded_shares.len());

    for s in encoded_shares {
        let rest = s
            .strip_prefix("MO-SHARE-")
            .ok_or(VaultError::RecoveryFailed)?;
        let (idx_str, b64) = rest.split_once('-').ok_or(VaultError::RecoveryFailed)?;
        let declared_x: u8 = idx_str.parse().map_err(|_| VaultError::RecoveryFailed)?;
        let raw = B64URL.decode(b64).map_err(|_| VaultError::RecoveryFailed)?;
        if raw.len() != 37 {
            return Err(VaultError::RecoveryFailed);
        }
        let x = raw[0];
        if x == 0 || x != declared_x || !seen_x.insert(x) {
            return Err(VaultError::RecoveryFailed);
        }
        let mut y = [0u8; 32];
        y.copy_from_slice(&raw[1..33]);
        let expected_csum = share_checksum(x, &y);
        if raw[33..37] != expected_csum {
            return Err(VaultError::RecoveryFailed);
        }
        parsed.push((x, y));
    }

    // Lagrange interpolation at x = 0 for threshold 2 using first two distinct shares
    let (x0, y0) = parsed[0];
    let (x1, y1) = parsed[1];
    let denom_inv = gf256_inv(x0 ^ x1);
    let l0 = gf256_mul(x1, denom_inv);
    let l1 = gf256_mul(x0, denom_inv);

    let mut secret = [0u8; 32];
    for i in 0..32 {
        secret[i] = gf256_mul(y0[i], l0) ^ gf256_mul(y1[i], l1);
    }

    // If 3+ shares were provided, verify consistency across all shares
    if parsed.len() > 2 {
        let mut slope = [0u8; 32];
        for i in 0..32 {
            slope[i] = gf256_mul(y0[i] ^ secret[i], gf256_inv(x0));
        }
        for &(xk, ref yk) in &parsed[2..] {
            for i in 0..32 {
                if (secret[i] ^ gf256_mul(slope[i], xk)) != yk[i] {
                    return Err(VaultError::RecoveryFailed);
                }
            }
        }
    }

    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aead_round_trip_aad_binding_and_tamper_rejection() {
        let key = generate_master_key();
        let enc = encrypt_field_aad(&key, "people.contact_enc|p1", "516-555-0142").unwrap();
        assert_ne!(enc, "516-555-0142");
        assert_eq!(
            decrypt_field_aad(&key, "people.contact_enc|p1", &enc).unwrap(),
            "516-555-0142"
        );
        // Cross-row ciphertext swap must fail AAD check
        assert!(decrypt_field_aad(&key, "people.contact_enc|p2", &enc).is_err());

        let mut tampered = enc.clone();
        tampered.pop();
        tampered.push(if enc.ends_with('A') { 'B' } else { 'A' });
        assert!(decrypt_field_aad(&key, "people.contact_enc|p1", &tampered).is_err());
    }

    #[test]
    fn split_key_recovers_with_any_two_rejects_duplicates_and_tamper() {
        let key = generate_master_key();
        let shares = split_master_key_2_of_3(&key);
        assert_eq!(shares.len(), 3);
        assert!(shares.iter().all(|s| s.starts_with("MO-SHARE-")));

        assert_eq!(
            recover_master_key(&[shares[0].clone(), shares[1].clone()]).unwrap(),
            key
        );
        assert_eq!(
            recover_master_key(&[shares[1].clone(), shares[2].clone()]).unwrap(),
            key
        );
        assert_eq!(
            recover_master_key(&[shares[0].clone(), shares[2].clone()]).unwrap(),
            key
        );
        assert_eq!(
            recover_master_key(&shares).unwrap(),
            key
        );
        assert_eq!(
            recover_master_key(&[shares[0].clone()]),
            Err(VaultError::RecoveryFailed)
        );
        // Duplicate share must be rejected
        assert_eq!(
            recover_master_key(&[shares[0].clone(), shares[0].clone()]),
            Err(VaultError::RecoveryFailed)
        );
        // Bad prefix must be rejected
        let bad_prefix = shares[0].replacen("MO-SHARE-", "XX-SHARE-", 1);
        assert_eq!(
            recover_master_key(&[bad_prefix, shares[1].clone()]),
            Err(VaultError::RecoveryFailed)
        );
    }

    #[test]
    fn shamir_shares_have_no_zero_equality_bias() {
        let key = generate_master_key();
        let mut equal_bytes = 0usize;
        for _ in 0..300 {
            let shares = split_master_key_2_of_3(&key);
            for s in shares {
                let b64 = s.splitn(4, '-').nth(3).unwrap();
                let raw = B64URL.decode(b64).unwrap();
                for i in 0..32 {
                    if raw[1 + i] == key[i] {
                        equal_bytes += 1;
                    }
                }
            }
        }
        // Expected ~112.5 out of 28,800 bytes (unbiased 1/256); sharks gave 0!
        assert!(equal_bytes > 50, "unexpected bias: equal_bytes={equal_bytes}");
    }

    #[test]
    fn hmac_token_round_trip_and_expiry() {
        let key = generate_master_key();
        let tok = sign_token(&key, "invite:ring2:exp=2000").unwrap();
        assert_eq!(
            verify_token_at(&key, &tok, 1500).unwrap(),
            "invite:ring2:exp=2000"
        );
        // Expired token must fail
        assert!(verify_token_at(&key, &tok, 2000).is_err());
        assert!(verify_token_at(&key, &tok, 2500).is_err());
        // Tampered signature must fail
        assert!(verify_token_at(&key, &(tok + "x"), 1500).is_err());
    }
}
