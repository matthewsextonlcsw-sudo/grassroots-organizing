//! Envelope v3: Client-side Zero-Knowledge Sealed-Box Encryption
//!
//! Protocol (100% interoperable with browser WebCrypto `SubtleCrypto` & Apple CryptoKit):
//! - Curve: NIST P-256 (`secp256r1`)
//! - Public key encoding: 65-byte uncompressed SEC1 (`0x04 || X(32) || Y(32)`), base64url (no pad)
//! - Private key encoding: 32-byte big-endian scalar, base64url (no pad) — directly compatible with 2-of-3 Shamir splitting
//! - Key derivation: HKDF-SHA256(ikm = ECDH(ephem, recipient).raw_secret_bytes(), salt = ephem_pk(65) || recipient_pk(65), info = "grassroots-zk-v3|" || aad) -> 32-byte AES-256 key
//! - AEAD: AES-256-GCM with 12-byte random IV and AAD = `aad.as_bytes()`
//! - Wire format: `v3.<ephem_pk_b64u>.<iv_b64u>.<ct_and_tag_b64u>`

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Key, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine as _};
use hkdf::Hkdf;
use p256::{
    ecdh::{diffie_hellman, EphemeralSecret},
    elliptic_curve::sec1::ToEncodedPoint,
    PublicKey, SecretKey,
};
use rand::{rngs::OsRng, RngCore};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::VaultError;

/// A P-256 keypair encoded for Zero-Knowledge Pod custody.
/// `public_key_b64u` is safe to publish on the pod (`org_pk` or `dev_pk`).
/// `secret_key_bytes` (32 bytes) must NEVER be sent to a managed server in plaintext.
pub struct ZkKeypair {
    pub public_key_b64u: String,
    pub secret_key_bytes: Zeroizing<[u8; 32]>,
}

/// Generate a fresh P-256 keypair for a Zero-Knowledge Pod or Ring 3/4 device.
pub fn zk_generate_keypair() -> ZkKeypair {
    let sk = SecretKey::random(&mut OsRng);
    let pk = sk.public_key();
    let pk_bytes = pk.to_encoded_point(false);
    let raw_sk = sk.to_bytes();
    let mut sk_arr = Zeroizing::new([0u8; 32]);
    sk_arr.copy_from_slice(&raw_sk);
    ZkKeypair {
        public_key_b64u: B64URL.encode(pk_bytes.as_bytes()),
        secret_key_bytes: sk_arr,
    }
}

/// Validate that `pk_b64u` is a valid uncompressed 65-byte P-256 SEC1 public key.
pub fn zk_validate_public_key(pk_b64u: &str) -> Result<PublicKey, VaultError> {
    let raw = B64URL
        .decode(pk_b64u.trim())
        .map_err(|_| VaultError::EncryptFailed)?;
    if raw.len() != 65 || raw[0] != 0x04 {
        return Err(VaultError::EncryptFailed);
    }
    PublicKey::from_sec1_bytes(&raw).map_err(|_| VaultError::EncryptFailed)
}

/// Derive the uncompressed 65-byte public key (base64url) from a 32-byte P-256 secret scalar.
pub fn zk_public_key_from_secret(sk_bytes: &[u8; 32]) -> Result<String, VaultError> {
    let sk = SecretKey::from_slice(sk_bytes).map_err(|_| VaultError::DecryptFailed)?;
    let pk_bytes = sk.public_key().to_encoded_point(false);
    Ok(B64URL.encode(pk_bytes.as_bytes()))
}

fn derive_v3_aes_key(
    shared_secret: &[u8],
    ephem_pk_raw: &[u8],
    recipient_pk_raw: &[u8],
    aad: &str,
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    let mut salt = Vec::with_capacity(ephem_pk_raw.len() + recipient_pk_raw.len());
    salt.extend_from_slice(ephem_pk_raw);
    salt.extend_from_slice(recipient_pk_raw);

    let mut info = Vec::with_capacity(17 + aad.len());
    info.extend_from_slice(b"grassroots-zk-v3|");
    info.extend_from_slice(aad.as_bytes());

    let hk = Hkdf::<Sha256>::new(Some(&salt), shared_secret);
    let mut okm = Zeroizing::new([0u8; 32]);
    hk.expand(&info, &mut *okm)
        .map_err(|_| VaultError::EncryptFailed)?;
    Ok(okm)
}

/// Seal `plaintext` to a recipient's P-256 public key (`recipient_pk_b64u`) bound to `aad`.
/// Produces `v3.<ephem_pk_b64u>.<iv_b64u>.<ct_and_tag_b64u>`.
pub fn zk_seal_envelope(
    recipient_pk_b64u: &str,
    aad: &str,
    plaintext: &str,
) -> Result<String, VaultError> {
    let recipient_pk = zk_validate_public_key(recipient_pk_b64u)?;
    let recipient_pk_raw = recipient_pk.to_encoded_point(false);

    let ephem_sk = EphemeralSecret::random(&mut OsRng);
    let ephem_pk = ephem_sk.public_key();
    let ephem_pk_raw = ephem_pk.to_encoded_point(false);

    let shared = ephem_sk.diffie_hellman(&recipient_pk);
    let aes_key = derive_v3_aes_key(
        shared.raw_secret_bytes().as_slice(),
        ephem_pk_raw.as_bytes(),
        recipient_pk_raw.as_bytes(),
        aad,
    )?;

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*aes_key));
    let mut iv = [0u8; 12];
    OsRng.fill_bytes(&mut iv);
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&iv),
            Payload {
                msg: plaintext.as_bytes(),
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| VaultError::EncryptFailed)?;

    Ok(format!(
        "v3.{}.{}.{}",
        B64URL.encode(ephem_pk_raw.as_bytes()),
        B64URL.encode(iv),
        B64URL.encode(ct)
    ))
}

/// Open a `v3.` sealed envelope using the recipient's 32-byte P-256 secret scalar (`sk_bytes`) and `aad`.
pub fn zk_open_envelope(
    sk_bytes: &[u8; 32],
    aad: &str,
    envelope: &str,
) -> Result<String, VaultError> {
    let rest = envelope
        .strip_prefix("v3.")
        .ok_or(VaultError::DecryptFailed)?;
    let parts: Vec<&str> = rest.split('.').collect();
    if parts.len() != 3 {
        return Err(VaultError::DecryptFailed);
    }

    let ephem_pk_raw = B64URL
        .decode(parts[0])
        .map_err(|_| VaultError::DecryptFailed)?;
    if ephem_pk_raw.len() != 65 || ephem_pk_raw[0] != 0x04 {
        return Err(VaultError::DecryptFailed);
    }
    let iv_raw = B64URL
        .decode(parts[1])
        .map_err(|_| VaultError::DecryptFailed)?;
    if iv_raw.len() != 12 {
        return Err(VaultError::DecryptFailed);
    }
    let ct_raw = B64URL
        .decode(parts[2])
        .map_err(|_| VaultError::DecryptFailed)?;
    if ct_raw.len() < 16 {
        return Err(VaultError::DecryptFailed);
    }

    let sk = SecretKey::from_slice(sk_bytes).map_err(|_| VaultError::DecryptFailed)?;
    let recipient_pk_raw = sk.public_key().to_encoded_point(false);
    let ephem_pk =
        PublicKey::from_sec1_bytes(&ephem_pk_raw).map_err(|_| VaultError::DecryptFailed)?;

    let shared = diffie_hellman(sk.to_nonzero_scalar(), ephem_pk.as_affine());
    let aes_key = derive_v3_aes_key(
        shared.raw_secret_bytes().as_slice(),
        &ephem_pk_raw,
        recipient_pk_raw.as_bytes(),
        aad,
    )?;

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&*aes_key));
    let pt = cipher
        .decrypt(
            Nonce::from_slice(&iv_raw),
            Payload {
                msg: &ct_raw,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| VaultError::DecryptFailed)?;
    String::from_utf8(pt).map_err(|_| VaultError::DecryptFailed)
}

/// Basic structural check for a server storing an opaque client-sealed `v3.` envelope
/// (verifies format & bounds without ever being able to decrypt it).
pub fn is_valid_zk_envelope_format(envelope: &str) -> bool {
    let Some(rest) = envelope.strip_prefix("v3.") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    let Ok(epk) = B64URL.decode(parts[0]) else {
        return false;
    };
    let Ok(iv) = B64URL.decode(parts[1]) else {
        return false;
    };
    let Ok(ct) = B64URL.decode(parts[2]) else {
        return false;
    };
    epk.len() == 65 && epk[0] == 0x04 && iv.len() == 12 && ct.len() >= 16
}

/// Wrap an organization's 32-byte `org_sk` for a specific Ring 3/4 member's device public key.
pub fn zk_wrap_org_secret_for_device(
    member_dev_pk_b64u: &str,
    member_person_id: &str,
    org_sk: &[u8; 32],
) -> Result<String, VaultError> {
    let aad = format!("zk.wrap|{member_person_id}");
    let sk_b64u = Zeroizing::new(B64URL.encode(org_sk));
    zk_seal_envelope(member_dev_pk_b64u, &aad, &sk_b64u)
}

/// Unwrap an organization's 32-byte `org_sk` using the member's own device secret key.
pub fn zk_unwrap_org_secret_for_device(
    member_dev_sk: &[u8; 32],
    member_person_id: &str,
    wrapped_envelope: &str,
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    let aad = format!("zk.wrap|{member_person_id}");
    let sk_b64u = Zeroizing::new(zk_open_envelope(member_dev_sk, &aad, wrapped_envelope)?);
    let raw = Zeroizing::new(
        B64URL
            .decode(sk_b64u.as_str())
            .map_err(|_| VaultError::DecryptFailed)?,
    );
    let arr: [u8; 32] = raw
        .as_slice()
        .try_into()
        .map_err(|_| VaultError::DecryptFailed)?;
    Ok(Zeroizing::new(arr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{recover_master_key, split_master_key_2_of_3};

    #[test]
    fn zk_v3_seal_open_aad_binding_and_tamper_rejection() {
        let org = zk_generate_keypair();
        assert!(zk_validate_public_key(&org.public_key_b64u).is_ok());
        assert_eq!(
            zk_public_key_from_secret(&org.secret_key_bytes).unwrap(),
            org.public_key_b64u
        );

        let payload = r#"{"handle":"Maria G","contact":"516-555-0199","district":"District 2"}"#;
        let env = zk_seal_envelope(&org.public_key_b64u, "people.zk|p1", payload).unwrap();
        assert!(env.starts_with("v3."));
        assert!(is_valid_zk_envelope_format(&env));
        assert!(!env.contains("Maria"));
        assert!(!env.contains("516-555-0199"));

        // Recipient opens cleanly
        let opened = zk_open_envelope(&org.secret_key_bytes, "people.zk|p1", &env).unwrap();
        assert_eq!(opened, payload);

        // Wrong AAD fails (prevents cross-row swap)
        assert!(zk_open_envelope(&org.secret_key_bytes, "people.zk|p2", &env).is_err());

        // Wrong keypair fails
        let other = zk_generate_keypair();
        assert!(zk_open_envelope(&other.secret_key_bytes, "people.zk|p1", &env).is_err());

        // Tampered ciphertext fails
        let mut tampered = env.clone();
        tampered.pop();
        tampered.push(if env.ends_with('A') { 'B' } else { 'A' });
        assert!(zk_open_envelope(&org.secret_key_bytes, "people.zk|p1", &tampered).is_err());
    }

    #[test]
    fn zk_org_secret_splits_2_of_3_and_wraps_for_steward_devices() {
        let org = zk_generate_keypair();
        let shares = split_master_key_2_of_3(&org.secret_key_bytes);
        let recovered = recover_master_key(&[shares[0].clone(), shares[2].clone()]).unwrap();
        assert_eq!(recovered, *org.secret_key_bytes);

        let steward_dev = zk_generate_keypair();
        let wrapped =
            zk_wrap_org_secret_for_device(&steward_dev.public_key_b64u, "steward-2", &recovered)
                .unwrap();
        let unwrapped =
            zk_unwrap_org_secret_for_device(&steward_dev.secret_key_bytes, "steward-2", &wrapped)
                .unwrap();
        assert_eq!(*unwrapped, *org.secret_key_bytes);

        // Wrong member ID cannot unwrap
        assert!(
            zk_unwrap_org_secret_for_device(&steward_dev.secret_key_bytes, "steward-3", &wrapped)
                .is_err()
        );
    }
}
