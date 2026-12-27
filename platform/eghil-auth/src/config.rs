//! Runtime configuration for the native EGHIL authentication subsystem.

use sha2::{Digest, Sha256};

/// Runtime settings for `eghil-auth`. Every value has a safe production default;
/// a host overrides issuer/RP/key material at boot.
#[derive(Clone)]
pub struct AuthConfig {
    /// Issuer used in issued JWTs and OIDC discovery (`https://auth.example.com`).
    pub issuer: String,
    /// Public base URL advertised by OIDC discovery, without a trailing slash.
    pub base_url: String,
    /// WebAuthn relying-party id (effective domain).
    pub rp_id: String,
    /// WebAuthn expected origin (`https://app.example.com`).
    pub rp_origin: String,
    /// Human-facing relying-party name.
    pub rp_name: String,
    /// Access-token / session JWT lifetime.
    pub access_ttl_secs: i64,
    /// Refresh-token lifetime (rotated on every use).
    pub refresh_ttl_secs: i64,
    /// Lifetime of a pending MFA ticket after password check.
    pub mfa_ticket_ttl_secs: i64,
    /// Lifetime of one-time challenges (OTP, OIDC state, WebAuthn, magic link).
    pub challenge_ttl_secs: i64,
    /// Minimum password length enforced by registration, change and reset.
    pub password_min_length: usize,
    pub password_require_letters: bool,
    pub password_require_numbers: bool,
    pub password_require_symbols: bool,
    pub password_require_mixed_case: bool,
    /// Failed password attempts before the account identifier is locked.
    pub max_failed_logins: u32,
    /// Lockout window after too many failed attempts.
    pub lockout_secs: i64,
    /// Whether public self-service registration is open.
    pub registration_open: bool,
    /// Whether passwordless/lazy registration may create a tenant principal on OTP login.
    pub lazy_registration: bool,
    /// Require a verified email before password login issues tokens.
    pub require_email_verification: bool,
    /// Test-only switch: include OTP/magic-link codes in API responses and
    /// outbound message bodies. Must remain false outside dev/test.
    pub expose_test_codes: bool,
    /// Key used to encrypt MFA secrets/SSO client secrets at rest.
    pub sealing_key: [u8; 32],
}

impl std::fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthConfig")
            .field("issuer", &self.issuer)
            .field("base_url", &self.base_url)
            .field("rp_id", &self.rp_id)
            .field("rp_origin", &self.rp_origin)
            .field("registration_open", &self.registration_open)
            .field("sealing_key", &"<redacted>")
            .finish()
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        let digest = Sha256::digest(b"eghil-auth-default-dev-sealing-key");
        let mut sealing_key = [0u8; 32];
        sealing_key.copy_from_slice(&digest);
        Self {
            issuer: "http://localhost:8180".into(),
            base_url: "http://localhost:8180".into(),
            rp_id: "localhost".into(),
            rp_origin: "http://localhost:8180".into(),
            rp_name: "Eghil Auth".into(),
            access_ttl_secs: 900,
            refresh_ttl_secs: 30 * 24 * 3600,
            mfa_ticket_ttl_secs: 300,
            challenge_ttl_secs: 300,
            password_min_length: 12,
            password_require_letters: true,
            password_require_numbers: true,
            password_require_symbols: true,
            password_require_mixed_case: true,
            max_failed_logins: 5,
            lockout_secs: 30 * 60,
            registration_open: true,
            lazy_registration: false,
            require_email_verification: false,
            expose_test_codes: false,
            sealing_key,
        }
    }
}

impl AuthConfig {
    pub fn validate(&self) -> Result<(), eghil_foundation::AppError> {
        for (name, value) in [
            ("issuer", &self.issuer),
            ("base_url", &self.base_url),
            ("rp_id", &self.rp_id),
            ("rp_origin", &self.rp_origin),
            ("rp_name", &self.rp_name),
        ] {
            if value.trim().is_empty() || value.len() > 512 || value.chars().any(char::is_control) {
                return Err(eghil_foundation::AppError::validation(format!(
                    "auth.{name} is empty, too long, or contains control characters"
                )));
            }
        }
        if self.access_ttl_secs <= 0 || self.access_ttl_secs > 86_400 {
            return Err(eghil_foundation::AppError::validation(
                "auth.access_ttl_secs must be between 1 second and 24 hours",
            ));
        }
        if self.refresh_ttl_secs <= self.access_ttl_secs || self.refresh_ttl_secs > 366 * 86_400 {
            return Err(eghil_foundation::AppError::validation(
                "auth.refresh_ttl_secs is outside the supported range",
            ));
        }
        if self.challenge_ttl_secs <= 0
            || self.challenge_ttl_secs > 86_400
            || self.mfa_ticket_ttl_secs <= 0
            || self.mfa_ticket_ttl_secs > 86_400
        {
            return Err(eghil_foundation::AppError::validation(
                "auth challenge/ticket TTL is outside the supported range",
            ));
        }
        if self.password_min_length < 8 || self.password_min_length > 256 {
            return Err(eghil_foundation::AppError::validation(
                "auth.password_min_length must be between 8 and 256",
            ));
        }
        if self.max_failed_logins == 0 || self.max_failed_logins > 100 {
            return Err(eghil_foundation::AppError::validation(
                "auth.max_failed_logins must be between 1 and 100",
            ));
        }
        if self.lockout_secs <= 0 || self.lockout_secs > 86_400 {
            return Err(eghil_foundation::AppError::validation(
                "auth.lockout_secs must be between 1 second and 24 hours",
            ));
        }
        Ok(())
    }

    /// Derive the sealing key from a host application key (base64/64-hex key
    /// material, matching `eghil key:generate`).
    pub fn sealing_key_from_app_key(app_key: &str) -> Option<[u8; 32]> {
        use base64::Engine;
        let trimmed = app_key.trim();
        if let Some(rest) = trimmed.strip_prefix("base64:") {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(rest)
                .ok()?;
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Some(key);
            }
        }
        if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            let mut key = [0u8; 32];
            for (i, chunk) in trimmed.as_bytes().chunks(2).enumerate() {
                key[i] = u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
            }
            return Some(key);
        }
        let digest = Sha256::digest(trimmed.as_bytes());
        if trimmed.is_empty() {
            None
        } else {
            let mut key = [0u8; 32];
            key.copy_from_slice(&digest);
            Some(key)
        }
    }
}
