//! Password policy: complexity rules, breach/common-password denial, personal
//! information checks, strength meter, rotation/history and tenant overrides.
//!
//! Rules from the source package's `PasswordPolicyRules` are implemented
//! natively and enforced on registration, password change and password reset.

use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::OffsetDateTime;

use crate::config::AuthConfig;
use crate::service::{AuthService, KIND_PASSWORD_HISTORY, KIND_TENANT_PASSWORD_POLICY};
use crate::store::AuthRecord;

pub const KIND_PASSWORD_HISTORY_ALIAS: &str = KIND_PASSWORD_HISTORY;

/// Common passwords rejected when `disallow_common_passwords` is on. Compared
/// case-insensitively against the alphanumeric skeleton of the password.
const COMMON_PASSWORDS: &[&str] = &[
    "123456",
    "123456789",
    "12345678",
    "password",
    "qwerty",
    "1234567",
    "111111",
    "123123",
    "abc123",
    "1234567890",
    "password1",
    "iloveyou",
    "000000",
    "qwerty123",
    "zaq12wsx",
    "dragon",
    "sunshine",
    "princess",
    "letmein",
    "654321",
    "monkey",
    "football",
    "welcome",
    "admin",
    "login",
    "passw0rd",
    "master",
    "hello",
    "freedom",
    "whatever",
    "qazwsx",
    "trustno1",
    "starwars",
    "changeme",
    "secret",
    "default",
    "root",
    "toor",
    "test123",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PasswordPolicy {
    pub min_length: usize,
    pub max_length: usize,
    pub require_uppercase: bool,
    pub require_lowercase: bool,
    pub require_numbers: bool,
    pub require_special: bool,
    pub min_special_chars: usize,
    pub min_character_classes: usize,
    pub disallow_common_passwords: bool,
    pub disallow_personal_info: bool,
    pub disallow_repeated_chars: bool,
    pub disallow_sequential_chars: bool,
    pub max_age_days: Option<i64>,
    pub history_count: usize,
    pub min_age_hours: i64,
    pub lockout_threshold: u32,
    pub lockout_duration_minutes: u32,
    pub require_mfa_for_privileged: bool,
    pub strength_meter: bool,
    pub custom_dictionary: Vec<String>,
}

impl Default for PasswordPolicy {
    fn default() -> Self {
        Self {
            min_length: 12,
            max_length: 128,
            require_uppercase: true,
            require_lowercase: true,
            require_numbers: true,
            require_special: true,
            min_special_chars: 1,
            min_character_classes: 4,
            disallow_common_passwords: true,
            disallow_personal_info: true,
            disallow_repeated_chars: true,
            disallow_sequential_chars: true,
            max_age_days: None,
            history_count: 5,
            min_age_hours: 0,
            lockout_threshold: 5,
            lockout_duration_minutes: 30,
            require_mfa_for_privileged: false,
            strength_meter: true,
            custom_dictionary: Vec::new(),
        }
    }
}

impl PasswordPolicy {
    pub fn from_config(config: &AuthConfig) -> Self {
        Self {
            min_length: config.password_min_length,
            max_length: 128,
            require_uppercase: config.password_require_mixed_case,
            require_lowercase: config.password_require_mixed_case,
            require_numbers: config.password_require_numbers,
            require_special: config.password_require_symbols,
            min_special_chars: if config.password_require_symbols {
                1
            } else {
                0
            },
            min_character_classes: usize::from(config.password_require_letters)
                + usize::from(config.password_require_numbers)
                + usize::from(config.password_require_symbols)
                + usize::from(config.password_require_mixed_case),
            lockout_threshold: config.max_failed_logins,
            lockout_duration_minutes: (config.lockout_secs / 60).max(1) as u32,
            ..Self::default()
        }
    }

    /// Named policy templates mirroring the source credential presets.
    pub fn preset(name: &str) -> Option<Self> {
        match name {
            "basic" => Some(Self {
                min_length: 8,
                disallow_common_passwords: true,
                disallow_personal_info: false,
                disallow_repeated_chars: false,
                disallow_sequential_chars: false,
                history_count: 3,
                lockout_threshold: 5,
                lockout_duration_minutes: 15,
                strength_meter: true,
                ..Self::default()
            }),
            "enterprise" => Some(Self::default()),
            "high_security" => Some(Self {
                min_length: 16,
                max_length: 128,
                min_special_chars: 2,
                min_character_classes: 4,
                disallow_common_passwords: true,
                disallow_personal_info: true,
                disallow_repeated_chars: true,
                disallow_sequential_chars: true,
                max_age_days: Some(60),
                history_count: 12,
                min_age_hours: 24,
                lockout_threshold: 3,
                lockout_duration_minutes: 30,
                require_mfa_for_privileged: true,
                strength_meter: true,
                ..Self::default()
            }),
            "compliance" => Some(Self {
                min_length: 14,
                min_special_chars: 1,
                max_age_days: Some(90),
                history_count: 10,
                min_age_hours: 1,
                lockout_threshold: 5,
                lockout_duration_minutes: 30,
                require_mfa_for_privileged: true,
                strength_meter: true,
                ..Self::default()
            }),
            _ => None,
        }
    }

    pub fn all_presets() -> Value {
        json!({
            "basic": Self::preset("basic"),
            "enterprise": Self::preset("enterprise"),
            "high_security": Self::preset("high_security"),
            "compliance": Self::preset("compliance"),
        })
    }

    pub fn validate_settings(&self) -> Result<(), AppError> {
        if self.min_length < 8
            || self.min_length > 256
            || self.max_length < self.min_length
            || self.max_length > 512
        {
            return Err(AppError::validation(
                "password policy length bounds are invalid (min 8..256, max >= min)",
            ));
        }
        if self.min_special_chars > self.max_length || self.min_special_chars > 16 {
            return Err(AppError::validation(
                "password policy min_special_chars is out of range",
            ));
        }
        if self.min_character_classes > 4 {
            return Err(AppError::validation(
                "password policy min_character_classes must be <= 4",
            ));
        }
        if self.history_count > 100 || !(0..=24).contains(&self.min_age_hours) {
            return Err(AppError::validation(
                "password policy history/min age is out of range",
            ));
        }
        if self
            .max_age_days
            .is_some_and(|days| !(1..=7300).contains(&days))
        {
            return Err(AppError::validation(
                "password policy max_age_days must be between 1 and 7300",
            ));
        }
        if self.lockout_threshold == 0
            || self.lockout_threshold > 100
            || self.lockout_duration_minutes == 0
            || self.lockout_duration_minutes > 1440
        {
            return Err(AppError::validation(
                "password policy lockout settings are out of range",
            ));
        }
        if self.custom_dictionary.len() > 1000
            || self.custom_dictionary.iter().any(|word| {
                word.is_empty() || word.len() > 128 || word.chars().any(char::is_control)
            })
        {
            return Err(AppError::validation(
                "password policy custom_dictionary entries are invalid",
            ));
        }
        Ok(())
    }

    fn classes(password: &str) -> usize {
        [
            password.chars().any(|c| c.is_uppercase()),
            password.chars().any(|c| c.is_lowercase()),
            password.chars().any(|c| c.is_ascii_digit()),
            password.chars().any(|c| !c.is_alphanumeric()),
        ]
        .into_iter()
        .filter(|present| *present)
        .count()
    }

    fn skeleton(password: &str) -> String {
        password
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    }

    fn contains_sequential(password: &str) -> bool {
        let chars: Vec<char> = password.chars().flat_map(char::to_lowercase).collect();
        if chars.len() < 3 {
            return false;
        }
        for window in chars.windows(3) {
            let a = window[0] as i32;
            let b = window[1] as i32;
            let c = window[2] as i32;
            if (b - a == 1 && c - b == 1) || (b - a == -1 && c - b == -1) {
                // Only alphanumeric runs count; punctuation adjacency is noise.
                if window.iter().all(|ch| ch.is_ascii_alphanumeric()) {
                    return true;
                }
            }
        }
        // Keyboard rows are also weak sequences.
        let lower = password.to_ascii_lowercase();
        ["qwerty", "asdfgh", "zxcvbn", "qwertz", "12345", "abcdef"]
            .iter()
            .any(|row| lower.contains(row))
    }

    fn contains_repeated(password: &str) -> bool {
        let chars: Vec<char> = password.chars().collect();
        chars.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
    }

    pub fn validate(&self, password: &str, personal: &[String]) -> Result<(), AppError> {
        if password.is_empty()
            || password.chars().count() > self.max_length
            || password.chars().any(char::is_control)
        {
            return Err(AppError::validation(format!(
                "password must be 1..={} characters without control characters",
                self.max_length
            )));
        }
        let length = password.chars().count();
        if length < self.min_length {
            return Err(AppError::validation(format!(
                "password must be at least {} characters",
                self.min_length
            )));
        }
        if self.require_uppercase && !password.chars().any(|c| c.is_uppercase()) {
            return Err(AppError::validation(
                "password must contain an uppercase letter",
            ));
        }
        if self.require_lowercase && !password.chars().any(|c| c.is_lowercase()) {
            return Err(AppError::validation(
                "password must contain a lowercase letter",
            ));
        }
        if self.require_numbers && !password.chars().any(|c| c.is_ascii_digit()) {
            return Err(AppError::validation("password must contain a digit"));
        }
        let special_count = password.chars().filter(|c| !c.is_alphanumeric()).count();
        if self.require_special && special_count == 0 {
            return Err(AppError::validation("password must contain a symbol"));
        }
        if special_count < self.min_special_chars {
            return Err(AppError::validation(format!(
                "password must contain at least {} special characters",
                self.min_special_chars
            )));
        }
        if Self::classes(password) < self.min_character_classes {
            return Err(AppError::validation(format!(
                "password must contain at least {} character classes",
                self.min_character_classes
            )));
        }
        let skeleton = Self::skeleton(password);
        if self.disallow_common_passwords {
            let dictionary = COMMON_PASSWORDS
                .iter()
                .copied()
                .chain(self.custom_dictionary.iter().map(String::as_str));
            for candidate in dictionary {
                let needle = Self::skeleton(candidate);
                if !needle.is_empty()
                    && (skeleton == needle
                        || skeleton.starts_with(&needle)
                        || needle.len() >= 6 && skeleton.contains(&needle))
                {
                    return Err(AppError::validation(
                        "password is too common or in the blocked dictionary",
                    ));
                }
            }
        }
        if self.disallow_personal_info {
            for item in personal {
                let needle = Self::skeleton(item);
                if needle.len() >= 3 && (skeleton.contains(&needle) || needle.contains(&skeleton)) {
                    return Err(AppError::validation(
                        "password must not contain personal information",
                    ));
                }
            }
        }
        if self.disallow_repeated_chars && Self::contains_repeated(password) {
            return Err(AppError::validation(
                "password must not contain three repeated characters",
            ));
        }
        if self.disallow_sequential_chars && Self::contains_sequential(password) {
            return Err(AppError::validation(
                "password must not contain sequential characters",
            ));
        }
        Ok(())
    }

    /// Score 0..=100 with a label and actionable feedback (zxcvbn-lite).
    pub fn strength(&self, password: &str) -> (u8, &'static str, Vec<String>) {
        let mut score: i32 = 0;
        let length = password.chars().count() as i32;
        score += (length * 4).min(48);
        let classes = Self::classes(password) as i32;
        score += (classes - 1).max(0) * 10;
        let unique = password
            .chars()
            .collect::<std::collections::BTreeSet<_>>()
            .len() as i32;
        if password.chars().count() > 0 {
            score += ((unique * 100) / password.chars().count() as i32) / 8;
        }
        let mut feedback = Vec::new();
        if length < self.min_length as i32 {
            feedback.push(format!("use at least {} characters", self.min_length));
            score -= 20;
        }
        if self.require_uppercase && !password.chars().any(|c| c.is_uppercase()) {
            feedback.push("add an uppercase letter".into());
        }
        if self.require_lowercase && !password.chars().any(|c| c.is_lowercase()) {
            feedback.push("add a lowercase letter".into());
        }
        if self.require_numbers && !password.chars().any(|c| c.is_ascii_digit()) {
            feedback.push("add a digit".into());
        }
        if self.require_special && password.chars().all(|c| c.is_alphanumeric()) {
            feedback.push("add a symbol".into());
        }
        let skeleton = Self::skeleton(password);
        if self.disallow_common_passwords
            && COMMON_PASSWORDS
                .iter()
                .any(|word| skeleton.starts_with(word))
        {
            feedback.push("avoid common passwords".into());
            score -= 35;
        }
        if Self::contains_repeated(password) || Self::contains_sequential(password) {
            feedback.push("avoid repeated or sequential characters".into());
            score -= 15;
        }
        let score = score.clamp(0, 100) as u8;
        let label = match score {
            0..=29 => "very_weak",
            30..=49 => "weak",
            50..=69 => "fair",
            70..=84 => "strong",
            _ => "very_strong",
        };
        (score, label, feedback)
    }
}

impl AuthService {
    pub fn password_policy(&self, tenant: Option<TenantId>) -> PasswordPolicy {
        let base = PasswordPolicy::from_config(self.config());
        let Some(tenant) = tenant else { return base };
        self.store()
            .get(KIND_TENANT_PASSWORD_POLICY, &tenant.to_string())
            .ok()
            .flatten()
            .and_then(|record| serde_json::from_value::<PasswordPolicy>(record.data).ok())
            .filter(|policy| policy.validate_settings().is_ok())
            .unwrap_or(base)
    }

    pub fn set_password_policy(
        &self,
        tenant: TenantId,
        patch: &Value,
    ) -> Result<PasswordPolicy, AppError> {
        let object = patch
            .as_object()
            .ok_or_else(|| AppError::validation("password policy must be a JSON object"))?;
        let mut merged = serde_json::to_value(self.password_policy(Some(tenant)))
            .map_err(|_| AppError::internal("password policy serialization failed"))?;
        for (key, value) in object {
            if !merged.as_object().is_some_and(|map| map.contains_key(key)) {
                return Err(AppError::validation(format!(
                    "unknown password policy field: {key}"
                )));
            }
            merged[key] = value.clone();
        }
        let policy: PasswordPolicy = serde_json::from_value(merged)
            .map_err(|_| AppError::validation("password policy fields are invalid"))?;
        policy.validate_settings()?;
        let now = self.now();
        let key = tenant.to_string();
        let data = serde_json::to_value(&policy)
            .map_err(|_| AppError::internal("password policy serialization failed"))?;
        if self
            .store()
            .get(KIND_TENANT_PASSWORD_POLICY, &key)?
            .is_some()
        {
            self.store()
                .update_with(KIND_TENANT_PASSWORD_POLICY, &key, &mut |row| {
                    row.data = data.clone();
                    Ok(())
                })?;
        } else {
            self.store().insert(
                AuthRecord::new(KIND_TENANT_PASSWORD_POLICY, key, data, now).tenant(tenant),
            )?;
        }
        self.record_audit(
            crate::audit::AuthAuditEvent::new("auth.password_policy.updated", true)
                .tenant(tenant)
                .meta(json!({ "policy": policy })),
        );
        Ok(policy)
    }

    pub fn validate_password_with_policy(
        &self,
        password: &str,
        tenant: Option<TenantId>,
        personal: &[String],
    ) -> Result<(), AppError> {
        self.password_policy(tenant).validate(password, personal)
    }

    pub fn password_strength(&self, password: &str) -> Value {
        let policy = self.password_policy(None);
        let (score, label, feedback) = policy.strength(password);
        let valid = policy.validate(password, &[]).is_ok();
        json!({
            "score": score,
            "label": label,
            "valid": valid,
            "feedback": feedback,
            "requirements": {
                "min_length": policy.min_length,
                "max_length": policy.max_length,
                "require_uppercase": policy.require_uppercase,
                "require_lowercase": policy.require_lowercase,
                "require_numbers": policy.require_numbers,
                "require_special": policy.require_special,
                "min_special_chars": policy.min_special_chars,
                "min_character_classes": policy.min_character_classes,
            }
        })
    }

    pub(crate) fn password_personal_info(
        &self,
        principal: Option<&eghil_identity::Principal>,
    ) -> Vec<String> {
        let mut personal = Vec::new();
        if let Some(principal) = principal {
            if let Some(email) = &principal.email {
                if let Some(local) = email.split('@').next() {
                    personal.push(local.to_string());
                }
            }
            if let Some(phone) = &principal.phone {
                personal.push(phone.clone());
            }
            if let Some(profile) = self
                .store()
                .get(crate::service::KIND_PROFILE, &principal.id.to_string())
                .ok()
                .flatten()
            {
                for key in ["name", "display_name", "first_name", "last_name"] {
                    if let Some(value) = profile.data.get(key).and_then(Value::as_str) {
                        if !value.trim().is_empty() {
                            personal.push(value.to_string());
                        }
                    }
                }
            }
        }
        personal
    }

    pub(crate) fn password_changed_at(&self, principal_id: PrincipalId) -> Option<OffsetDateTime> {
        self.store()
            .get(KIND_PASSWORD_HISTORY, &principal_id.to_string())
            .ok()
            .flatten()
            .and_then(|record| {
                record
                    .data
                    .get("changed_at")
                    .and_then(Value::as_i64)
                    .and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok())
            })
    }

    pub(crate) fn check_password_history(
        &self,
        principal_id: PrincipalId,
        policy: &PasswordPolicy,
        new_password: &str,
    ) -> Result<(), AppError> {
        if policy.history_count == 0 {
            return Ok(());
        }
        let Some(record) = self
            .store()
            .get(KIND_PASSWORD_HISTORY, &principal_id.to_string())?
        else {
            return Ok(());
        };
        let hashes = record
            .data
            .get("hashes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for hash in hashes.iter().rev().take(policy.history_count) {
            if let Some(hash) = hash.as_str() {
                if self.verify_password_hash(hash, new_password) {
                    return Err(AppError::validation(
                        "password was used recently; choose a new password",
                    ));
                }
            }
        }
        let min_age_hours = policy.min_age_hours.max(0);
        if min_age_hours > 0 {
            if let Some(changed_at) = self.password_changed_at(principal_id) {
                if self.now() - changed_at < time::Duration::hours(min_age_hours) {
                    return Err(AppError::validation(
                        "password was changed too recently; try again later",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn record_password_history(
        &self,
        principal_id: PrincipalId,
        old_hash: Option<&str>,
        tenant: Option<TenantId>,
    ) -> Result<(), AppError> {
        let now = self.now();
        let key = principal_id.to_string();
        let policy = self.password_policy(tenant);
        let existing = self.store().get(KIND_PASSWORD_HISTORY, &key)?;
        let mut hashes: Vec<String> = existing
            .as_ref()
            .and_then(|record| record.data.get("hashes").and_then(Value::as_array))
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(hash) = old_hash {
            if hashes.last().map(String::as_str) != Some(hash) {
                hashes.push(hash.to_string());
            }
        }
        let keep = policy.history_count.saturating_add(1).max(1);
        if hashes.len() > keep {
            let drain = hashes.len() - keep;
            hashes.drain(0..drain);
        }
        let data = json!({
            "principal_id": principal_id,
            "hashes": hashes,
            "changed_at": now.unix_timestamp(),
        });
        let mut record = AuthRecord::new(KIND_PASSWORD_HISTORY, key.clone(), data.clone(), now)
            .principal(principal_id);
        if let Some(tenant) = tenant {
            record = record.tenant(tenant);
        }
        if existing.is_some() {
            self.store()
                .update_with(KIND_PASSWORD_HISTORY, &key, &mut |row| {
                    row.data = data.clone();
                    Ok(())
                })?;
        } else {
            self.store().insert(record)?;
        }
        Ok(())
    }

    pub fn password_status(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
    ) -> Result<Value, AppError> {
        let policy = self.password_policy(Some(tenant));
        let changed = self
            .password_changed_at(principal_id)
            .unwrap_or_else(|| self.now());
        let age_secs = (self.now() - changed).whole_seconds().max(0);
        let expires_at = policy
            .max_age_days
            .map(|days| changed + time::Duration::days(days));
        let expired = expires_at.is_some_and(|deadline| self.now() >= deadline);
        Ok(json!({
            "changed_at": changed.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
            "age_seconds": age_secs,
            "age_days": age_secs / 86_400,
            "max_age_days": policy.max_age_days,
            "expires_at": expires_at.map(|t| t.format(&time::format_description::well_known::Rfc3339).unwrap_or_default()),
            "expired": expired,
            "history_count": policy.history_count,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_rules_reject_weak_and_accept_strong() {
        let policy = PasswordPolicy::default();
        assert!(policy.validate("Correct-horse-99!", &[]).is_ok());
        assert!(policy.validate("short", &[]).is_err());
        assert!(policy.validate("Password123!", &[]).is_err());
        assert!(policy.validate("Aa1!aaaaaaaaaaaa", &[]).is_err());
        assert!(policy.validate("Abcdefgh12345!", &[]).is_err());
        assert!(policy
            .validate("Correct-horse-99!", &["correct".into()])
            .is_err());
        assert!(policy.validate("Aa1!Xy9#Qw2@Zx7$", &[]).is_ok());
    }

    #[test]
    fn strength_meter_is_monotonic_for_basic_cases() {
        let policy = PasswordPolicy::default();
        let (weak, weak_label, _) = policy.strength("password");
        let (strong, strong_label, _) = policy.strength("Correct-horse-99!");
        assert!(strong > weak);
        assert_eq!(weak_label, "very_weak");
        assert!(matches!(strong_label, "fair" | "strong" | "very_strong"));
    }
}
