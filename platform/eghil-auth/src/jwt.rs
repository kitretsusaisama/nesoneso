//! Asymmetric JWT issuing/verification (ES256, RFC 7515/7518) with a bounded
//! key ring and JWKS publication. Implemented on the already-reviewed `ring`
//! crate so no second JOSE stack enters the workspace.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use base64::Engine;
use eghil_foundation::AppError;
use ring::rand::SystemRandom;
use ring::signature::{
    EcdsaKeyPair, KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED,
    ECDSA_P256_SHA256_FIXED_SIGNING,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::OffsetDateTime;

const MAX_JWT_BYTES: usize = 16 * 1024;
const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JwtAudience {
    One(String),
    Many(Vec<String>),
}

impl JwtAudience {
    pub fn contains(&self, expected: &str) -> bool {
        match self {
            Self::One(value) => value == expected,
            Self::Many(values) => values.iter().any(|value| value == expected),
        }
    }

    pub fn one(value: impl Into<String>) -> Self {
        Self::One(value.into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub iss: String,
    pub sub: String,
    pub aud: JwtAudience,
    pub exp: i64,
    pub iat: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nbf: Option<i64>,
    pub jti: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub azp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amr: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_verified: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_use: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl JwtClaims {
    pub fn base(
        issuer: impl Into<String>,
        subject: impl Into<String>,
        audience: impl Into<String>,
        token_use: &str,
        ttl_secs: i64,
        now: i64,
    ) -> Self {
        Self {
            iss: issuer.into(),
            sub: subject.into(),
            aud: JwtAudience::One(audience.into()),
            exp: now + ttl_secs,
            iat: now,
            nbf: None,
            jti: uuid::Uuid::now_v7().to_string(),
            tenant: None,
            scope: None,
            sid: None,
            nonce: None,
            azp: None,
            at_hash: None,
            auth_time: None,
            amr: None,
            email: None,
            email_verified: None,
            name: None,
            preferred_username: None,
            token_use: Some(token_use.to_string()),
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Clone)]
struct KeyEntry {
    key_pair: Arc<EcdsaKeyPair>,
    public_point: Vec<u8>,
}

/// ES256 signer/verifier. The active key signs new tokens; previous keys stay
/// in the ring during a bounded rotation window. All tokens carry `kid`.
#[derive(Clone)]
pub struct JwtEngine {
    keys: BTreeMap<String, KeyEntry>,
    active_kid: String,
    expected_issuer: Option<String>,
    clock_skew_seconds: i64,
}

impl JwtEngine {
    /// Generate a fresh in-process key. Useful for tests and dev boots; a
    /// production host should load persistent PKCS#8 key material.
    pub fn generate(issuer: impl Into<String>) -> Result<Self, AppError> {
        let (kid, pkcs8) = generate_pkcs8("auth-1")?;
        let issuer = issuer.into();
        Self::new(issuer, kid.clone(), vec![(kid, pkcs8)])
    }

    pub fn new(
        issuer: impl Into<String>,
        active_kid: impl Into<String>,
        key_material: Vec<(String, Vec<u8>)>,
    ) -> Result<Self, AppError> {
        let active_kid = active_kid.into();
        let expected_issuer = issuer.into();
        if expected_issuer.trim().is_empty() || expected_issuer.len() > 512 {
            return Err(AppError::validation("JWT issuer is invalid"));
        }
        if key_material.is_empty() || key_material.len() > 16 {
            return Err(AppError::validation(
                "JWT key ring must contain between 1 and 16 keys",
            ));
        }
        let rng = SystemRandom::new();
        let mut keys = BTreeMap::new();
        for (kid, pkcs8) in key_material {
            if kid.is_empty()
                || kid.len() > 64
                || !kid
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return Err(AppError::validation("JWT key id is invalid"));
            }
            let key_pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &pkcs8, &rng)
                .map_err(|_| AppError::validation("JWT key is not valid PKCS#8 P-256 material"))?;
            let public_point = key_pair.public_key().as_ref().to_vec();
            if public_point.len() != 65 || public_point[0] != 0x04 {
                return Err(AppError::validation(
                    "JWT public key is not an uncompressed P-256 point",
                ));
            }
            if keys
                .insert(
                    kid,
                    KeyEntry {
                        key_pair: Arc::new(key_pair),
                        public_point,
                    },
                )
                .is_some()
            {
                return Err(AppError::validation("duplicate JWT key id"));
            }
        }
        if !keys.contains_key(&active_kid) {
            return Err(AppError::validation(
                "active JWT key id is absent from the key ring",
            ));
        }
        Ok(Self {
            keys,
            active_kid,
            expected_issuer: Some(expected_issuer),
            clock_skew_seconds: 30,
        })
    }

    pub fn with_clock_skew(mut self, seconds: i64) -> Result<Self, AppError> {
        if !(0..=300).contains(&seconds) {
            return Err(AppError::validation(
                "JWT clock skew must be between 0 and 300 seconds",
            ));
        }
        self.clock_skew_seconds = seconds;
        Ok(self)
    }

    pub fn active_kid(&self) -> &str {
        &self.active_kid
    }

    pub fn issuer(&self) -> &str {
        self.expected_issuer.as_deref().unwrap_or("")
    }

    pub fn rotate_to(&mut self, kid: impl Into<String>, pkcs8: Vec<u8>) -> Result<(), AppError> {
        let kid = kid.into();
        if kid.is_empty()
            || kid.len() > 64
            || !kid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(AppError::validation("JWT key id is invalid"));
        }
        let rng = SystemRandom::new();
        let key_pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &pkcs8, &rng)
            .map_err(|_| AppError::validation("JWT key is not valid PKCS#8 P-256 material"))?;
        let public_point = key_pair.public_key().as_ref().to_vec();
        if public_point.len() != 65 || public_point[0] != 0x04 {
            return Err(AppError::validation(
                "JWT public key is not an uncompressed P-256 point",
            ));
        }
        if self.keys.len() >= 16 && !self.keys.contains_key(&kid) {
            return Err(AppError::validation("JWT key ring is full"));
        }
        self.keys.insert(
            kid.clone(),
            KeyEntry {
                public_point,
                key_pair: Arc::new(key_pair),
            },
        );
        self.active_kid = kid;
        Ok(())
    }

    pub fn sign(&self, claims: &JwtClaims) -> Result<String, AppError> {
        let header = json!({
            "alg": "ES256",
            "typ": "JWT",
            "kid": self.active_kid,
        });
        let header_b64 = B64.encode(
            serde_json::to_vec(&header)
                .map_err(|_| AppError::internal("JWT header serialization failed"))?,
        );
        let payload_b64 = B64.encode(
            serde_json::to_vec(claims)
                .map_err(|_| AppError::internal("JWT claims serialization failed"))?,
        );
        let signing_input = format!("{header_b64}.{payload_b64}");
        let entry = self
            .keys
            .get(&self.active_kid)
            .ok_or_else(|| AppError::internal("active JWT key missing"))?;
        let rng = SystemRandom::new();
        let signature = entry
            .key_pair
            .sign(&rng, signing_input.as_bytes())
            .map_err(|_| AppError::internal("JWT signing failed"))?;
        Ok(format!("{signing_input}.{}", B64.encode(signature)))
    }

    /// Verify a compact ES256 JWS and validate standard claims. When
    /// `expected_audience` is None, any non-empty audience is accepted.
    pub fn verify(
        &self,
        token: &str,
        expected_audience: Option<&str>,
    ) -> Result<JwtClaims, AppError> {
        if token.is_empty() || token.len() > MAX_JWT_BYTES {
            return Err(AppError::unauthenticated());
        }
        let mut parts = token.split('.');
        let header_b64 = parts.next().ok_or_else(AppError::unauthenticated)?;
        let payload_b64 = parts.next().ok_or_else(AppError::unauthenticated)?;
        let sig_b64 = parts.next().ok_or_else(AppError::unauthenticated)?;
        if parts.next().is_some()
            || header_b64.is_empty()
            || payload_b64.is_empty()
            || sig_b64.is_empty()
        {
            return Err(AppError::unauthenticated());
        }
        let header_bytes = B64
            .decode(header_b64)
            .map_err(|_| AppError::unauthenticated())?;
        let header: Value =
            serde_json::from_slice(&header_bytes).map_err(|_| AppError::unauthenticated())?;
        if header.get("alg").and_then(Value::as_str) != Some("ES256")
            || header
                .get("typ")
                .and_then(Value::as_str)
                .is_some_and(|typ| !typ.eq_ignore_ascii_case("JWT"))
            || header.get("crit").is_some()
            || header.get("b64").and_then(Value::as_bool) == Some(false)
        {
            return Err(AppError::unauthenticated());
        }
        let kid = header
            .get("kid")
            .and_then(Value::as_str)
            .ok_or_else(AppError::unauthenticated)?;
        let entry = self.keys.get(kid).ok_or_else(AppError::unauthenticated)?;
        let signature = B64
            .decode(sig_b64)
            .map_err(|_| AppError::unauthenticated())?;
        if signature.len() != 64 {
            return Err(AppError::unauthenticated());
        }
        let signing_input = format!("{header_b64}.{payload_b64}");
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, entry.public_point.as_slice())
            .verify(signing_input.as_bytes(), &signature)
            .map_err(|_| AppError::unauthenticated())?;
        let payload_bytes = B64
            .decode(payload_b64)
            .map_err(|_| AppError::unauthenticated())?;
        let claims: JwtClaims =
            serde_json::from_slice(&payload_bytes).map_err(|_| AppError::unauthenticated())?;
        self.validate_claims(&claims, expected_audience)?;
        Ok(claims)
    }

    /// Verify claims only for a token verified by a relying-party JWKS verifier.
    pub fn validate_claims(
        &self,
        claims: &JwtClaims,
        expected_audience: Option<&str>,
    ) -> Result<(), AppError> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let skew = self.clock_skew_seconds;
        if claims.sub.is_empty()
            || claims.sub.len() > 255
            || claims.sub.chars().any(char::is_control)
            || claims.jti.is_empty()
            || claims.jti.len() > 128
            || claims.jti.chars().any(char::is_control)
            || claims.iss.trim().is_empty()
            || claims.iss.len() > 512
            || claims.iss.chars().any(char::is_control)
        {
            return Err(AppError::unauthenticated());
        }
        if let Some(expected) = &self.expected_issuer {
            if &claims.iss != expected {
                return Err(AppError::unauthenticated());
            }
        }
        if let Some(expected) = expected_audience {
            if !claims.aud.contains(expected) {
                return Err(AppError::unauthenticated());
            }
        } else {
            let valid = match &claims.aud {
                JwtAudience::One(v) => !v.is_empty() && v.len() <= 256,
                JwtAudience::Many(v) => {
                    !v.is_empty()
                        && v.len() <= 16
                        && v.iter().all(|x| !x.is_empty() && x.len() <= 256)
                }
            };
            if !valid {
                return Err(AppError::unauthenticated());
            }
        }
        if claims.exp <= now - skew {
            return Err(AppError::unauthenticated());
        }
        if claims.iat > now + skew {
            return Err(AppError::unauthenticated());
        }
        if claims.exp <= claims.iat {
            return Err(AppError::unauthenticated());
        }
        if let Some(nbf) = claims.nbf {
            if nbf > now + skew {
                return Err(AppError::unauthenticated());
            }
        }
        Ok(())
    }

    /// Public JWKS document for this key ring.
    pub fn jwks(&self) -> Value {
        let keys: Vec<Value> = self
            .keys
            .iter()
            .map(|(kid, entry)| {
                let point = &entry.public_point;
                json!({
                    "kty": "EC",
                    "crv": "P-256",
                    "use": "sig",
                    "alg": "ES256",
                    "kid": kid,
                    "x": B64.encode(&point[1..33]),
                    "y": B64.encode(&point[33..65]),
                })
            })
            .collect();
        json!({ "keys": keys })
    }
}

/// Generate a P-256 PKCS#8 key pair. Returns `(kid_suggestion, pkcs8_der)`.
pub(crate) fn generate_rotation_pkcs8() -> Result<Vec<u8>, AppError> {
    let rng = SystemRandom::new();
    let doc = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
        .map_err(|_| AppError::internal("JWT key generation failed"))?;
    Ok(doc.as_ref().to_vec())
}

fn generate_pkcs8(kid_hint: &str) -> Result<(String, Vec<u8>), AppError> {
    let rng = SystemRandom::new();
    let doc = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
        .map_err(|_| AppError::internal("JWT key generation failed"))?;
    Ok((kid_hint.to_string(), doc.as_ref().to_vec()))
}

pub fn b64url_encode(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub fn b64url_decode(value: &str) -> Result<Vec<u8>, AppError> {
    B64.decode(value)
        .map_err(|_| AppError::validation("invalid base64url value"))
}

pub fn sha256_base64url(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    B64.encode(Sha256::digest(bytes))
}

pub fn audience_set(claims: &JwtClaims) -> BTreeSet<String> {
    match &claims.aud {
        JwtAudience::One(v) => [v.clone()].into_iter().collect(),
        JwtAudience::Many(v) => v.iter().cloned().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_verify_round_trip_and_jwks() {
        let engine = JwtEngine::generate("https://auth.example.test").unwrap();
        assert_eq!(engine.active_kid(), "auth-1");
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let claims = JwtClaims::base(
            "https://auth.example.test",
            "user-1",
            "client-1",
            "access",
            600,
            now,
        );
        let token = engine.sign(&claims).unwrap();
        let verified = engine.verify(&token, Some("client-1")).unwrap();
        assert_eq!(verified.sub, "user-1");
        assert_eq!(verified.iss, "https://auth.example.test");
        assert!(engine.verify(&token, Some("other-client")).is_err());

        let jwks = engine.jwks();
        let key = &jwks["keys"][0];
        assert_eq!(key["alg"], "ES256");
        assert_eq!(key["kty"], "EC");
        assert_eq!(key["crv"], "P-256");
        assert_eq!(key["kid"], "auth-1");
    }

    #[test]
    fn tamper_alg_and_expiry_rejected() {
        let engine = JwtEngine::generate("https://auth.example.test").unwrap();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let mut claims = JwtClaims::base(
            "https://auth.example.test",
            "user-1",
            "client-1",
            "access",
            600,
            now,
        );
        let token = engine.sign(&claims).unwrap();
        let mut parts = token.split('.');
        let header = parts.next().unwrap();
        let payload = parts.next().unwrap();
        let sig = parts.next().unwrap();
        let tampered = format!("{header}.{payload}x.{sig}");
        assert!(engine.verify(&tampered, None).is_err());

        claims.exp = now - 3600;
        let expired = engine.sign(&claims).unwrap();
        assert!(engine.verify(&expired, None).is_err());
    }

    #[test]
    fn rotated_key_signs_new_and_old_verifies() {
        let mut engine = JwtEngine::generate("https://auth.example.test").unwrap();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let claims = JwtClaims::base(
            "https://auth.example.test",
            "user-1",
            "client-1",
            "access",
            600,
            now,
        );
        let old_token = engine.sign(&claims).unwrap();
        let (kid, pkcs8) = generate_pkcs8("auth-2").unwrap();
        engine.rotate_to(kid, pkcs8).unwrap();
        let new_token = engine.sign(&claims).unwrap();
        assert_ne!(old_token, new_token);
        assert!(engine.verify(&old_token, None).is_ok());
        assert!(engine.verify(&new_token, None).is_ok());
        assert_eq!(engine.jwks()["keys"].as_array().unwrap().len(), 2);
    }
}
