use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Key, Nonce,
};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use sharks::{Share, Sharks};
use thiserror::Error;

type HmacSha256 = Hmac<Sha256>;

/// Errors from audited cryptographic primitives.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VaultError {
    #[error("Encryption failed")]
    EncryptFailed,
    #[error("Decryption failed or ciphertext tampered")]
    DecryptFailed,
    #[error("Invalid token signature")]
    InvalidSignature,
    #[error("Recovery requires at least 2 valid shares")]
    RecoveryFailed,
}

/// Generate a fresh 32-byte master key.
pub fn generate_master_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut k);
    k
}

/// Encrypt sensitive plaintext (e.g. contact info or Ring 3 briefs) with ChaCha20-Poly1305.
pub fn encrypt_field(master_key: &[u8; 32], plaintext: &str) -> Result<String, VaultError> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(master_key));
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|_| VaultError::EncryptFailed)?;
    let mut out = Vec::with_capacity(12 + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(B64.encode(out))
}

/// Decrypt ChaCha20-Poly1305 ciphertext produced by `encrypt_field`.
pub fn decrypt_field(master_key: &[u8; 32], encoded: &str) -> Result<String, VaultError> {
    let raw = B64.decode(encoded).map_err(|_| VaultError::DecryptFailed)?;
    if raw.len() < 13 {
        return Err(VaultError::DecryptFailed);
    }
    let (nonce_bytes, ct) = raw.split_at(12);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(master_key));
    let pt = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ct)
        .map_err(|_| VaultError::DecryptFailed)?;
    String::from_utf8(pt).map_err(|_| VaultError::DecryptFailed)
}

/// Sign a short invite or relay token with HMAC-SHA256.
pub fn sign_token(secret: &[u8; 32], payload: &str) -> Result<String, VaultError> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret).map_err(|_| VaultError::InvalidSignature)?;
    mac.update(payload.as_bytes());
    let sig = B64.encode(mac.finalize().into_bytes());
    Ok(format!("{}.{}", payload, sig))
}

/// Verify an HMAC-SHA256 signed token and return its payload.
pub fn verify_token(secret: &[u8; 32], token: &str) -> Result<String, VaultError> {
    let (payload, sig_b64) = token.rsplit_once('.').ok_or(VaultError::InvalidSignature)?;
    let sig = B64.decode(sig_b64).map_err(|_| VaultError::InvalidSignature)?;
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret).map_err(|_| VaultError::InvalidSignature)?;
    mac.update(payload.as_bytes());
    mac.verify_slice(&sig).map_err(|_| VaultError::InvalidSignature)?;
    Ok(payload.to_string())
}

/// Split a 32-byte master key into 3 Shamir shares (any 2 recover the key).
pub fn split_master_key_2_of_3(master_key: &[u8; 32]) -> Vec<String> {
    let sharks = Sharks(2);
    let dealer = sharks.dealer(master_key);
    dealer
        .take(3)
        .enumerate()
        .map(|(idx, share)| {
            let bytes: Vec<u8> = Vec::from(&share);
            format!("MO-SHARE-{}-{}", idx + 1, B64.encode(bytes))
        })
        .collect()
}

/// Recover a 32-byte master key from 2 or more Shamir shares.
pub fn recover_master_key(encoded_shares: &[String]) -> Result<[u8; 32], VaultError> {
    if encoded_shares.len() < 2 {
        return Err(VaultError::RecoveryFailed);
    }
    let mut parsed: Vec<Share> = Vec::with_capacity(encoded_shares.len());
    for s in encoded_shares {
        let b64 = s
            .splitn(4, '-')
            .nth(3)
            .ok_or(VaultError::RecoveryFailed)?;
        let raw = B64.decode(b64).map_err(|_| VaultError::RecoveryFailed)?;
        let share = Share::try_from(raw.as_slice()).map_err(|_| VaultError::RecoveryFailed)?;
        parsed.push(share);
    }
    let sharks = Sharks(2);
    let secret = sharks
        .recover(&parsed)
        .map_err(|_| VaultError::RecoveryFailed)?;
    let arr: [u8; 32] = secret.try_into().map_err(|_| VaultError::RecoveryFailed)?;
    Ok(arr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aead_round_trip_and_tamper_rejection() {
        let key = generate_master_key();
        let enc = encrypt_field(&key, "516-555-0142").unwrap();
        assert_ne!(enc, "516-555-0142");
        assert_eq!(decrypt_field(&key, &enc).unwrap(), "516-555-0142");

        let mut tampered = enc.clone();
        tampered.pop();
        tampered.push(if enc.ends_with('A') { 'B' } else { 'A' });
        assert!(decrypt_field(&key, &tampered).is_err());
    }

    #[test]
    fn split_key_recovers_with_any_two_and_fails_with_one() {
        let key = generate_master_key();
        let shares = split_master_key_2_of_3(&key);
        assert_eq!(shares.len(), 3);
        assert!(shares.iter().all(|s| s.starts_with("MO-SHARE-")));

        assert_eq!(recover_master_key(&[shares[0].clone(), shares[1].clone()]).unwrap(), key);
        assert_eq!(recover_master_key(&[shares[1].clone(), shares[2].clone()]).unwrap(), key);
        assert_eq!(recover_master_key(&[shares[0].clone(), shares[2].clone()]).unwrap(), key);
        assert_eq!(recover_master_key(&[shares[0].clone()]), Err(VaultError::RecoveryFailed));
    }

    #[test]
    fn hmac_token_round_trip() {
        let key = generate_master_key();
        let tok = sign_token(&key, "invite:ring2:exp=999999").unwrap();
        assert_eq!(verify_token(&key, &tok).unwrap(), "invite:ring2:exp=999999");
        assert!(verify_token(&key, &(tok + "x")).is_err());
    }
}
