use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use base64::{
    engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL},
    Engine as _,
};
use core_domain::{
    compass_bearing_label, estimate_walk_minutes, generate_anonymous_codename, haversine_meters,
    validate_c3_text_nonpartisan, OrgMode,
};
use crypto_vault::{
    decrypt_field_aad, encrypt_field_aad, generate_master_key, recover_master_key,
    split_master_key_2_of_3, zk_generate_keypair, zk_open_envelope, zk_seal_envelope,
};

fn to_c_string_ptr(s: &str) -> *mut c_char {
    match CString::new(s) {
        Ok(cs) => cs.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

unsafe fn c_str_to_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok()
}

fn decode_key_b64(key_b64: &str) -> Option<[u8; 32]> {
    let trimmed = key_b64.trim();
    let raw = B64
        .decode(trimmed)
        .or_else(|_| B64URL.decode(trimmed))
        .ok()?;
    raw.try_into().ok()
}

/// Frees a NUL-terminated string previously returned by `mobile-ffi`.
///
/// # Safety
/// `ptr` must be null or a pointer returned by a `gr_*` function in this crate that has not yet been freed.
#[no_mangle]
pub unsafe extern "C" fn gr_ffi_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

/// Generates a deterministic nature-word + 3-digit anonymous codename.
#[no_mangle]
pub extern "C" fn gr_generate_codename(seed: u64) -> *mut c_char {
    let name = generate_anonymous_codename(seed);
    to_c_string_ptr(&name)
}

/// Checks text against 501(c)(3) nonpartisan rules.
/// Returns `0` if valid, `1` if electioneering language is detected, `-1` if `text` is null or invalid UTF-8.
///
/// # Safety
/// `text` must be null or point to a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gr_validate_c3_text(text: *const c_char) -> i32 {
    let Some(s) = c_str_to_str(text) else {
        return -1;
    };
    match validate_c3_text_nonpartisan(OrgMode::Charity501c3, s) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Great-circle distance in meters between two coordinates.
#[no_mangle]
pub extern "C" fn gr_haversine_meters(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    haversine_meters(lat1, lng1, lat2, lng2)
}

/// 8-point compass bearing label from point 1 to point 2.
#[no_mangle]
pub extern "C" fn gr_compass_bearing(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> *mut c_char {
    let dir = compass_bearing_label(lat1, lng1, lat2, lng2);
    to_c_string_ptr(dir)
}

/// Estimated walking minutes at ~80 meters/minute (minimum 1).
#[no_mangle]
pub extern "C" fn gr_estimate_walk_minutes(meters: f64) -> u32 {
    estimate_walk_minutes(meters)
}

/// Generates a fresh 32-byte key encoded as Base64 for local encrypted drafts.
#[no_mangle]
pub extern "C" fn gr_generate_device_key_b64() -> *mut c_char {
    let key = generate_master_key();
    let encoded = B64.encode(key);
    to_c_string_ptr(&encoded)
}

/// Encrypts a local draft with XChaCha20-Poly1305 bound to `aad`.
///
/// # Safety
/// All non-null pointers must point to valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn gr_encrypt_local_draft(
    key_b64: *const c_char,
    aad: *const c_char,
    plaintext: *const c_char,
) -> *mut c_char {
    let (Some(kb64), Some(aad_s), Some(pt)) = (
        c_str_to_str(key_b64),
        c_str_to_str(aad),
        c_str_to_str(plaintext),
    ) else {
        return std::ptr::null_mut();
    };
    let Some(key) = decode_key_b64(kb64) else {
        return std::ptr::null_mut();
    };
    match encrypt_field_aad(&key, aad_s, pt) {
        Ok(ct) => to_c_string_ptr(&ct),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Decrypts a local draft previously encrypted by `gr_encrypt_local_draft`.
///
/// # Safety
/// All non-null pointers must point to valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn gr_decrypt_local_draft(
    key_b64: *const c_char,
    aad: *const c_char,
    ciphertext: *const c_char,
) -> *mut c_char {
    let (Some(kb64), Some(aad_s), Some(ct)) = (
        c_str_to_str(key_b64),
        c_str_to_str(aad),
        c_str_to_str(ciphertext),
    ) else {
        return std::ptr::null_mut();
    };
    let Some(key) = decode_key_b64(kb64) else {
        return std::ptr::null_mut();
    };
    match decrypt_field_aad(&key, aad_s, ct) {
        Ok(pt) => to_c_string_ptr(&pt),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Generates a fresh Zero-Knowledge P-256 keypair returned as JSON `{"pk":"...","sk":"..."}` (base64url).
#[no_mangle]
pub extern "C" fn gr_zk_generate_keypair_json() -> *mut c_char {
    let kp = zk_generate_keypair();
    let sk_b64u = B64URL.encode(*kp.secret_key_bytes);
    let json = format!(r#"{{"pk":"{}","sk":"{}"}}"#, kp.public_key_b64u, sk_b64u);
    to_c_string_ptr(&json)
}

/// Seals `plaintext` to a recipient's P-256 public key (`pk_b64u`) bound to `aad` (Envelope v3).
///
/// # Safety
/// All non-null pointers must point to valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn gr_zk_seal(
    pk_b64u: *const c_char,
    aad: *const c_char,
    plaintext: *const c_char,
) -> *mut c_char {
    let (Some(pk), Some(aad_s), Some(pt)) = (
        c_str_to_str(pk_b64u),
        c_str_to_str(aad),
        c_str_to_str(plaintext),
    ) else {
        return std::ptr::null_mut();
    };
    match zk_seal_envelope(pk, aad_s, pt) {
        Ok(env) => to_c_string_ptr(&env),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Opens a `v3.` sealed envelope using the recipient's 32-byte P-256 secret scalar (`sk_b64u`) and `aad`.
///
/// # Safety
/// All non-null pointers must point to valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn gr_zk_open(
    sk_b64u: *const c_char,
    aad: *const c_char,
    envelope: *const c_char,
) -> *mut c_char {
    let (Some(sk_s), Some(aad_s), Some(env)) = (
        c_str_to_str(sk_b64u),
        c_str_to_str(aad),
        c_str_to_str(envelope),
    ) else {
        return std::ptr::null_mut();
    };
    let Some(sk) = decode_key_b64(sk_s) else {
        return std::ptr::null_mut();
    };
    match zk_open_envelope(&sk, aad_s, env) {
        Ok(pt) => to_c_string_ptr(&pt),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Splits a 32-byte base64/base64url secret key into 3 unbiased 2-of-3 Shamir shares (JSON array).
///
/// # Safety
/// `sk_b64u` must point to a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn gr_zk_split_key_2_of_3_json(sk_b64u: *const c_char) -> *mut c_char {
    let Some(sk_s) = c_str_to_str(sk_b64u) else {
        return std::ptr::null_mut();
    };
    let Some(sk) = decode_key_b64(sk_s) else {
        return std::ptr::null_mut();
    };
    let shares = split_master_key_2_of_3(&sk);
    let json = format!(r#"["{}","{}","{}"]"#, shares[0], shares[1], shares[2]);
    to_c_string_ptr(&json)
}

/// Recovers a 32-byte secret key (base64url) from 2 distinct `MO-SHARE-...` Shamir shares.
///
/// # Safety
/// `share1` and `share2` must point to valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn gr_zk_recover_key_b64u(
    share1: *const c_char,
    share2: *const c_char,
) -> *mut c_char {
    let (Some(s1), Some(s2)) = (c_str_to_str(share1), c_str_to_str(share2)) else {
        return std::ptr::null_mut();
    };
    match recover_master_key(&[s1.to_string(), s2.to_string()]) {
        Ok(sk) => to_c_string_ptr(&B64URL.encode(sk)),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn take_and_free(ptr: *mut c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        let s = CStr::from_ptr(ptr).to_str().ok()?.to_string();
        gr_ffi_free_string(ptr);
        Some(s)
    }

    #[test]
    fn codename_and_free_roundtrip() {
        unsafe {
            let ptr = gr_generate_codename(1234567);
            let name = take_and_free(ptr).expect("non-null codename");
            assert!(name.contains('-'));
        }
    }

    #[test]
    fn c3_validation_blocks_electioneering_and_handles_null() {
        unsafe {
            assert_eq!(gr_validate_c3_text(std::ptr::null()), -1);

            let ok_c = CString::new("Adopt lead water testing transparency resolution").unwrap();
            assert_eq!(gr_validate_c3_text(ok_c.as_ptr()), 0);

            let bad_c = CString::new("Vote for candidate Jane Doe").unwrap();
            assert_eq!(gr_validate_c3_text(bad_c.as_ptr()), 1);
        }
    }

    #[test]
    fn walk_metrics_and_bearing_work() {
        unsafe {
            let dist = gr_haversine_meters(40.7062, -73.6187, 40.7107, -73.6187);
            assert!(dist > 450.0 && dist < 550.0);
            assert_eq!(gr_estimate_walk_minutes(dist), 6);
            let bearing = take_and_free(gr_compass_bearing(40.7062, -73.6187, 40.7107, -73.6187))
                .expect("bearing");
            assert_eq!(bearing, "N");
        }
    }

    #[test]
    fn local_draft_encrypt_decrypt_roundtrip_and_aad_check() {
        unsafe {
            let key_b64 = take_and_free(gr_generate_device_key_b64()).expect("key");
            let key_c = CString::new(key_b64).unwrap();
            let aad_c = CString::new("testimony:hempstead").unwrap();
            let wrong_aad_c = CString::new("testimony:other").unwrap();
            let pt_c = CString::new("Clean water for Hempstead schools.").unwrap();

            let ct = take_and_free(gr_encrypt_local_draft(
                key_c.as_ptr(),
                aad_c.as_ptr(),
                pt_c.as_ptr(),
            ))
            .expect("ciphertext");
            assert!(ct.starts_with("v2."));

            let ct_c = CString::new(ct).unwrap();
            let pt_out = take_and_free(gr_decrypt_local_draft(
                key_c.as_ptr(),
                aad_c.as_ptr(),
                ct_c.as_ptr(),
            ))
            .expect("decrypted plaintext");
            assert_eq!(pt_out, "Clean water for Hempstead schools.");

            assert!(gr_decrypt_local_draft(
                key_c.as_ptr(),
                wrong_aad_c.as_ptr(),
                ct_c.as_ptr(),
            )
            .is_null());
        }
    }
}
