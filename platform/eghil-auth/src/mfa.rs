//! MFA primitives: TOTP (RFC 6238), recovery codes, and passkeys/WebAuthn
//! (registration + assertion verification). WebAuthn uses a bounded CBOR/COSE
//! decoder and `ring` signature verification so no native XML/libxml2 or extra
//! crypto dependency is required.
//!
//! Attestation policy: `none` and `packed` self-attestation are accepted; any
//! certificate-chain (`x5c`) attestation is rejected unless a caller pins and
//! verifies it externally. Assertion signatures support ES256/ES384/EdDSA/RS256.

use base64::Engine;
use eghil_foundation::{AppError, SealedEnvelope, Sealer, Secret};
use eghil_tokens::AesGcmSealer;
use rand::RngCore;
use ring::hmac;
use ring::signature::{
    UnparsedPublicKey, ECDSA_P256_SHA256_ASN1, ECDSA_P384_SHA384_ASN1, RSA_PKCS1_2048_8192_SHA256,
    RSA_PKCS1_2048_8192_SHA384, RSA_PKCS1_2048_8192_SHA512,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;
const B32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const MAX_WEBAUTHN_FIELD_BYTES: usize = 64 * 1024;

pub fn b64url(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub fn b64url_decode(value: &str) -> Result<Vec<u8>, AppError> {
    B64.decode(value.trim())
        .map_err(|_| AppError::validation("invalid base64url value"))
}

pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut out);
    out
}

pub fn random_token(len: usize) -> String {
    b64url(&random_bytes(len))
}

pub fn sha256_hex(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    hex_bytes(&digest)
}

pub fn sha256_bytes(value: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(value);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

// ------------------------------------------------------------------ base32

pub fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for byte in bytes {
        buffer = (buffer << 8) | *byte as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[((buffer >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(B32[((buffer << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

pub fn base32_decode(input: &str) -> Result<Vec<u8>, AppError> {
    let mut out = Vec::with_capacity(input.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for ch in input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=' && *c != '-')
    {
        let upper = ch.to_ascii_uppercase();
        let value =
            B32.iter()
                .position(|b| *b as char == upper)
                .ok_or_else(|| AppError::validation("invalid base32 secret"))? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    if bits >= 5 {
        return Err(AppError::validation("truncated base32 secret"));
    }
    Ok(out)
}

// -------------------------------------------------------------------- TOTP

/// Generate a 160-bit TOTP secret encoded as base32 (no padding).
pub fn generate_totp_secret() -> String {
    base32_encode(&random_bytes(20))
}

pub fn totp_code(secret_base32: &str, unix_secs: i64, digits: usize) -> Result<String, AppError> {
    if !(6..=8).contains(&digits) {
        return Err(AppError::validation("TOTP digits must be 6..=8"));
    }
    let secret = base32_decode(secret_base32)?;
    if secret.len() < 16 {
        return Err(AppError::validation("TOTP secret is too short"));
    }
    let step = unix_secs.div_euclid(30) as u64;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &secret);
    let tag = hmac::sign(&key, &step.to_be_bytes());
    let bytes = tag.as_ref();
    let offset = (bytes[bytes.len() - 1] & 0x0f) as usize;
    if offset + 4 > bytes.len() {
        return Err(AppError::internal("TOTP truncation offset out of range"));
    }
    let binary = ((bytes[offset] as u32 & 0x7f) << 24)
        | ((bytes[offset + 1] as u32) << 16)
        | ((bytes[offset + 2] as u32) << 8)
        | bytes[offset + 3] as u32;
    let modulus = 10u32.pow(digits as u32);
    Ok(format!("{:0width$}", binary % modulus, width = digits))
}

/// Verify a TOTP code with +/- `window` steps of clock skew.
pub fn verify_totp(secret_base32: &str, provided: &str, window: i64) -> Result<bool, AppError> {
    if !(0..=5).contains(&window) {
        return Err(AppError::validation("TOTP window must be 0..=5"));
    }
    let provided = provided.trim();
    if provided.len() != 6 || !provided.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(false);
    }
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let mut matched = 0u8;
    for delta in -window..=window {
        let code = totp_code(secret_base32, now + delta * 30, 6)?;
        matched |= u8::from(constant_time_eq(code.as_bytes(), provided.as_bytes()));
    }
    Ok(matched != 0)
}

pub fn verify_totp_at(
    secret_base32: &str,
    provided: &str,
    unix_secs: i64,
    window: i64,
) -> Result<bool, AppError> {
    if !(0..=5).contains(&window) {
        return Err(AppError::validation("TOTP window must be 0..=5"));
    }
    let provided = provided.trim();
    if provided.len() != 6 || !provided.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(false);
    }
    let mut matched = 0u8;
    for delta in -window..=window {
        let code = totp_code(secret_base32, unix_secs + delta * 30, 6)?;
        matched |= u8::from(constant_time_eq(code.as_bytes(), provided.as_bytes()));
    }
    Ok(matched != 0)
}

// ------------------------------------------------------------ recovery codes

pub fn normalize_recovery_code(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase() as char)
        .collect()
}

pub fn hash_recovery_code(code: &str) -> String {
    sha256_hex(&format!(
        "eghil-recovery-v1:{}",
        normalize_recovery_code(code)
    ))
}

/// Generate `count` one-time recovery codes and their persisted hashes.
pub fn generate_recovery_codes(count: usize) -> (Vec<String>, Vec<String>) {
    let mut codes = Vec::with_capacity(count);
    let mut hashes = Vec::with_capacity(count);
    while codes.len() < count {
        let raw = base32_encode(&random_bytes(8));
        let compact: String = raw.chars().take(10).collect();
        if compact.len() < 10 {
            continue;
        }
        let code = format!("{}-{}", &compact[..5], &compact[5..]);
        let hash = hash_recovery_code(&code);
        if !hashes.contains(&hash) {
            hashes.push(hash);
            codes.push(code);
        }
    }
    (codes, hashes)
}

/// One-time redemption. Removes the matching hash on success.
pub fn consume_recovery_code(hashes: &mut Vec<String>, provided: &str) -> bool {
    let candidate = hash_recovery_code(provided);
    let mut found = None;
    for (index, stored) in hashes.iter().enumerate() {
        if constant_time_eq(stored.as_bytes(), candidate.as_bytes()) {
            found = Some(index);
        }
    }
    if let Some(index) = found {
        hashes.remove(index);
        true
    } else {
        false
    }
}

// --------------------------------------------------------------- secret seal

pub fn seal_secret(key: &[u8; 32], plaintext: &str) -> Result<SealedEnvelope, AppError> {
    AesGcmSealer::new(*key).seal("auth-v1", &Secret::new(plaintext))
}

pub fn open_secret(key: &[u8; 32], envelope: &SealedEnvelope) -> Result<String, AppError> {
    Ok(AesGcmSealer::new(*key).open(envelope)?.expose().to_string())
}

pub fn serialize_sealed(envelope: &SealedEnvelope) -> serde_json::Value {
    serde_json::json!({
        "alg": envelope.alg,
        "key_id": envelope.key_id,
        "nonce": b64url(&envelope.nonce),
        "ciphertext": b64url(&envelope.ciphertext),
    })
}

pub fn deserialize_sealed(value: &serde_json::Value) -> Result<SealedEnvelope, AppError> {
    let field = |name: &str| {
        value
            .get(name)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| AppError::validation(format!("sealed envelope missing {name}")))
    };
    Ok(SealedEnvelope::new(
        field("alg")?,
        field("key_id")?,
        b64url_decode(field("nonce")?)?,
        b64url_decode(field("ciphertext")?)?,
    ))
}

// ---------------------------------------------------------------- CBOR/COSE

const MAX_CBOR_DEPTH: usize = 8;
const MAX_CBOR_ITEMS: usize = 2048;

#[derive(Debug, Clone, PartialEq)]
enum Cbor {
    Uint(u64),
    Neg(i64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    Map(Vec<(Cbor, Cbor)>),
    Bool(bool),
    Null,
    Other(u8),
}

impl Cbor {
    fn as_int(&self) -> Option<i64> {
        match self {
            Cbor::Uint(v) => i64::try_from(*v).ok(),
            Cbor::Neg(v) => Some(*v),
            _ => None,
        }
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Cbor::Bytes(v) => Some(v),
            _ => None,
        }
    }

    fn as_text(&self) -> Option<&str> {
        match self {
            Cbor::Text(v) => Some(v),
            _ => None,
        }
    }

    fn map_get_int(&self, key: i64) -> Option<&Cbor> {
        match self {
            Cbor::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.as_int() == Some(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }

    fn map_get(&self, key: &str) -> Option<&Cbor> {
        match self {
            Cbor::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.as_text() == Some(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
}

fn cbor_decode(data: &[u8]) -> Result<Cbor, AppError> {
    let mut offset = 0usize;
    let mut items = 0usize;
    let value = cbor_decode_at(data, &mut offset, 0, &mut items)?;
    if offset != data.len() {
        return Err(AppError::validation("trailing bytes after CBOR value"));
    }
    Ok(value)
}

fn parse_uint_arg(data: &[u8], offset: &mut usize, info: u8) -> Result<u64, AppError> {
    let take = |n: usize, offset: &mut usize| -> Result<&[u8], AppError> {
        if *offset + n > data.len() {
            return Err(AppError::validation("truncated CBOR value"));
        }
        let slice = &data[*offset..*offset + n];
        *offset += n;
        Ok(slice)
    };
    Ok(match info {
        0..=23 => info as u64,
        24 => take(1, offset)?[0] as u64,
        25 => u16::from_be_bytes(take(2, offset)?.try_into().unwrap()) as u64,
        26 => u32::from_be_bytes(take(4, offset)?.try_into().unwrap()) as u64,
        27 => u64::from_be_bytes(take(8, offset)?.try_into().unwrap()),
        _ => return Err(AppError::validation("unsupported CBOR length encoding")),
    })
}

fn cbor_decode_at(
    data: &[u8],
    offset: &mut usize,
    depth: usize,
    items: &mut usize,
) -> Result<Cbor, AppError> {
    if depth > MAX_CBOR_DEPTH {
        return Err(AppError::validation("CBOR nesting limit exceeded"));
    }
    *items += 1;
    if *items > MAX_CBOR_ITEMS {
        return Err(AppError::validation("CBOR item limit exceeded"));
    }
    if *offset >= data.len() {
        return Err(AppError::validation("truncated CBOR input"));
    }
    let initial = data[*offset];
    *offset += 1;
    let major = initial >> 5;
    let info = initial & 0x1f;
    match major {
        0 => Ok(Cbor::Uint(parse_uint_arg(data, offset, info)?)),
        1 => {
            let value = parse_uint_arg(data, offset, info)?;
            let neg = i64::try_from(value)
                .ok()
                .and_then(|v| v.checked_add(1))
                .and_then(|v| v.checked_neg())
                .ok_or_else(|| AppError::validation("CBOR negative integer overflow"))?;
            Ok(Cbor::Neg(neg))
        }
        2 => {
            let len = parse_uint_arg(data, offset, info)? as usize;
            if len > MAX_WEBAUTHN_FIELD_BYTES || *offset + len > data.len() {
                return Err(AppError::validation("CBOR byte string exceeds bounds"));
            }
            let bytes = data[*offset..*offset + len].to_vec();
            *offset += len;
            Ok(Cbor::Bytes(bytes))
        }
        3 => {
            let len = parse_uint_arg(data, offset, info)? as usize;
            if len > MAX_WEBAUTHN_FIELD_BYTES || *offset + len > data.len() {
                return Err(AppError::validation("CBOR text string exceeds bounds"));
            }
            let text = std::str::from_utf8(&data[*offset..*offset + len])
                .map_err(|_| AppError::validation("CBOR text string is not UTF-8"))?
                .to_string();
            *offset += len;
            Ok(Cbor::Text(text))
        }
        4 => {
            let len = parse_uint_arg(data, offset, info)? as usize;
            if len > MAX_CBOR_ITEMS {
                return Err(AppError::validation("CBOR array exceeds limit"));
            }
            let mut values = Vec::with_capacity(len.min(64));
            for _ in 0..len {
                values.push(cbor_decode_at(data, offset, depth + 1, items)?);
            }
            Ok(Cbor::Array(values))
        }
        5 => {
            let len = parse_uint_arg(data, offset, info)? as usize;
            if len > MAX_CBOR_ITEMS {
                return Err(AppError::validation("CBOR map exceeds limit"));
            }
            let mut entries = Vec::with_capacity(len.min(64));
            for _ in 0..len {
                let key = cbor_decode_at(data, offset, depth + 1, items)?;
                let value = cbor_decode_at(data, offset, depth + 1, items)?;
                entries.push((key, value));
            }
            Ok(Cbor::Map(entries))
        }
        6 => Err(AppError::validation("CBOR tags are not supported")),
        7 => match info {
            20 => Ok(Cbor::Bool(false)),
            21 => Ok(Cbor::Bool(true)),
            22 | 23 => Ok(Cbor::Null),
            24 => {
                if *offset >= data.len() {
                    return Err(AppError::validation("truncated CBOR simple value"));
                }
                *offset += 1;
                Ok(Cbor::Other(info))
            }
            25 => {
                if *offset + 2 > data.len() {
                    return Err(AppError::validation("truncated CBOR float"));
                }
                *offset += 2;
                Ok(Cbor::Other(info))
            }
            26 => {
                if *offset + 4 > data.len() {
                    return Err(AppError::validation("truncated CBOR float"));
                }
                *offset += 4;
                Ok(Cbor::Other(info))
            }
            27 => {
                if *offset + 8 > data.len() {
                    return Err(AppError::validation("truncated CBOR float"));
                }
                *offset += 8;
                Ok(Cbor::Other(info))
            }
            _ => Err(AppError::validation("unsupported CBOR simple value")),
        },
        _ => Err(AppError::validation("unsupported CBOR major type")),
    }
}

fn verify_cose_signature(
    cose_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), AppError> {
    let key = cbor_decode(cose_key)?;
    let kty = key
        .map_get_int(1)
        .and_then(Cbor::as_int)
        .ok_or_else(|| AppError::validation("COSE key missing kty"))?;
    let alg = key
        .map_get_int(3)
        .and_then(Cbor::as_int)
        .ok_or_else(|| AppError::validation("COSE key missing alg"))?;
    match (kty, alg) {
        (2, -7) => {
            let x = key
                .map_get_int(-2)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("EC COSE key missing x"))?;
            let y = key
                .map_get_int(-3)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("EC COSE key missing y"))?;
            let crv = key.map_get_int(-1).and_then(Cbor::as_int);
            if crv != Some(1) || x.len() != 32 || y.len() != 32 {
                return Err(AppError::validation("unsupported EC COSE curve"));
            }
            let mut point = Vec::with_capacity(65);
            point.push(0x04);
            point.extend_from_slice(x);
            point.extend_from_slice(y);
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point.as_slice())
                .verify(message, signature)
                .map_err(|_| AppError::unauthenticated())?;
            Ok(())
        }
        (2, -35) => {
            let x = key
                .map_get_int(-2)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("EC COSE key missing x"))?;
            let y = key
                .map_get_int(-3)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("EC COSE key missing y"))?;
            if x.len() != 48 || y.len() != 48 {
                return Err(AppError::validation("unsupported P-384 key lengths"));
            }
            let mut point = Vec::with_capacity(97);
            point.push(0x04);
            point.extend_from_slice(x);
            point.extend_from_slice(y);
            UnparsedPublicKey::new(&ECDSA_P384_SHA384_ASN1, point.as_slice())
                .verify(message, signature)
                .map_err(|_| AppError::unauthenticated())?;
            Ok(())
        }
        (1, -8) => {
            let x = key
                .map_get_int(-2)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("OKP COSE key missing x"))?;
            if x.len() != 32 {
                return Err(AppError::validation("Ed25519 COSE key must be 32 bytes"));
            }
            UnparsedPublicKey::new(&ring::signature::ED25519, x)
                .verify(message, signature)
                .map_err(|_| AppError::unauthenticated())?;
            Ok(())
        }
        (3, -257 | -258 | -259) => {
            let n = key
                .map_get_int(-1)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("RSA COSE key missing modulus"))?;
            let e = key
                .map_get_int(-2)
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("RSA COSE key missing exponent"))?;
            if n.len() < 256 || n.len() > 512 || e.is_empty() || e.len() > 8 {
                return Err(AppError::validation("RSA COSE key sizes outside limits"));
            }
            let components = ring::signature::RsaPublicKeyComponents { n, e };
            let params = match alg {
                -257 => &RSA_PKCS1_2048_8192_SHA256,
                -258 => &RSA_PKCS1_2048_8192_SHA384,
                _ => &RSA_PKCS1_2048_8192_SHA512,
            };
            components
                .verify(params, message, signature)
                .map_err(|_| AppError::unauthenticated())?;
            Ok(())
        }
        _ => Err(AppError::validation(
            "unsupported WebAuthn COSE key type/algorithm",
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredPasskey {
    pub credential_id: Vec<u8>,
    pub public_key_cose: Vec<u8>,
    pub sign_count: u32,
    pub aaguid: [u8; 16],
    pub transports: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    typ: String,
    challenge: String,
    origin: String,
    #[serde(default, rename = "crossOrigin")]
    cross_origin: bool,
}

fn parse_client_data(
    client_data_b64: &str,
    expected_type: &str,
    expected_challenge: &str,
    expected_origin: &str,
) -> Result<Vec<u8>, AppError> {
    if client_data_b64.len() > 8192 {
        return Err(AppError::validation("WebAuthn clientData exceeds limit"));
    }
    let raw = b64url_decode(client_data_b64)?;
    let data: ClientData =
        serde_json::from_slice(&raw).map_err(|_| AppError::validation("invalid clientDataJSON"))?;
    if data.typ != expected_type {
        return Err(AppError::unauthenticated());
    }
    if !constant_time_eq(data.challenge.as_bytes(), expected_challenge.as_bytes()) {
        return Err(AppError::unauthenticated());
    }
    if data.origin.trim_end_matches('/') != expected_origin.trim_end_matches('/') {
        return Err(AppError::unauthenticated());
    }
    if data.cross_origin {
        return Err(AppError::unauthenticated());
    }
    Ok(raw)
}

/// Validate a WebAuthn registration response (`navigator.credentials.create`).
pub fn verify_registration(
    client_data_b64: &str,
    attestation_b64: &str,
    expected_challenge: &str,
    rp_id: &str,
    allowed_origin: &str,
) -> Result<RegisteredPasskey, AppError> {
    if attestation_b64.len() > MAX_WEBAUTHN_FIELD_BYTES * 2 {
        return Err(AppError::validation("WebAuthn attestation exceeds limit"));
    }
    let client_raw = parse_client_data(
        client_data_b64,
        "webauthn.create",
        expected_challenge,
        allowed_origin,
    )?;
    let att_bytes = b64url_decode(attestation_b64)?;
    let att = cbor_decode(&att_bytes)?;
    let fmt = att
        .map_get("fmt")
        .and_then(Cbor::as_text)
        .ok_or_else(|| AppError::validation("attestation missing fmt"))?;
    let auth_data = match &att {
        Cbor::Map(entries) => entries
            .iter()
            .find(|(k, _)| k.as_text() == Some("authData"))
            .and_then(|(_, v)| v.as_bytes())
            .ok_or_else(|| AppError::validation("attestation missing authData"))?,
        _ => return Err(AppError::validation("attestation is not a CBOR map")),
    };
    if auth_data.len() < 37 || auth_data.len() > MAX_WEBAUTHN_FIELD_BYTES {
        return Err(AppError::validation(
            "authenticator data has invalid length",
        ));
    }
    let rp_hash = sha256_bytes(rp_id.as_bytes());
    if !constant_time_eq(&auth_data[..32], &rp_hash) {
        return Err(AppError::unauthenticated());
    }
    let flags = auth_data[32];
    let user_present = flags & 0x01 != 0;
    let attested = flags & 0x40 != 0;
    if !user_present || !attested {
        return Err(AppError::unauthenticated());
    }
    let sign_count = u32::from_be_bytes(auth_data[33..37].try_into().unwrap());
    let mut aaguid = [0u8; 16];
    if auth_data.len() < 55 {
        return Err(AppError::validation("attested credential data truncated"));
    }
    aaguid.copy_from_slice(&auth_data[37..53]);
    let cred_len = u16::from_be_bytes([auth_data[53], auth_data[54]]) as usize;
    if cred_len == 0 || cred_len > 1023 || auth_data.len() < 55 + cred_len {
        return Err(AppError::validation(
            "credential id length is invalid or truncated",
        ));
    }
    let credential_id = auth_data[55..55 + cred_len].to_vec();
    let mut offset = 55 + cred_len;
    let mut items = 0usize;
    let cose = cbor_decode_at(auth_data, &mut offset, 0, &mut items)?;
    let public_key_cose = encode_cbor(&cose);

    match fmt {
        "none" => {}
        "packed" => {
            let att_stmt = att
                .map_get("attStmt")
                .ok_or_else(|| AppError::validation("packed attestation missing attStmt"))?;
            if att_stmt.map_get("x5c").is_some() {
                return Err(AppError::validation(
                    "packed attestation x5c chains are not enabled; use none/self-attestation",
                ));
            }
            let alg = att_stmt
                .map_get("alg")
                .and_then(Cbor::as_int)
                .ok_or_else(|| AppError::validation("packed attestation missing alg"))?;
            let sig = att_stmt
                .map_get("sig")
                .and_then(Cbor::as_bytes)
                .ok_or_else(|| AppError::validation("packed attestation missing sig"))?;
            let mut signed = auth_data.to_vec();
            signed.extend_from_slice(&Sha256::digest(&client_raw));
            // The signature algorithm must agree with the credential key's alg.
            verify_cose_signature(&public_key_cose, &signed, sig)?;
            let cose_alg = cose
                .map_get_int(3)
                .and_then(Cbor::as_int)
                .ok_or_else(|| AppError::validation("COSE key missing alg"))?;
            if cose_alg != alg {
                return Err(AppError::validation(
                    "packed attestation alg does not match credential key",
                ));
            }
        }
        _ => {
            return Err(AppError::validation(format!(
                "unsupported WebAuthn attestation format {fmt}"
            )))
        }
    }

    Ok(RegisteredPasskey {
        credential_id,
        public_key_cose,
        sign_count,
        aaguid,
        transports: Vec::new(),
    })
}

/// Validate a WebAuthn assertion (`navigator.credentials.get`).
pub fn verify_assertion(
    client_data_b64: &str,
    authenticator_data_b64: &str,
    signature_b64: &str,
    expected_challenge: &str,
    rp_id: &str,
    allowed_origin: &str,
    stored_public_key_cose: &[u8],
    stored_sign_count: u32,
) -> Result<u32, AppError> {
    let client_raw = parse_client_data(
        client_data_b64,
        "webauthn.get",
        expected_challenge,
        allowed_origin,
    )?;
    let auth_data = b64url_decode(authenticator_data_b64)?;
    if auth_data.len() < 37 || auth_data.len() > MAX_WEBAUTHN_FIELD_BYTES {
        return Err(AppError::validation(
            "authenticator data has invalid length",
        ));
    }
    if !constant_time_eq(&auth_data[..32], &sha256_bytes(rp_id.as_bytes())) {
        return Err(AppError::unauthenticated());
    }
    let flags = auth_data[32];
    if flags & 0x01 == 0 {
        return Err(AppError::unauthenticated());
    }
    let sign_count = u32::from_be_bytes(auth_data[33..37].try_into().unwrap());
    if stored_sign_count != 0 && sign_count <= stored_sign_count {
        return Err(AppError::unauthenticated());
    }
    let signature = b64url_decode(signature_b64)?;
    let mut signed = auth_data.clone();
    signed.extend_from_slice(&Sha256::digest(&client_raw));
    verify_cose_signature(stored_public_key_cose, &signed, &signature)?;
    Ok(sign_count)
}

fn encode_cbor(value: &Cbor) -> Vec<u8> {
    let mut out = Vec::new();
    encode_cbor_into(value, &mut out);
    out
}

fn encode_uint(header: u8, value: u64, out: &mut Vec<u8>) {
    if value < 24 {
        out.push((header << 5) | value as u8);
    } else if value <= u8::MAX as u64 {
        out.push((header << 5) | 24);
        out.push(value as u8);
    } else if value <= u16::MAX as u64 {
        out.push((header << 5) | 25);
        out.extend_from_slice(&(value as u16).to_be_bytes());
    } else if value <= u32::MAX as u64 {
        out.push((header << 5) | 26);
        out.extend_from_slice(&(value as u32).to_be_bytes());
    } else {
        out.push((header << 5) | 27);
        out.extend_from_slice(&value.to_be_bytes());
    }
}

fn encode_cbor_into(value: &Cbor, out: &mut Vec<u8>) {
    match value {
        Cbor::Uint(v) => encode_uint(0, *v, out),
        Cbor::Neg(v) => encode_uint(1, (-1 - *v) as u64, out),
        Cbor::Bytes(bytes) => {
            encode_uint(2, bytes.len() as u64, out);
            out.extend_from_slice(bytes);
        }
        Cbor::Text(text) => {
            encode_uint(3, text.len() as u64, out);
            out.extend_from_slice(text.as_bytes());
        }
        Cbor::Array(items) => {
            encode_uint(4, items.len() as u64, out);
            for item in items {
                encode_cbor_into(item, out);
            }
        }
        Cbor::Map(entries) => {
            encode_uint(5, entries.len() as u64, out);
            for (k, v) in entries {
                encode_cbor_into(k, out);
                encode_cbor_into(v, out);
            }
        }
        Cbor::Bool(v) => out.push(if *v { 0xf5 } else { 0xf4 }),
        Cbor::Null => out.push(0xf6),
        Cbor::Other(info) => out.push(0xe0 | (*info & 0x1f)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totp_rfc6238_vector() {
        let secret = base32_encode(b"12345678901234567890");
        assert_eq!(totp_code(&secret, 59, 8).unwrap(), "94287082");
        assert_eq!(totp_code(&secret, 1111111109, 8).unwrap(), "07081804");
        assert!(!verify_totp_at(&secret, "94287082", 59, 0).unwrap());
        assert!(verify_totp_at(&secret, "287082", 59, 0).unwrap());
        assert!(!verify_totp_at(&secret, "287083", 59, 0).unwrap());
    }

    #[test]
    fn base32_round_trip() {
        for len in [0usize, 1, 5, 10, 20] {
            let bytes = random_bytes(len);
            let encoded = base32_encode(&bytes);
            assert_eq!(base32_decode(&encoded).unwrap(), bytes);
        }
        assert!(base32_decode("!!!!").is_err());
    }

    #[test]
    fn recovery_codes_single_use() {
        let (codes, mut hashes) = generate_recovery_codes(3);
        assert_eq!(codes.len(), 3);
        assert_eq!(hashes.len(), 3);
        assert!(consume_recovery_code(&mut hashes, &codes[1].to_lowercase()));
        assert_eq!(hashes.len(), 2);
        assert!(!consume_recovery_code(&mut hashes, &codes[1]));
        assert!(consume_recovery_code(&mut hashes, &codes[0]));
    }

    #[test]
    fn sealed_secret_round_trip_and_tamper() {
        let key = [7u8; 32];
        let envelope = seal_secret(&key, "JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!(open_secret(&key, &envelope).unwrap(), "JBSWY3DPEHPK3PXP");
        let serialized = serialize_sealed(&envelope);
        let restored = deserialize_sealed(&serialized).unwrap();
        assert_eq!(open_secret(&key, &restored).unwrap(), "JBSWY3DPEHPK3PXP");
        let mut tampered = serialized;
        tampered["ciphertext"] = serde_json::json!(b64url(&[0u8; 4]));
        let bad = deserialize_sealed(&tampered).unwrap();
        assert!(open_secret(&key, &bad).is_err());
    }

    #[test]
    fn malformed_cbor_is_rejected() {
        assert!(cbor_decode(&[0x9f]).is_err()); // indefinite array rejected
        assert!(cbor_decode(&[0x5b, 0xff]).is_err()); // huge length rejected
        assert!(cbor_decode(&[0xa1, 0x01]).is_err()); // missing map value
        let map = cbor_decode(&[0xa1, 0x01, 0x02]).unwrap();
        assert_eq!(map.map_get_int(1), Some(&Cbor::Uint(2)));
    }
}
