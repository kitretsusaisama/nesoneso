//! Core native authentication service: accounts, passwords, sessions, refresh
//! rotation/reuse detection, verification, lazy registration and risk hooks.
//! Protocol-specific operations live in sibling modules (`mfa_service`, `oidc`,
//! `saml`, `scim`) and share this state.

use std::sync::{Arc, OnceLock};

use eghil_foundation::{
    AppError, Clock, MembershipId, PrincipalId, RateLimitStore, SystemClock, TenantId,
};
use eghil_http::{RateLimitStore as HttpRateLimitStore, SessionMiddleware};
use eghil_identity::{
    hash_password, verify_credential, Credential, CredentialKind, CredentialValue, Membership,
    MembershipStatus, Principal, PrincipalStatus,
};
use eghil_identity::{CredentialStore, MembershipStore, PrincipalStore};
use eghil_policy::{AccessSnapshot, PolicyEngine};
use eghil_tokens::{TokenPurpose, TokenService};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::audit::{AuthAuditEvent, AuthAuditSink, TracingAuditSink};
use crate::config::AuthConfig;
use crate::error::{invalid_credentials, invalid_token, locked, rate_limited};
use crate::jwt::{JwtAudience, JwtClaims, JwtEngine};
use crate::mfa::{random_token, sha256_hex, verify_totp};
use crate::notifier::{AuthNotifier, OutboundMessage, TracingNotifier};
use crate::risk::{LoginHistoryEntry, RiskAssessment, RiskContext, RiskEngine};
use crate::store::{AuthRecord, AuthStore};

pub(crate) const KIND_REFRESH: &str = "refresh";
pub(crate) const KIND_REFRESH_FAMILY: &str = "refresh_family";
pub(crate) const KIND_OTP: &str = "otp";
pub(crate) const KIND_MAGIC_LINK: &str = "magic_link";
pub(crate) const KIND_MFA_TICKET: &str = "mfa_ticket";
pub(crate) const KIND_MFA_TOTP: &str = "mfa_totp";
pub(crate) const KIND_PASSKEY: &str = "passkey";
pub(crate) const KIND_CHALLENGE: &str = "challenge";
pub(crate) const KIND_LOCKOUT: &str = "lockout";
pub(crate) const KIND_LOGIN_EVENT: &str = "login_event";
pub(crate) const KIND_PROFILE: &str = "profile";
pub(crate) const KIND_PHONE_VERIFIED: &str = "phone_verified";
pub(crate) const KIND_OAUTH_CLIENT: &str = "oauth_client";
pub(crate) const KIND_OIDC_CODE: &str = "oidc_code";
pub(crate) const KIND_OIDC_STATE: &str = "oidc_state";
pub(crate) const KIND_SSO_CONNECTION: &str = "sso_connection";
pub(crate) const KIND_FEDERATED_IDENTITY: &str = "federated_identity";
pub(crate) const KIND_SAML_REQUEST: &str = "saml_request";
pub(crate) const KIND_SAML_REPLAY: &str = "saml_replay";
pub(crate) const KIND_SCIM_TOKEN: &str = "scim_token";
pub(crate) const KIND_SCIM_MAPPING: &str = "scim_mapping";
pub(crate) const KIND_SCIM_GROUP: &str = "scim_group";
pub(crate) const KIND_ROLE: &str = "role";
pub(crate) const KIND_PASSWORD_HISTORY: &str = "password_history";
pub(crate) const KIND_TENANT_PASSWORD_POLICY: &str = "tenant_password_policy";
pub(crate) const KIND_TENANT: &str = "tenant";
pub(crate) const KIND_TENANT_SETTINGS: &str = "tenant_settings";
pub(crate) const KIND_TENANT_DOMAIN: &str = "tenant_domain";
pub(crate) const KIND_ABAC_POLICY: &str = "abac_policy";
pub(crate) const KIND_SUDO: &str = "sudo";
pub(crate) const KIND_DEVICE: &str = "device";
pub(crate) const KIND_WEBHOOK: &str = "webhook";
pub(crate) const KIND_WEBHOOK_DELIVERY: &str = "webhook_delivery";
pub(crate) const KIND_HOOK: &str = "hook";
pub(crate) const KIND_ORGANIZATION: &str = "organization";
pub(crate) const KIND_TENANT_LINK: &str = "tenant_link";
pub(crate) const KIND_SUBSCRIPTION: &str = "subscription";
pub(crate) const KIND_ROLE_ASSIGNMENT: &str = "role_assignment";
pub(crate) const KIND_AUDIT_EVENT: &str = "audit_event";
pub(crate) const KIND_AUDIT_CHAIN_HEAD: &str = "audit_chain_head";
pub(crate) const KIND_AUTH_FLOW: &str = "auth_flow";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RequestMeta {
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub geolocation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserView {
    pub id: PrincipalId,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub status: PrincipalStatus,
    pub email_verified: bool,
    pub phone_verified: bool,
    pub tenant_id: Option<TenantId>,
    pub profile_complete: bool,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize)]
pub struct IssuedTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub scope: String,
    /// Optional personal access token issued for `mode = "token"` or hosts
    /// without server-side sessions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personal_access_token: Option<String>,
    /// `Set-Cookie` header value. Never serialized into a JSON body.
    #[serde(skip_serializing)]
    pub session_cookie: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoginOutcome {
    pub user: UserView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<IssuedTokens>,
    pub requires_mfa: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mfa_ticket: Option<String>,
    pub mfa_methods: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RegisterOutcome {
    pub user: UserView,
    pub verification_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_sent_to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OtpRequestOutcome {
    pub session_id: Uuid,
    pub sent_to: String,
    pub delivery_method: String,
    #[serde(with = "time::serde::iso8601")]
    pub expires_at: OffsetDateTime,
    pub retry_after_seconds: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OtpVerifyOutcome {
    pub verified: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<PrincipalId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<IssuedTokens>,
    pub is_new_user: bool,
    pub is_profile_complete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PasswordResetRequestOutcome {
    pub sent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Clone)]
pub struct AuthComponents {
    pub config: AuthConfig,
    pub store: Arc<dyn AuthStore>,
    pub principals: Arc<dyn PrincipalStore>,
    pub credentials: Arc<dyn CredentialStore>,
    pub memberships: Arc<dyn MembershipStore>,
    pub tokens: Arc<TokenService>,
    pub sessions: Option<Arc<SessionMiddleware>>,
    pub throttle: Option<Arc<dyn HttpRateLimitStore>>,
    pub policy: Option<Arc<PolicyEngine>>,
    pub granted_capabilities: Vec<String>,
    pub audit: Option<Arc<dyn AuthAuditSink>>,
    pub notifier: Option<Arc<dyn AuthNotifier>>,
    pub jwt: Option<JwtEngine>,
    pub default_tenant: Option<TenantId>,
    pub risk: Option<RiskEngine>,
    pub clock: Option<Arc<dyn Clock>>,
    pub cache: Option<Arc<crate::cache::AuthCache>>,
}

impl AuthComponents {
    pub fn new(
        config: AuthConfig,
        store: Arc<dyn AuthStore>,
        principals: Arc<dyn PrincipalStore>,
        credentials: Arc<dyn CredentialStore>,
        memberships: Arc<dyn MembershipStore>,
        tokens: Arc<TokenService>,
    ) -> Self {
        Self {
            config,
            store,
            principals,
            credentials,
            memberships,
            tokens,
            sessions: None,
            throttle: None,
            policy: None,
            granted_capabilities: Vec::new(),
            audit: None,
            notifier: None,
            jwt: None,
            default_tenant: None,
            risk: None,
            clock: None,
            cache: None,
        }
    }
}

struct Inner {
    config: AuthConfig,
    store: Arc<dyn AuthStore>,
    principals: Arc<dyn PrincipalStore>,
    credentials: Arc<dyn CredentialStore>,
    memberships: Arc<dyn MembershipStore>,
    tokens: Arc<TokenService>,
    sessions: Option<Arc<SessionMiddleware>>,
    throttle: Option<Arc<dyn RateLimitStore>>,
    policy: Option<Arc<PolicyEngine>>,
    granted_capabilities: Vec<String>,
    audit: Arc<dyn AuthAuditSink>,
    notifier: Arc<dyn AuthNotifier>,
    jwt: std::sync::RwLock<JwtEngine>,
    default_tenant: Option<TenantId>,
    risk: RiskEngine,
    anomaly: Arc<crate::risk::AnomalyDetector>,
    clock: Arc<dyn Clock>,
    cache: Option<Arc<crate::cache::AuthCache>>,
    dummy_hash: OnceLock<String>,
    audit_chain_lock: std::sync::Mutex<()>,
    metrics: std::sync::Mutex<std::collections::HashMap<String, i64>>,
}

impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthService")
            .field("issuer", &self.config.issuer)
            .field("store", &"<dyn AuthStore>")
            .finish()
    }
}

#[derive(Clone)]
pub struct AuthService {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for AuthService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.inner, f)
    }
}

impl AuthService {
    pub fn new(components: AuthComponents) -> Result<Self, AppError> {
        components.config.validate()?;
        if let Some(risk) = &components.risk {
            risk.validate()?;
        }
        let jwt = match components.jwt {
            Some(jwt) => jwt,
            None => JwtEngine::generate(components.config.issuer.clone())?,
        };
        Ok(Self {
            inner: Arc::new(Inner {
                config: components.config,
                store: components.store,
                principals: components.principals,
                credentials: components.credentials,
                memberships: components.memberships,
                tokens: components.tokens,
                sessions: components.sessions,
                throttle: components.throttle,
                policy: components.policy,
                granted_capabilities: components.granted_capabilities,
                audit: components
                    .audit
                    .unwrap_or_else(|| Arc::new(TracingAuditSink)),
                notifier: components
                    .notifier
                    .unwrap_or_else(|| Arc::new(TracingNotifier)),
                jwt: std::sync::RwLock::new(jwt),
                default_tenant: components.default_tenant,
                risk: components.risk.unwrap_or_default(),
                anomaly: Arc::new(crate::risk::AnomalyDetector::default()),
                clock: components.clock.unwrap_or_else(|| Arc::new(SystemClock)),
                cache: components.cache,
                dummy_hash: OnceLock::new(),
                audit_chain_lock: std::sync::Mutex::new(()),
                metrics: std::sync::Mutex::new(std::collections::HashMap::new()),
            }),
        })
    }

    pub fn config(&self) -> &AuthConfig {
        &self.inner.config
    }

    /// Current authorization revision advertised by the decision API.
    pub fn authorization_revision(&self) -> u64 {
        self.inner
            .policy
            .as_ref()
            .map(|policy| policy.revision().0)
            .unwrap_or(1)
    }

    pub fn store(&self) -> &Arc<dyn AuthStore> {
        &self.inner.store
    }

    pub fn principals(&self) -> &Arc<dyn PrincipalStore> {
        &self.inner.principals
    }

    pub fn credentials(&self) -> &Arc<dyn CredentialStore> {
        &self.inner.credentials
    }

    pub fn memberships(&self) -> &Arc<dyn MembershipStore> {
        &self.inner.memberships
    }

    pub fn tokens(&self) -> &Arc<TokenService> {
        &self.inner.tokens
    }

    pub fn jwt(&self) -> JwtEngine {
        self.inner.jwt.read().unwrap().clone()
    }

    /// Rotate the signing key: generate a new ES256 key with `kid`, make it
    /// active for new tokens while retaining prior public keys in JWKS so
    /// outstanding short-lived tokens still verify.
    pub fn rotate_jwt_key(&self, kid: &str) -> Result<Value, AppError> {
        let kid = kid.trim();
        if kid.is_empty()
            || kid.len() > 64
            || !kid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(AppError::validation("kid must match [A-Za-z0-9._-]{1,64}"));
        }
        let mut engine = self.inner.jwt.write().unwrap();
        if engine.active_kid() == kid {
            return Err(AppError::conflict("kid is already the active key"));
        }
        let pkcs8 = crate::jwt::generate_rotation_pkcs8()?;
        engine.rotate_to(kid, pkcs8)?;
        let active = engine.active_kid().to_string();
        drop(engine);
        self.record_audit(
            AuthAuditEvent::new("auth.jwt.key_rotated", true).meta(json!({ "active_kid": active })),
        );
        Ok(json!({ "active_kid": active, "kids": self.jwt().jwks()["keys"].clone() }))
    }

    pub fn record_anomaly_metric(&self, metric: &str, value: f64) -> bool {
        self.inner.anomaly.record(metric, value)
    }

    pub fn anomaly_samples(&self, metric: &str) -> Vec<f64> {
        self.inner.anomaly.samples(metric)
    }

    pub fn reset_anomaly_metrics(&self, metric: Option<&str>) {
        self.inner.anomaly.reset(metric);
    }

    pub fn sessions(&self) -> Option<&Arc<SessionMiddleware>> {
        self.inner.sessions.as_ref()
    }

    pub fn resolve_session_cookie(
        &self,
        raw_cookie: &str,
    ) -> Result<Option<eghil_session::Session>, AppError> {
        let Some(mw) = &self.inner.sessions else {
            return Ok(None);
        };
        let Some(id) = eghil_http::parse_session_cookie(raw_cookie, &mw.secret) else {
            return Ok(None);
        };
        mw.manager.touch(&id, self.now())
    }

    pub fn clear_session_cookie(&self) -> Result<Option<String>, AppError> {
        let Some(mw) = &self.inner.sessions else {
            return Ok(None);
        };
        let header = mw.clear_cookie()?;
        Ok(Some(
            header
                .to_str()
                .map_err(|_| AppError::internal("session cookie encoding failed"))?
                .to_string(),
        ))
    }

    pub(crate) fn inc_metric(&self, name: &str) {
        let mut counters = self.inner.metrics.lock().unwrap();
        let entry = counters.entry(name.to_string()).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    pub fn metric_counters(&self) -> std::collections::BTreeMap<String, i64> {
        self.inner
            .metrics
            .lock()
            .unwrap()
            .iter()
            .map(|(key, value)| (key.clone(), *value))
            .collect()
    }

    pub fn audit(&self) -> &Arc<dyn AuthAuditSink> {
        &self.inner.audit
    }

    pub fn notifier(&self) -> &Arc<dyn AuthNotifier> {
        &self.inner.notifier
    }

    pub fn now(&self) -> OffsetDateTime {
        self.inner.clock.now()
    }

    pub fn cache(&self) -> Option<&Arc<crate::cache::AuthCache>> {
        self.inner.cache.as_ref()
    }

    pub(crate) fn audit_event(&self, event: AuthAuditEvent) {
        let now = self.now();
        let _chain_guard = self.inner.audit_chain_lock.lock().unwrap();
        let base = serde_json::to_value(&event).unwrap_or(Value::Null);
        let webhook_payload = base.clone();
        let payload_hash =
            crate::mfa::sha256_hex(&serde_json::to_string(&base).unwrap_or_default());
        let head = self
            .inner
            .store
            .get(KIND_AUDIT_CHAIN_HEAD, "head")
            .ok()
            .flatten();
        let prev_sequence = head
            .as_ref()
            .and_then(|record| record.data.get("sequence").and_then(Value::as_u64))
            .unwrap_or(0);
        let prev_hash = head
            .as_ref()
            .and_then(|record| record.data.get("hash").and_then(Value::as_str))
            .unwrap_or("0000000000000000000000000000000000000000000000000000000000000000")
            .to_string();
        let sequence = prev_sequence.saturating_add(1);
        let hash = crate::mfa::sha256_hex(&format!("{payload_hash}:{prev_hash}:{sequence}"));
        let mut data = base;
        if let Value::Object(map) = &mut data {
            map.insert("payload_hash".into(), json!(payload_hash));
            map.insert("audit_sequence".into(), json!(sequence));
            map.insert("prev_hash".into(), json!(prev_hash));
            map.insert("hash".into(), json!(hash));
        }
        let mut record = AuthRecord::new(KIND_AUDIT_EVENT, event.id.to_string(), data, now);
        // Audit queries are tenant/principal scoped; the persisted record must
        // carry the same scope as the event or the admin audit endpoint would
        // silently return an empty page.
        if let Some(tenant) = event.tenant_id {
            record = record.tenant(tenant);
        }
        if let Some(principal) = event.principal_id {
            record = record.principal(principal);
        }
        let _ = self.inner.store.insert(record);
        let head_data =
            json!({ "sequence": sequence, "hash": hash, "updated_at": now.unix_timestamp() });
        let head_record = AuthRecord::new(KIND_AUDIT_CHAIN_HEAD, "head", head_data, now);
        let _ = if head.is_some() {
            self.inner
                .store
                .update_with(KIND_AUDIT_CHAIN_HEAD, "head", &mut |row| {
                    row.data = json!({ "sequence": sequence, "hash": hash, "updated_at": now.unix_timestamp() });
                    Ok(())
                })
                .map(|_| ())
        } else {
            self.inner.store.insert(head_record).map(|_| ())
        };
        drop(_chain_guard);
        if let Err(error) = self.inner.audit.record(event.clone()) {
            tracing::error!(%error, "auth audit sink failed");
        }
        self.inc_metric("auth_events_total");
        self.inc_metric(&format!(
            "event_{}",
            event.event.replace('.', "_").replace('-', "_")
        ));
        if event.success {
            self.inc_metric("auth_events_success_total");
        } else {
            self.inc_metric("auth_events_failure_total");
        }
        self.emit_webhook_event(event.tenant_id, &event, &webhook_payload);
    }

    pub(crate) fn record_audit(&self, event: AuthAuditEvent) {
        self.audit_event(event);
    }

    pub fn default_tenant(&self) -> Option<TenantId> {
        self.inner.default_tenant
    }

    /// Resolve a tenant selector (`uuid`, `dev`, or omitted -> configured
    /// default). Production hosts configure no silent default.
    pub fn resolve_tenant(&self, raw: Option<&str>) -> Result<TenantId, AppError> {
        match raw.map(str::trim).filter(|value| !value.is_empty()) {
            None => self
                .inner
                .default_tenant
                .ok_or_else(|| AppError::validation("tenant is required in this environment")),
            Some(value) => {
                if let Ok(id) = Uuid::parse_str(value) {
                    return Ok(TenantId::from_uuid(id));
                }
                if value == "dev" {
                    return self.inner.default_tenant.ok_or_else(|| {
                        AppError::validation("tenant 'dev' is not configured in this environment")
                    });
                }
                Err(AppError::validation("tenant must be a uuid or 'dev'"))
            }
        }
    }

    pub async fn take_throttle(
        &self,
        key: &str,
        capacity: u32,
        refill_per_sec: f64,
    ) -> Result<bool, AppError> {
        if let Some(store) = &self.inner.throttle {
            let allowed = store.take(key, capacity, refill_per_sec).await?;
            return Ok(allowed);
        }
        Ok(true)
    }

    pub fn throttle_present(&self) -> bool {
        self.inner.throttle.is_some()
    }

    pub fn require_rate_limit(&self, allowed: bool) -> Result<(), AppError> {
        if allowed {
            Ok(())
        } else {
            Err(rate_limited())
        }
    }

    // ------------------------------------------------------------ password

    pub fn validate_password(&self, password: &str) -> Result<(), AppError> {
        let mut policy = crate::password_policy::PasswordPolicy::from_config(&self.inner.config);
        // The legacy `password_require_letters` flag was not represented by
        // the mixed-case check alone; keep an explicit alphabetic check.
        if self.inner.config.password_require_letters
            && !password.chars().any(|c| c.is_alphabetic())
        {
            return Err(AppError::validation("password must contain a letter"));
        }
        policy.disallow_common_passwords = false;
        policy.disallow_personal_info = false;
        policy.disallow_repeated_chars = false;
        policy.disallow_sequential_chars = false;
        policy.validate(password, &[])
    }

    pub(crate) fn hash_password_value(&self, password: &str) -> Result<String, AppError> {
        hash_password(&CredentialValue::new(password))
    }

    fn dummy_hash(&self) -> &str {
        self.inner
            .dummy_hash
            .get_or_init(|| {
                hash_password(&CredentialValue::new("eghil-auth-timing-equalizer"))
                    .unwrap_or_else(|_| "$argon2id$invalid".to_string())
            })
            .as_str()
    }

    pub(crate) fn verify_password_hash(&self, hash: &str, password: &str) -> bool {
        eghil_identity::verify_password(&CredentialValue::new(password), hash).unwrap_or(false)
    }

    // ----------------------------------------------------------- identities

    pub fn validate_email(&self, raw: &str) -> Result<String, AppError> {
        let email = raw.trim().to_ascii_lowercase();
        let at = email
            .find('@')
            .filter(|index| *index > 0 && *index < email.len() - 1);
        let dot = email.rfind('.');
        if email.len() > 254
            || at.is_none()
            || dot.is_none_or(|index| index <= at.unwrap_or(0) + 1)
            || email.chars().any(char::is_control)
        {
            return Err(AppError::validation("email must be a valid address"));
        }
        Ok(email)
    }

    pub fn normalize_phone(&self, raw: &str) -> Result<String, AppError> {
        let trimmed = raw.trim();
        let has_plus = trimmed.starts_with('+');
        let digits: String = trimmed
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '(' | ')' | '.'))
            .filter(|c| *c != '+')
            .collect();
        if digits.len() < 7
            || digits.len() > 15
            || !digits.bytes().all(|b| b.is_ascii_digit())
            || trimmed.chars().filter(|c| *c == '+').count() > 1
        {
            return Err(AppError::validation(
                "phone must be an E.164-compatible number",
            ));
        }
        Ok(if has_plus {
            format!("+{digits}")
        } else {
            digits
        })
    }

    pub fn detect_identifier(&self, raw: &str) -> Result<(String, String), AppError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation("identifier is required"));
        }
        if trimmed.contains('@') {
            Ok(("email".to_string(), self.validate_email(trimmed)?))
        } else {
            Ok(("phone".to_string(), self.normalize_phone(trimmed)?))
        }
    }

    pub fn find_principal_by_identifier(
        &self,
        identifier: &str,
    ) -> Result<Option<Principal>, AppError> {
        let (kind, normalized) = self.detect_identifier(identifier)?;
        if kind == "email" {
            self.inner.principals.by_email(&normalized)
        } else {
            self.inner.principals.by_phone(&normalized)
        }
    }

    pub fn phone_verified(&self, principal: PrincipalId) -> bool {
        self.inner
            .store
            .get(KIND_PHONE_VERIFIED, &principal.to_string())
            .ok()
            .flatten()
            .is_some_and(|record| {
                record.data.get("verified").and_then(Value::as_bool) == Some(true)
            })
    }

    pub fn get_user_or_view(
        &self,
        principal_id: PrincipalId,
        tenant: Option<TenantId>,
    ) -> Result<UserView, AppError> {
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        Ok(self.user_view(&principal, tenant))
    }

    pub fn user_view(&self, principal: &Principal, tenant: Option<TenantId>) -> UserView {
        let profile_complete = self
            .inner
            .store
            .get(KIND_PROFILE, &principal.id.to_string())
            .ok()
            .flatten()
            .and_then(|record| {
                record
                    .data
                    .get("is_profile_complete")
                    .and_then(Value::as_bool)
            })
            .unwrap_or(true);
        UserView {
            id: principal.id,
            email: principal.email.clone(),
            phone: principal.phone.clone(),
            status: principal.status,
            email_verified: principal.email_verified_at.is_some(),
            phone_verified: self.phone_verified(principal.id),
            tenant_id: tenant,
            profile_complete,
            created_at: principal.created_at,
        }
    }

    // ------------------------------------------------------- lockout/failures

    fn lockout_key(&self, identifier: &str) -> String {
        sha256_hex(&identifier.trim().to_lowercase())
    }

    fn ensure_not_locked(&self, identifier: &str) -> Result<(), AppError> {
        let key = self.lockout_key(identifier);
        if let Some(record) = self.inner.store.get(KIND_LOCKOUT, &key)? {
            let locked_until = record.data.get("locked_until").and_then(Value::as_i64);
            if let Some(until) = locked_until {
                if until > self.now().unix_timestamp() {
                    return Err(locked());
                }
            }
        }
        Ok(())
    }

    fn record_failed_attempt(
        &self,
        identifier: &str,
        max: u32,
        lockout_secs: i64,
    ) -> Result<u32, AppError> {
        let key = self.lockout_key(identifier);
        let now = self.now();
        let lock_until = now.unix_timestamp() + lockout_secs;
        let record = match self.inner.store.get(KIND_LOCKOUT, &key)? {
            Some(_record) => self.inner.store.update_with(KIND_LOCKOUT, &key, &mut |row| {
                let failures = row
                    .data
                    .get("failures")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .saturating_add(1);
                row.data = json!({
                    "failures": failures,
                    "locked_until": if failures >= max as u64 { Some(lock_until) } else { None },
                    "last_failure_at": now.unix_timestamp(),
                });
                Ok(())
            })?,
            None => {
                let row = AuthRecord::new(
                    KIND_LOCKOUT,
                    key.clone(),
                    json!({
                        "failures": 1,
                        "locked_until": if max <= 1 { Some(lock_until) } else { None },
                        "last_failure_at": now.unix_timestamp(),
                    }),
                    now,
                );
                self.inner.store.insert(row)?
            }
        };
        Ok(record
            .data
            .get("failures")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32)
    }

    fn clear_failed_attempts(&self, identifier: &str) {
        let _ = self
            .inner
            .store
            .delete(KIND_LOCKOUT, &self.lockout_key(identifier));
    }

    // -------------------------------------------------------------- register

    pub fn register(
        &self,
        email: Option<&str>,
        phone: Option<&str>,
        password: Option<&str>,
        tenant_raw: Option<&str>,
        profile: Value,
    ) -> Result<RegisterOutcome, AppError> {
        if !self.inner.config.registration_open {
            return Err(AppError::denied("registration is closed"));
        }
        if email.is_none() && phone.is_none() {
            return Err(AppError::validation(
                "at least one of email or phone is required",
            ));
        }
        if self.inner.config.require_email_verification && email.is_none() {
            return Err(AppError::validation(
                "email is required when verification is enforced",
            ));
        }
        let email = email.map(|value| self.validate_email(value)).transpose()?;
        let phone = phone.map(|value| self.normalize_phone(value)).transpose()?;
        let tenant = self.resolve_tenant(tenant_raw)?;
        self.ensure_tenant_active(tenant)?;
        self.enforce_hooks(
            tenant,
            "pre_register",
            &json!({
                "event": "register",
                "email": email,
                "phone": phone,
                "tenant_id": tenant,
            }),
        )?;
        if let Some(password) = password {
            let personal: Vec<String> = email
                .as_deref()
                .and_then(|value| value.split('@').next())
                .map(|local| vec![local.to_string()])
                .unwrap_or_default();
            self.validate_password_with_policy(password, Some(tenant), &personal)?;
        }
        let now = self.now();
        let principal = Principal {
            id: PrincipalId::new(),
            status: PrincipalStatus::Active,
            email: email.clone(),
            phone: phone.clone(),
            email_verified_at: None,
            created_at: now,
        };
        let principal = self.inner.principals.create(principal)?;
        if let Some(password) = password {
            let hash = self.hash_password_value(password)?;
            self.inner.credentials.create(Credential {
                id: Uuid::now_v7(),
                principal_id: principal.id,
                kind: CredentialKind::PasswordArgon2,
                secret_hash: CredentialValue::new(hash),
                created_at: now,
                expires_at: None,
            })?;
        }
        self.inner.memberships.grant(Membership {
            id: MembershipId::new(),
            principal_id: principal.id,
            tenant_id: tenant,
            status: MembershipStatus::Active,
            joined_at: now,
        })?;
        if password.is_some() {
            self.record_password_history(principal.id, None, Some(tenant))?;
        }
        let mut profile = if profile.is_null() {
            json!({})
        } else {
            profile
        };
        if let Value::Object(map) = &mut profile {
            map.entry("is_profile_complete".to_string())
                .or_insert(Value::Bool(password.is_some()));
        }
        self.inner.store.insert(
            AuthRecord::new(KIND_PROFILE, principal.id.to_string(), profile.clone(), now)
                .tenant(tenant)
                .principal(principal.id),
        )?;
        self.apply_dynamic_roles(tenant, principal.id, email.as_deref());

        let mut verification_token = None;
        let mut verification_sent_to = None;
        if let Some(email) = &email {
            let issued = self.inner.tokens.issue(
                principal.id,
                TokenPurpose::Verify,
                Duration::minutes(60),
                Some("email".to_string()),
            )?;
            let link = format!(
                "{}/auth/verify/email?token={}",
                self.inner.config.base_url.trim_end_matches('/'),
                issued.plaintext
            );
            let body = self.render_email_template(
                tenant,
                "verify_email",
                &json!({
                    "link": link,
                    "token": issued.plaintext,
                    "email": email,
                    "tenant_name": self.inner.config.rp_name,
                }),
            );
            self.inner.notifier.send(OutboundMessage::Email {
                to: email.clone(),
                subject: "Verify your email".into(),
                body,
            })?;
            verification_sent_to = Some(email.clone());
            if self.inner.config.expose_test_codes {
                verification_token = Some(issued.plaintext);
            }
        }
        if let Some(phone) = &phone {
            let issued = self.inner.tokens.issue(
                principal.id,
                TokenPurpose::Verify,
                Duration::minutes(60),
                Some("phone".to_string()),
            )?;
            self.inner.notifier.send(OutboundMessage::Sms {
                to: phone.clone(),
                body: format!("Your verification code is {}", issued.plaintext),
            })?;
            if verification_sent_to.is_none() {
                verification_sent_to = Some(phone.clone());
            }
            if self.inner.config.expose_test_codes && verification_token.is_none() {
                verification_token = Some(issued.plaintext);
            }
        }
        let _ = self.run_hook_phase(
            Some(tenant),
            "post_register",
            &json!({
                "event": "register",
                "principal_id": principal.id,
                "email": principal.email,
                "tenant_id": tenant,
            }),
        );
        self.audit_event(
            AuthAuditEvent::new("auth.register", true)
                .principal(principal.id)
                .tenant(tenant)
                .meta(json!({ "email_verification_sent": email.is_some() })),
        );
        Ok(RegisterOutcome {
            user: self.user_view(&principal, Some(tenant)),
            verification_required: true,
            verification_token,
            verification_sent_to,
        })
    }

    // ----------------------------------------------------------------- login

    pub fn login(
        &self,
        identifier: &str,
        password: &str,
        tenant_raw: Option<&str>,
        mode: Option<&str>,
        remember: bool,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        let login_started = std::time::Instant::now();
        let (_, normalized) = self.detect_identifier(identifier)?;
        let tenant = self.resolve_tenant(tenant_raw)?;
        self.ensure_tenant_active(tenant)?;
        let policy = self.password_policy(Some(tenant));
        self.enforce_hooks(
            tenant,
            "pre_login",
            &json!({
                "event": "login",
                "identifier": normalized,
                "email": normalized,
                "tenant_id": tenant,
                "ip": meta.ip,
                "device": meta.device,
                "user_agent": meta.user_agent,
            }),
        )?;
        self.ensure_not_locked(&normalized)?;
        let principal = self.find_principal_by_identifier(&normalized)?;
        let credential = match &principal {
            Some(principal) => self.inner.credentials.password_for(principal.id)?,
            None => None,
        };
        // Always pay one Argon2 verification to equalize unknown-account timing.
        let password_ok = match &credential {
            Some(credential) => {
                verify_credential(credential, &CredentialValue::new(password)).unwrap_or(false)
            }
            None => {
                let _ = self.verify_password_hash(self.dummy_hash(), password);
                false
            }
        };
        let Some(principal) = principal else {
            self.record_failed_attempt(
                &normalized,
                policy.lockout_threshold,
                i64::from(policy.lockout_duration_minutes) * 60,
            )?;
            self.audit_event(AuthAuditEvent::new("auth.login.failed", false).meta(json!({
                "reason": "unknown_principal",
                "ip": meta.ip,
            })));
            return Err(invalid_credentials());
        };
        if !password_ok {
            let failures = self.record_failed_attempt(
                &normalized,
                policy.lockout_threshold,
                i64::from(policy.lockout_duration_minutes) * 60,
            )?;
            self.audit_event(
                AuthAuditEvent::new("auth.login.failed", false)
                    .principal(principal.id)
                    .tenant(tenant)
                    .meta(json!({ "reason": "bad_password", "failures": failures })),
            );
            return Err(invalid_credentials());
        }
        if principal.status != PrincipalStatus::Active {
            self.audit_event(
                AuthAuditEvent::new("auth.login.failed", false)
                    .principal(principal.id)
                    .tenant(tenant)
                    .meta(json!({ "reason": "principal_inactive" })),
            );
            return Err(invalid_credentials());
        }
        if self
            .inner
            .memberships
            .active_for(principal.id, tenant)?
            .is_none()
        {
            self.audit_event(
                AuthAuditEvent::new("auth.login.failed", false)
                    .principal(principal.id)
                    .tenant(tenant)
                    .meta(json!({ "reason": "membership_inactive" })),
            );
            return Err(invalid_credentials());
        }
        if self.inner.config.require_email_verification && principal.email_verified_at.is_none() {
            return Err(AppError::denied(
                "email verification is required before login",
            ));
        }
        if let Some(max_age_days) = policy.max_age_days {
            if let Some(changed_at) = self.password_changed_at(principal.id) {
                if self.now() >= changed_at + time::Duration::days(max_age_days) {
                    self.audit_event(
                        AuthAuditEvent::new("auth.login.failed", false)
                            .principal(principal.id)
                            .tenant(tenant)
                            .meta(json!({ "reason": "password_expired" })),
                    );
                    return Err(AppError::validation(
                        "password has expired; reset your password to continue",
                    ));
                }
            }
        }
        self.clear_failed_attempts(&normalized);

        let assessment = self.assess_risk(principal.id, tenant, meta)?;
        let methods = self.available_mfa_methods(principal.id);
        if assessment.block {
            self.record_login_event(principal.id, tenant, meta, false);
            self.audit_event(
                AuthAuditEvent::new("auth.login.blocked", false)
                    .principal(principal.id)
                    .tenant(tenant)
                    .meta(json!({ "risk_score": assessment.score, "factors": assessment.factors })),
            );
            return Err(AppError::denied(
                "login blocked by risk assessment; contact your administrator",
            ));
        }
        if assessment.requires_mfa || !methods.is_empty() {
            let ticket = self.create_mfa_ticket(
                principal.id,
                tenant,
                remember,
                mode.map(str::to_string),
                &methods,
                meta,
            )?;
            self.audit_event(
                AuthAuditEvent::new("auth.login.mfa_required", true)
                    .principal(principal.id)
                    .tenant(tenant)
                    .meta(json!({ "risk_score": assessment.score, "methods": methods })),
            );
            return Ok(LoginOutcome {
                user: self.user_view(&principal, Some(tenant)),
                tokens: None,
                requires_mfa: true,
                mfa_ticket: Some(ticket),
                mfa_methods: methods,
            });
        }
        let tokens =
            self.issue_login_tokens(&principal, tenant, mode, remember, "password", meta)?;
        self.record_anomaly_metric(
            "login_latency_ms",
            login_started.elapsed().as_secs_f64() * 1000.0,
        );
        self.record_anomaly_metric("login_attempts", 1.0);
        self.record_login_event(principal.id, tenant, meta, true);
        let _ = self.run_hook_phase(
            Some(tenant),
            "post_login",
            &json!({
                "event": "login",
                "principal_id": principal.id,
                "email": principal.email,
                "tenant_id": tenant,
                "ip": meta.ip,
                "device": meta.device,
                "auth_method": "password",
            }),
        );
        self.audit_event(
            AuthAuditEvent::new("auth.login.success", true)
                .principal(principal.id)
                .tenant(tenant)
                .meta(json!({ "method": "password", "risk_score": assessment.score })),
        );
        Ok(LoginOutcome {
            user: self.user_view(&principal, Some(tenant)),
            tokens: Some(tokens),
            requires_mfa: false,
            mfa_ticket: None,
            mfa_methods: Vec::new(),
        })
    }

    pub(crate) fn assess_risk(
        &self,
        principal: PrincipalId,
        tenant: TenantId,
        meta: &RequestMeta,
    ) -> Result<RiskAssessment, AppError> {
        let mut history: Vec<LoginHistoryEntry> = self
            .inner
            .store
            .list(KIND_LOGIN_EVENT, Some(tenant), Some(principal))?
            .into_iter()
            .filter_map(|record| serde_json::from_value(record.data).ok())
            .collect();
        history.sort_by_key(|entry: &LoginHistoryEntry| entry.at);
        let context = RiskContext {
            principal_id: Some(principal),
            tenant_id: Some(tenant),
            ip: meta.ip.clone(),
            user_agent: meta.user_agent.clone(),
            device: meta.device.clone(),
            geolocation: meta.geolocation.clone(),
            history,
        };
        Ok(self.inner.risk.assess(&context, self.now()))
    }

    pub(crate) fn record_login_event(
        &self,
        principal: PrincipalId,
        tenant: TenantId,
        meta: &RequestMeta,
        success: bool,
    ) {
        let now = self.now();
        let entry = LoginHistoryEntry {
            at: now,
            ip: meta.ip.clone(),
            user_agent: meta.user_agent.clone(),
            device: meta.device.clone(),
            geolocation: meta.geolocation.clone(),
            success,
        };
        let data = serde_json::to_value(&entry).unwrap_or(Value::Null);
        let record = AuthRecord::new(
            KIND_LOGIN_EVENT,
            format!("{}:{}", now.unix_timestamp_nanos(), Uuid::now_v7()),
            data,
            now,
        )
        .tenant(tenant)
        .principal(principal)
        .expires(now + Duration::days(90));
        let _ = self.inner.store.insert(record);
        let _ = self.record_device_seen(principal, tenant, meta, success);
    }

    fn available_mfa_methods(&self, principal: PrincipalId) -> Vec<String> {
        let mut methods = Vec::new();
        if let Ok(Some(totp)) = self.inner.store.get(KIND_MFA_TOTP, &principal.to_string()) {
            if totp.data.get("confirmed").and_then(Value::as_bool) == Some(true) {
                methods.push("totp".to_string());
                if totp
                    .data
                    .get("recovery_hashes")
                    .and_then(Value::as_array)
                    .is_some_and(|hashes| !hashes.is_empty())
                {
                    methods.push("recovery".to_string());
                }
            }
        }
        let passkeys = self
            .inner
            .store
            .list(KIND_PASSKEY, None, Some(principal))
            .unwrap_or_default();
        if !passkeys.is_empty() {
            methods.push("passkey".to_string());
            methods.push("otp".to_string());
        }
        methods
    }

    fn create_mfa_ticket(
        &self,
        principal: PrincipalId,
        tenant: TenantId,
        remember: bool,
        mode: Option<String>,
        methods: &[String],
        meta: &RequestMeta,
    ) -> Result<String, AppError> {
        let now = self.now();
        let ticket = random_token(32);
        let key = sha256_hex(&ticket);
        let mut data = json!({
            "principal_id": principal,
            "tenant_id": tenant,
            "remember": remember,
            "mode": mode,
            "methods": methods,
            "attempts": 0,
            "ip": meta.ip,
            "user_agent": meta.user_agent,
        });
        if methods.iter().any(|m| m == "otp")
            || !methods.iter().any(|m| m == "totp" || m == "passkey")
        {
            if let Ok(Some(principal_row)) = self.inner.principals.by_id(principal) {
                if let Some(email) = principal_row.email {
                    let code = eghil_identity::generate_otp_code(6);
                    let code_hash = sha256_hex(&format!("mfa-otp:{ticket}:{code}"));
                    data["otp_hash"] = json!(code_hash);
                    data["otp_identifier"] = json!(email);
                    let _ = self.inner.notifier.send(OutboundMessage::Email {
                        to: email,
                        subject: "Your verification code".into(),
                        body: format!("Your verification code is {code}"),
                    });
                    if self.inner.config.expose_test_codes {
                        data["test_otp"] = json!(code);
                    }
                }
            }
        }
        let record = AuthRecord::new(KIND_MFA_TICKET, key, data, now)
            .tenant(tenant)
            .principal(principal)
            .expires(now + Duration::seconds(self.inner.config.mfa_ticket_ttl_secs));
        self.inner.store.insert(record)?;
        Ok(ticket)
    }

    pub(crate) fn mfa_ticket_record(&self, ticket: &str) -> Result<AuthRecord, AppError> {
        let key = sha256_hex(ticket);
        let record = self
            .inner
            .store
            .get(KIND_MFA_TICKET, &key)?
            .ok_or_else(invalid_token)?;
        if record.expired(self.now()) {
            return Err(invalid_token());
        }
        Ok(record)
    }

    pub(crate) fn complete_mfa_ticket(
        &self,
        ticket: &str,
        meta: &RequestMeta,
    ) -> Result<LoginOutcome, AppError> {
        let key = sha256_hex(ticket);
        let record = self.mfa_ticket_record(ticket)?;
        let principal_id: PrincipalId = serde_json::from_value(
            record
                .data
                .get("principal_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let tenant_id: TenantId = serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let remember = record
            .data
            .get("remember")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mode = record
            .data
            .get("mode")
            .and_then(Value::as_str)
            .map(str::to_string);
        // Atomically consume the ticket under the store lock.
        self.inner
            .store
            .update_with(KIND_MFA_TICKET, &key, &mut |row| {
                if row
                    .data
                    .get("consumed_at")
                    .and_then(Value::as_i64)
                    .is_some()
                    || row.expired(self.now())
                {
                    return Err(invalid_token());
                }
                row.data["consumed_at"] = json!(self.now().unix_timestamp());
                Ok(())
            })?;
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(invalid_token)?;
        if principal.status != PrincipalStatus::Active
            || self
                .inner
                .memberships
                .active_for(principal_id, tenant_id)?
                .is_none()
        {
            return Err(invalid_token());
        }
        let tokens = self.issue_login_tokens(
            &principal,
            tenant_id,
            mode.as_deref(),
            remember,
            "mfa",
            meta,
        )?;
        self.record_login_event(principal_id, tenant_id, meta, true);
        self.audit_event(
            AuthAuditEvent::new("auth.login.success", true)
                .principal(principal_id)
                .tenant(tenant_id)
                .meta(json!({ "method": "mfa", "risk_score": 0.0 })),
        );
        Ok(LoginOutcome {
            user: self.user_view(&principal, Some(tenant_id)),
            tokens: Some(tokens),
            requires_mfa: false,
            mfa_ticket: None,
            mfa_methods: Vec::new(),
        })
    }

    pub(crate) fn verify_mfa_ticket_totp(&self, ticket: &str, code: &str) -> Result<(), AppError> {
        let record = self.mfa_ticket_record(ticket)?;
        let principal_id: PrincipalId = serde_json::from_value(
            record
                .data
                .get("principal_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let totp = self
            .inner
            .store
            .get(KIND_MFA_TOTP, &principal_id.to_string())?
            .ok_or_else(invalid_token)?;
        if totp.data.get("confirmed").and_then(Value::as_bool) != Some(true) {
            return Err(invalid_token());
        }
        let sealed = totp.data.get("secret").ok_or_else(invalid_token)?;
        let envelope = crate::mfa::deserialize_sealed(sealed)?;
        let secret = crate::mfa::open_secret(&self.inner.config.sealing_key, &envelope)?;
        if verify_totp(&secret, code, 1)? {
            // Prevent replay of the same TOTP counter on the same factor.
            let now = self.now();
            let current_step = now.unix_timestamp().div_euclid(30);
            let last_step = totp
                .data
                .get("last_step")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            if current_step <= last_step {
                return Err(invalid_token());
            }
            let _ = self.inner.store.update_with(
                KIND_MFA_TOTP,
                &principal_id.to_string(),
                &mut |row| {
                    if let Some(obj) = row.data.as_object_mut() {
                        obj.insert("last_step".into(), json!(current_step));
                    }
                    Ok(())
                },
            );
            Ok(())
        } else {
            self.increment_mfa_attempt(&sha256_hex(ticket))?;
            Err(invalid_token())
        }
    }

    pub(crate) fn increment_mfa_attempt(&self, _key: &str) -> Result<(), AppError> {
        // Attempts are counted inside ticket verification; callers can inspect
        // the ticket record. Kept as a hook for rate-limited MFA paths.
        Ok(())
    }

    // ----------------------------------------------------------- token issue

    pub(crate) fn install_policy_snapshot(
        &self,
        principal: PrincipalId,
        tenant: TenantId,
    ) -> Result<(), AppError> {
        let Some(policy) = &self.inner.policy else {
            return Ok(());
        };
        if self
            .inner
            .memberships
            .active_for(principal, tenant)?
            .is_none()
        {
            return Err(AppError::denied("no active membership for this tenant"));
        }
        let mut capabilities: std::collections::BTreeSet<String> =
            self.inner.granted_capabilities.iter().cloned().collect();
        for role in self
            .roles_for_principal(tenant, principal)
            .unwrap_or_default()
        {
            capabilities.extend(role.permissions);
        }
        policy.install_snapshot(AccessSnapshot {
            principal_id: principal,
            tenant_id: tenant,
            membership_active: true,
            capabilities,
            capability_condition_sets: std::collections::BTreeMap::new(),
            valid_until: None,
            scope_paths: std::collections::BTreeSet::new(),
            authorization_revision: policy.revision(),
            feature_revision: policy.current_feature_revision(),
            module_revision: policy.current_module_revision(),
            computed_at: self.now(),
        });
        Ok(())
    }

    pub fn issue_login_tokens(
        &self,
        principal: &Principal,
        tenant: TenantId,
        mode: Option<&str>,
        remember: bool,
        auth_method: &str,
        meta: &RequestMeta,
    ) -> Result<IssuedTokens, AppError> {
        self.install_policy_snapshot(principal.id, tenant)?;
        let now = self.now();
        let family_id = Uuid::now_v7().to_string();
        let refresh_plain = random_token(32);
        let refresh_hash = sha256_hex(&refresh_plain);
        let scope = "openid profile email offline_access".to_string();
        let claims = JwtClaims {
            iss: self.inner.config.issuer.clone(),
            sub: principal.id.to_string(),
            aud: JwtAudience::One(self.inner.config.base_url.clone()),
            exp: now.unix_timestamp() + self.inner.config.access_ttl_secs,
            iat: now.unix_timestamp(),
            nbf: None,
            jti: Uuid::now_v7().to_string(),
            tenant: Some(tenant.to_string()),
            scope: Some(scope.clone()),
            sid: Some(family_id.clone()),
            nonce: None,
            azp: None,
            at_hash: None,
            auth_time: Some(now.unix_timestamp()),
            amr: Some(vec![auth_method.to_string()]),
            email: principal.email.clone(),
            email_verified: Some(principal.email_verified_at.is_some()),
            name: None,
            preferred_username: principal.email.clone().or(principal.phone.clone()),
            token_use: Some("access".into()),
            extra: Default::default(),
        };
        let access_token = self.jwt().sign(&claims)?;
        let refresh_expires = now + Duration::seconds(self.inner.config.refresh_ttl_secs);
        self.inner.store.insert(
            AuthRecord::new(
                KIND_REFRESH_FAMILY,
                family_id.clone(),
                json!({
                    "principal_id": principal.id,
                    "tenant_id": tenant,
                    "revoked_at": Value::Null,
                    "ip": meta.ip,
                    "user_agent": meta.user_agent,
                    "device": meta.device,
                    "geolocation": meta.geolocation,
                    "fingerprint": session_fingerprint(meta),
                    "created_at": now.unix_timestamp(),
                    "last_seen_at": now.unix_timestamp(),
                }),
                now,
            )
            .tenant(tenant)
            .principal(principal.id),
        )?;
        self.enforce_concurrent_sessions(tenant, principal.id, Some(&family_id))?;
        self.inner.store.insert(
            AuthRecord::new(
                KIND_REFRESH,
                refresh_hash.clone(),
                json!({
                    "family_id": family_id,
                    "principal_id": principal.id,
                    "tenant_id": tenant,
                    "scope": scope,
                    "client_id": Value::Null,
                    "auth_method": auth_method,
                    "created_at": now.unix_timestamp(),
                    "consumed_at": Value::Null,
                    "replaced_by": Value::Null,
                    "revoked_at": Value::Null,
                }),
                now,
            )
            .tenant(tenant)
            .principal(principal.id)
            .expires(refresh_expires),
        )?;

        let mut personal_access_token = None;
        let mut session_cookie = None;
        if mode == Some("token") || self.inner.sessions.is_none() {
            let issued = self.inner.tokens.issue_with_abilities(
                principal.id,
                TokenPurpose::Api,
                Duration::days(30),
                Some(format!("tenant:{tenant}")),
                self.inner.granted_capabilities.clone(),
            )?;
            personal_access_token = Some(issued.plaintext);
        }
        if let Some(kind) = mode {
            if kind != "token" && kind != "session" && kind != "session+token" {
                return Err(AppError::validation("mode must be 'token' or 'session'"));
            }
            if kind == "session+token" && personal_access_token.is_none() {
                let issued = self.inner.tokens.issue_with_abilities(
                    principal.id,
                    TokenPurpose::Api,
                    Duration::days(30),
                    Some(format!("tenant:{tenant}")),
                    self.inner.granted_capabilities.clone(),
                )?;
                personal_access_token = Some(issued.plaintext);
            }
        }
        if let Some(mw) = &self.inner.sessions {
            if mode != Some("token") {
                let session = mw.manager.start(principal.id, Some(tenant), now)?;
                if remember {
                    mw.manager.put(&session.id, "remember", json!(true))?;
                }
                let cookie = if remember {
                    mw.issue_cookie_with_max_age(&session, mw.manager.policy().remember_ttl)?
                } else {
                    mw.issue_cookie(&session)?
                };
                session_cookie = Some(
                    cookie
                        .to_str()
                        .map_err(|_| AppError::internal("session cookie encoding failed"))?
                        .to_string(),
                );
            }
        }
        Ok(IssuedTokens {
            access_token,
            refresh_token: refresh_plain,
            token_type: "Bearer".into(),
            expires_in: self.inner.config.access_ttl_secs,
            scope,
            personal_access_token,
            session_cookie,
        })
    }

    pub fn verify_access_token(
        &self,
        token: &str,
        expected_audience: Option<&str>,
    ) -> Result<JwtClaims, AppError> {
        let expected = expected_audience.unwrap_or(&self.inner.config.base_url);
        let claims = self.jwt().verify(token, Some(expected))?;
        if claims.token_use.as_deref() != Some("access") {
            return Err(invalid_token());
        }
        let Some(sid) = claims.sid.as_deref() else {
            return Err(invalid_token());
        };
        if !sid.starts_with("client:") && self.session_revoked(sid) {
            return Err(invalid_token());
        }
        Ok(claims)
    }

    pub fn verify_access_token_any_audience(&self, token: &str) -> Result<JwtClaims, AppError> {
        let claims = self.jwt().verify(token, None)?;
        if claims.token_use.as_deref() != Some("access") {
            return Err(invalid_token());
        }
        let Some(sid) = claims.sid.as_deref() else {
            return Err(invalid_token());
        };
        if !sid.starts_with("client:") && self.session_revoked(sid) {
            return Err(invalid_token());
        }
        Ok(claims)
    }

    pub fn verify_bearer_or_pat(&self, token: &str) -> Result<JwtClaims, AppError> {
        // JWT first; PATs are opaque hashed tokens verified by TokenService.
        match self.verify_access_token(token, None) {
            Ok(claims) => Ok(claims),
            Err(_) => {
                // A syntactically valid but revoked/expired JWT must not fall
                // through as a PAT lookup with a different (403) error class.
                // Every bearer rejection is the same 401 invalid-token answer.
                let auth_token = self
                    .inner
                    .tokens
                    .verify(TokenPurpose::Api, token)
                    .map_err(|_| invalid_token())?;
                let claims = JwtClaims {
                    iss: self.inner.config.issuer.clone(),
                    sub: auth_token.principal_id.to_string(),
                    aud: JwtAudience::One(self.inner.config.base_url.clone()),
                    exp: auth_token.expires_at.unix_timestamp(),
                    iat: auth_token.created_at.unix_timestamp(),
                    nbf: None,
                    jti: auth_token.id.to_string(),
                    tenant: auth_token
                        .label
                        .as_deref()
                        .and_then(|label| label.strip_prefix("tenant:"))
                        .map(str::to_string),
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
                    token_use: Some("access".into()),
                    extra: Default::default(),
                };
                Ok(claims)
            }
        }
    }

    pub fn session_revoked(&self, family_id: &str) -> bool {
        match self.inner.store.get(KIND_REFRESH_FAMILY, family_id) {
            Ok(Some(record)) => record
                .data
                .get("revoked_at")
                .is_some_and(|value| !value.is_null()),
            Ok(None) => true,
            Err(_) => true,
        }
    }

    // --------------------------------------------------------------- refresh

    /// Rotate a refresh token. A consumed token presented again means theft or
    /// replay: the entire family is revoked and the request fails closed.
    pub fn refresh(&self, refresh_plaintext: &str) -> Result<RefreshedTokens, AppError> {
        if refresh_plaintext.is_empty() || refresh_plaintext.len() > 512 {
            return Err(invalid_token());
        }
        let hash = sha256_hex(refresh_plaintext);
        let record = self
            .inner
            .store
            .get(KIND_REFRESH, &hash)?
            .ok_or_else(invalid_token)?;
        if record.expired(self.now()) {
            return Err(invalid_token());
        }
        let family_id = record
            .data
            .get("family_id")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?
            .to_string();
        if self.session_revoked(&family_id) {
            return Err(invalid_token());
        }
        let principal_id: PrincipalId = serde_json::from_value(
            record
                .data
                .get("principal_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let tenant: TenantId = serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let scope = record
            .data
            .get("scope")
            .and_then(Value::as_str)
            .unwrap_or("openid profile email offline_access")
            .to_string();
        let client_id = record
            .data
            .get("client_id")
            .and_then(Value::as_str)
            .map(str::to_string);
        let now = self.now();
        let new_plain = random_token(32);
        let new_hash = sha256_hex(&new_plain);
        let mut reuse_detected = false;
        let update = self
            .inner
            .store
            .update_with(KIND_REFRESH, &hash, &mut |row| {
                if row.expired(now) {
                    return Err(invalid_token());
                }
                if row
                    .data
                    .get("revoked_at")
                    .is_some_and(|value| !value.is_null())
                {
                    return Err(invalid_token());
                }
                if row
                    .data
                    .get("consumed_at")
                    .and_then(Value::as_i64)
                    .is_some()
                {
                    reuse_detected = true;
                    return Err(invalid_token());
                }
                row.data["consumed_at"] = json!(now.unix_timestamp());
                row.data["replaced_by"] = json!(new_hash);
                Ok(())
            });
        if let Err(error) = update {
            if reuse_detected {
                let _ = self.revoke_family(&family_id, "refresh_reuse");
                self.audit_event(
                    AuthAuditEvent::new("auth.token.refresh_reuse", false)
                        .principal(principal_id)
                        .tenant(tenant)
                        .meta(json!({ "family_id": family_id })),
                );
            }
            return Err(error);
        }
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(invalid_token)?;
        if principal.status != PrincipalStatus::Active
            || self
                .inner
                .memberships
                .active_for(principal_id, tenant)?
                .is_none()
        {
            let _ = self.revoke_family(&family_id, "principal_inactive");
            return Err(invalid_token());
        }
        let refresh_expires = now + Duration::seconds(self.inner.config.refresh_ttl_secs);
        self.inner.store.insert(
            AuthRecord::new(
                KIND_REFRESH,
                new_hash,
                json!({
                    "family_id": family_id,
                    "principal_id": principal_id,
                    "tenant_id": tenant,
                    "scope": scope,
                    "client_id": client_id,
                    "auth_method": "refresh",
                    "created_at": now.unix_timestamp(),
                    "consumed_at": Value::Null,
                    "replaced_by": Value::Null,
                    "revoked_at": Value::Null,
                }),
                now,
            )
            .tenant(tenant)
            .principal(principal_id)
            .expires(refresh_expires),
        )?;
        let audience = client_id
            .clone()
            .unwrap_or_else(|| self.inner.config.base_url.clone());
        let access_token =
            self.sign_access_for(&principal, tenant, &family_id, &scope, &audience, "refresh")?;
        self.audit_event(
            AuthAuditEvent::new("auth.token.refreshed", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "family_id": family_id })),
        );
        Ok(RefreshedTokens {
            access_token,
            refresh_token: new_plain,
            token_type: "Bearer".into(),
            expires_in: self.inner.config.access_ttl_secs,
            scope,
        })
    }

    pub(crate) fn sign_access_for(
        &self,
        principal: &Principal,
        tenant: TenantId,
        family_id: &str,
        scope: &str,
        audience: &str,
        auth_method: &str,
    ) -> Result<String, AppError> {
        let now = self.now();
        let claims = JwtClaims {
            iss: self.inner.config.issuer.clone(),
            sub: principal.id.to_string(),
            aud: JwtAudience::One(audience.to_string()),
            exp: now.unix_timestamp() + self.inner.config.access_ttl_secs,
            iat: now.unix_timestamp(),
            nbf: None,
            jti: Uuid::now_v7().to_string(),
            tenant: Some(tenant.to_string()),
            scope: Some(scope.to_string()),
            sid: Some(family_id.to_string()),
            nonce: None,
            azp: None,
            at_hash: None,
            auth_time: Some(now.unix_timestamp()),
            amr: Some(vec![auth_method.to_string()]),
            email: principal.email.clone(),
            email_verified: Some(principal.email_verified_at.is_some()),
            name: None,
            preferred_username: principal.email.clone().or(principal.phone.clone()),
            token_use: Some("access".into()),
            extra: Default::default(),
        };
        self.jwt().sign(&claims)
    }

    /// Revoke a refresh-token family (logout / token revocation).
    pub fn revoke_family(&self, family_id: &str, reason: &str) -> Result<(), AppError> {
        let now = self.now();
        let mut principal = None;
        let mut tenant = None;
        if let Ok(Some(family)) = self.inner.store.get(KIND_REFRESH_FAMILY, family_id) {
            if let Some(p) = family
                .data
                .get("principal_id")
                .cloned()
                .and_then(|v| serde_json::from_value::<PrincipalId>(v).ok())
            {
                principal = Some(p);
            }
            if let Some(t) = family
                .data
                .get("tenant_id")
                .cloned()
                .and_then(|v| serde_json::from_value::<TenantId>(v).ok())
            {
                tenant = Some(t);
            }
            let _ = self
                .inner
                .store
                .update_with(KIND_REFRESH_FAMILY, family_id, &mut |row| {
                    if row
                        .data
                        .get("revoked_at")
                        .is_none_or(|value| value.is_null())
                    {
                        row.data["revoked_at"] = json!(now.unix_timestamp());
                        row.data["revocation_reason"] = json!(reason);
                    }
                    Ok(())
                });
        }
        if let Ok(records) = self.inner.store.list(KIND_REFRESH, tenant, principal) {
            for record in records {
                if record.data.get("family_id").and_then(Value::as_str) == Some(family_id) {
                    let _ = self
                        .inner
                        .store
                        .update_with(KIND_REFRESH, &record.key, &mut |row| {
                            row.data["revoked_at"] = json!(now.unix_timestamp());
                            Ok(())
                        });
                }
            }
        }
        if let (Some(principal), Some(tenant)) = (principal, tenant) {
            self.audit_event(
                AuthAuditEvent::new("auth.session.revoked", true)
                    .principal(principal)
                    .tenant(tenant)
                    .meta(json!({ "family_id": family_id, "reason": reason })),
            );
        }
        Ok(())
    }

    pub fn revoke_refresh_token(&self, refresh_plaintext: &str) -> Result<(), AppError> {
        let hash = sha256_hex(refresh_plaintext);
        let Some(record) = self.inner.store.get(KIND_REFRESH, &hash)? else {
            return Ok(());
        };
        if let Some(family_id) = record.data.get("family_id").and_then(Value::as_str) {
            self.revoke_family(family_id, "token_revoked")?;
        }
        Ok(())
    }

    /// Logout one session family (and optionally a server session id).
    pub fn logout(
        &self,
        access_token: Option<&str>,
        refresh_token: Option<&str>,
        session_cookie: Option<&str>,
    ) -> Result<(), AppError> {
        let mut family_ids = Vec::new();
        if let Some(token) = access_token {
            if let Ok(claims) = self.verify_access_token(token, None) {
                if let Some(sid) = claims.sid {
                    family_ids.push(sid);
                }
            }
        }
        if let Some(token) = refresh_token {
            let hash = sha256_hex(token);
            if let Some(record) = self.inner.store.get(KIND_REFRESH, &hash)? {
                if let Some(family) = record.data.get("family_id").and_then(Value::as_str) {
                    family_ids.push(family.to_string());
                }
            }
        }
        for family in family_ids {
            self.revoke_family(&family, "logout")?;
        }
        if let (Some(cookie), Some(mw)) = (session_cookie, &self.inner.sessions) {
            if let Some(id) = eghil_http::parse_session_cookie(cookie, &mw.secret) {
                let _ = mw.manager.destroy(&id);
            }
        }
        Ok(())
    }

    /// Revoke every active session/token for a principal (password reset,
    /// account suspension, admin "logout all").
    pub fn logout_all(&self, principal: PrincipalId) -> Result<(), AppError> {
        let families = self
            .inner
            .store
            .list(KIND_REFRESH_FAMILY, None, Some(principal))?;
        for family in families {
            self.revoke_family(&family.key, "logout_all")?;
        }
        if let Some(mw) = &self.inner.sessions {
            let _ = mw.manager.store().delete_principal_sessions(principal);
        }
        if let Ok(tokens) = self.inner.tokens.list(principal) {
            for token in tokens {
                let _ = self.inner.tokens.revoke(token.id);
            }
        }
        Ok(())
    }

    // -------------------------------------------------- verification & reset

    pub fn resend_email_verification(
        &self,
        principal_id: PrincipalId,
    ) -> Result<Option<String>, AppError> {
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        let Some(email) = principal.email else {
            return Err(AppError::validation("principal has no email address"));
        };
        if principal.email_verified_at.is_some() {
            return Ok(None);
        }
        let issued = self.inner.tokens.issue(
            principal.id,
            TokenPurpose::Verify,
            Duration::minutes(60),
            Some("email".into()),
        )?;
        let link = format!(
            "{}/auth/verify/email?token={}",
            self.inner.config.base_url.trim_end_matches('/'),
            issued.plaintext
        );
        let tenant = principal_tenant_or_default(self, principal_id);
        let body = self.render_email_template(
            tenant,
            "verify_email",
            &json!({
                "link": link,
                "token": issued.plaintext,
                "email": email,
                "tenant_name": self.inner.config.rp_name,
            }),
        );
        self.inner.notifier.send(OutboundMessage::Email {
            to: email,
            subject: "Verify your email".into(),
            body,
        })?;
        Ok(self
            .inner
            .config
            .expose_test_codes
            .then_some(issued.plaintext))
    }

    pub fn verify_contact_token(&self, token: &str) -> Result<PrincipalId, AppError> {
        let consumed = self
            .inner
            .tokens
            .consume(TokenPurpose::Verify, token)
            .map_err(|_| invalid_token())?;
        let principal_id = consumed.principal_id;
        if consumed.label.as_deref() == Some("phone") {
            let now = self.now();
            let key = principal_id.to_string();
            let record = AuthRecord::new(
                KIND_PHONE_VERIFIED,
                key.clone(),
                json!({ "verified": true, "verified_at": now.unix_timestamp() }),
                now,
            )
            .principal(principal_id);
            if self.inner.store.get(KIND_PHONE_VERIFIED, &key)?.is_some() {
                self.inner
                    .store
                    .update_with(KIND_PHONE_VERIFIED, &key, &mut |row| {
                        row.data = json!({ "verified": true, "verified_at": now.unix_timestamp() });
                        Ok(())
                    })?;
            } else {
                self.inner.store.insert(record)?;
            }
        } else {
            self.inner.principals.mark_email_verified(principal_id)?;
        }
        self.audit_event(
            AuthAuditEvent::new("auth.contact.verified", true).principal(principal_id),
        );
        Ok(principal_id)
    }

    pub fn request_password_reset(
        &self,
        email: &str,
    ) -> Result<PasswordResetRequestOutcome, AppError> {
        let email = self.validate_email(email)?;
        if let Some(principal) = self.inner.principals.by_email(&email)? {
            if principal.status == PrincipalStatus::Active {
                let issued = self.inner.tokens.issue(
                    principal.id,
                    TokenPurpose::Reset,
                    Duration::minutes(30),
                    Some("password_reset".into()),
                )?;
                let link = format!(
                    "{}/auth/password-reset/complete?token={}",
                    self.inner.config.base_url.trim_end_matches('/'),
                    issued.plaintext
                );
                let tenant = principal_tenant_or_default(self, principal.id);
                let body = self.render_email_template(
                    tenant,
                    "password_reset",
                    &json!({
                        "link": link,
                        "token": issued.plaintext,
                        "email": email,
                        "tenant_name": self.inner.config.rp_name,
                    }),
                );
                self.inner.notifier.send(OutboundMessage::Email {
                    to: email,
                    subject: "Reset your password".into(),
                    body,
                })?;
                self.audit_event(
                    AuthAuditEvent::new("auth.password.reset_requested", true)
                        .principal(principal.id),
                );
                return Ok(PasswordResetRequestOutcome {
                    sent: true,
                    token: self
                        .inner
                        .config
                        .expose_test_codes
                        .then_some(issued.plaintext),
                });
            }
        }
        // Uniform response for unknown addresses (no enumeration oracle).
        Ok(PasswordResetRequestOutcome {
            sent: true,
            token: None,
        })
    }

    pub fn complete_password_reset(
        &self,
        token: &str,
        new_password: &str,
    ) -> Result<PrincipalId, AppError> {
        let consumed = self
            .inner
            .tokens
            .consume(TokenPurpose::Reset, token)
            .map_err(|_| invalid_token())?;
        let principal_id = consumed.principal_id;
        let tenant = self.inner.default_tenant.filter(|tenant| {
            self.inner
                .memberships
                .find(principal_id, *tenant)
                .ok()
                .flatten()
                .is_some()
        });
        let principal = self.inner.principals.by_id(principal_id)?;
        let personal = self.password_personal_info(principal.as_ref());
        self.validate_password_with_policy(new_password, tenant, &personal)?;
        let policy = self.password_policy(tenant);
        self.check_password_history(principal_id, &policy, new_password)?;
        let old_hash = self
            .inner
            .credentials
            .password_for(principal_id)?
            .map(|credential| credential.secret_hash.expose().to_string());
        let hash = self.hash_password_value(new_password)?;
        if self.inner.credentials.password_for(principal_id)?.is_some() {
            self.inner
                .credentials
                .replace_password_hash(principal_id, CredentialValue::new(hash))?;
        } else {
            self.inner.credentials.create(Credential {
                id: Uuid::now_v7(),
                principal_id,
                kind: CredentialKind::PasswordArgon2,
                secret_hash: CredentialValue::new(hash),
                created_at: self.now(),
                expires_at: None,
            })?;
        }
        self.record_password_history(principal_id, old_hash.as_deref(), tenant)?;
        self.logout_all(principal_id)?;
        self.audit_event(AuthAuditEvent::new("auth.password.reset", true).principal(principal_id));
        Ok(principal_id)
    }

    pub fn change_password(
        &self,
        principal_id: PrincipalId,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), AppError> {
        self.change_password_scoped(principal_id, None, current_password, new_password)
    }

    pub fn change_password_scoped(
        &self,
        principal_id: PrincipalId,
        tenant: Option<TenantId>,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), AppError> {
        let tenant = tenant.or_else(|| {
            self.inner.default_tenant.filter(|tenant| {
                self.inner
                    .memberships
                    .find(principal_id, *tenant)
                    .ok()
                    .flatten()
                    .is_some()
            })
        });
        let principal = self.inner.principals.by_id(principal_id)?;
        let personal = self.password_personal_info(principal.as_ref());
        self.validate_password_with_policy(new_password, tenant, &personal)?;
        let policy = self.password_policy(tenant);
        let credential = self
            .inner
            .credentials
            .password_for(principal_id)?
            .ok_or_else(|| AppError::validation("account has no password credential"))?;
        if !verify_credential(&credential, &CredentialValue::new(current_password)).unwrap_or(false)
        {
            return Err(invalid_credentials());
        }
        self.check_password_history(principal_id, &policy, new_password)?;
        if let Some(tenant) = tenant {
            self.enforce_hooks(
                tenant,
                "pre_password_change",
                &json!({ "event": "password_change", "principal_id": principal_id, "tenant_id": tenant }),
            )?;
        }
        let old_hash = credential.secret_hash.expose().to_string();
        let hash = self.hash_password_value(new_password)?;
        self.inner
            .credentials
            .replace_password_hash(principal_id, CredentialValue::new(hash))?;
        self.record_password_history(principal_id, Some(&old_hash), tenant)?;
        self.logout_all(principal_id)?;
        if let Some(tenant) = tenant {
            let _ = self.run_hook_phase(
                Some(tenant),
                "post_password_change",
                &json!({ "event": "password_change", "principal_id": principal_id, "tenant_id": tenant }),
            );
        }
        self.audit_event(
            AuthAuditEvent::new("auth.password.changed", true).principal(principal_id),
        );
        Ok(())
    }

    pub fn verify_password_for_confirm(
        &self,
        principal_id: PrincipalId,
        password: &str,
    ) -> Result<bool, AppError> {
        let Some(credential) = self.inner.credentials.password_for(principal_id)? else {
            return Ok(false);
        };
        Ok(verify_credential(&credential, &CredentialValue::new(password)).unwrap_or(false))
    }

    // ------------------------------------------------------- lazy/profile

    pub fn lazy_register(
        &self,
        identifier: &str,
        tenant_raw: Option<&str>,
    ) -> Result<(UserView, bool), AppError> {
        if !self.inner.config.lazy_registration {
            return Err(AppError::denied("lazy registration is disabled"));
        }
        let (kind, normalized) = self.detect_identifier(identifier)?;
        let tenant = self.resolve_tenant(tenant_raw)?;
        let existing = self.find_principal_by_identifier(&normalized)?;
        if let Some(principal) = existing {
            if self
                .inner
                .memberships
                .active_for(principal.id, tenant)?
                .is_none()
            {
                self.inner.memberships.grant(Membership {
                    id: MembershipId::new(),
                    principal_id: principal.id,
                    tenant_id: tenant,
                    status: MembershipStatus::Active,
                    joined_at: self.now(),
                })?;
            }
            return Ok((self.user_view(&principal, Some(tenant)), false));
        }
        let now = self.now();
        let principal = Principal {
            id: PrincipalId::new(),
            status: PrincipalStatus::Active,
            email: (kind == "email").then_some(normalized.clone()),
            phone: (kind == "phone").then_some(normalized.clone()),
            email_verified_at: None,
            created_at: now,
        };
        let principal = self.inner.principals.create(principal)?;
        self.inner.memberships.grant(Membership {
            id: MembershipId::new(),
            principal_id: principal.id,
            tenant_id: tenant,
            status: MembershipStatus::Active,
            joined_at: now,
        })?;
        self.inner.store.insert(
            AuthRecord::new(
                KIND_PROFILE,
                principal.id.to_string(),
                json!({ "is_profile_complete": false }),
                now,
            )
            .tenant(tenant)
            .principal(principal.id),
        )?;
        self.audit_event(
            AuthAuditEvent::new("auth.lazy_registration", true)
                .principal(principal.id)
                .tenant(tenant),
        );
        Ok((self.user_view(&principal, Some(tenant)), true))
    }

    pub fn complete_profile(
        &self,
        principal_id: PrincipalId,
        tenant: Option<TenantId>,
        password: Option<&str>,
        profile: Value,
    ) -> Result<UserView, AppError> {
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        if let Some(password) = password {
            self.validate_password(password)?;
            let hash = self.hash_password_value(password)?;
            if self.inner.credentials.password_for(principal_id)?.is_some() {
                self.inner
                    .credentials
                    .replace_password_hash(principal_id, CredentialValue::new(hash))?;
            } else {
                self.inner.credentials.create(Credential {
                    id: Uuid::now_v7(),
                    principal_id,
                    kind: CredentialKind::PasswordArgon2,
                    secret_hash: CredentialValue::new(hash),
                    created_at: self.now(),
                    expires_at: None,
                })?;
            }
        }
        let mut merged = self
            .inner
            .store
            .get(KIND_PROFILE, &principal_id.to_string())?
            .map(|record| record.data)
            .unwrap_or_else(|| json!({}));
        if !merged.is_object() {
            merged = json!({});
        }
        if let (Some(target), Value::Object(source)) = (merged.as_object_mut(), profile) {
            for (key, value) in source {
                target.insert(key, value);
            }
            target.insert("is_profile_complete".into(), json!(true));
        }
        let now = self.now();
        let key = principal_id.to_string();
        if self.inner.store.get(KIND_PROFILE, &key)?.is_some() {
            self.inner
                .store
                .update_with(KIND_PROFILE, &key, &mut |row| {
                    row.data = merged.clone();
                    Ok(())
                })?;
        } else {
            let mut record =
                AuthRecord::new(KIND_PROFILE, key, merged, now).principal(principal_id);
            if let Some(tenant) = tenant {
                record = record.tenant(tenant);
            }
            self.inner.store.insert(record)?;
        }
        self.audit_event(
            AuthAuditEvent::new("auth.profile.completed", true).principal(principal_id),
        );
        Ok(self.user_view(&principal, tenant))
    }

    pub fn update_profile(
        &self,
        principal_id: PrincipalId,
        tenant: Option<TenantId>,
        profile: Value,
    ) -> Result<UserView, AppError> {
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        let mut merged = self
            .inner
            .store
            .get(KIND_PROFILE, &principal_id.to_string())?
            .map(|record| record.data)
            .unwrap_or_else(|| json!({ "is_profile_complete": true }));
        if !merged.is_object() {
            merged = json!({ "is_profile_complete": true });
        }
        if let (Some(target), Value::Object(source)) = (merged.as_object_mut(), profile) {
            for (key, value) in source {
                if key != "is_profile_complete" {
                    target.insert(key, value);
                }
            }
        }
        let key = principal_id.to_string();
        if self.inner.store.get(KIND_PROFILE, &key)?.is_some() {
            self.inner
                .store
                .update_with(KIND_PROFILE, &key, &mut |row| {
                    row.data = merged.clone();
                    Ok(())
                })?;
        } else {
            let mut record =
                AuthRecord::new(KIND_PROFILE, key, merged, self.now()).principal(principal_id);
            if let Some(tenant) = tenant {
                record = record.tenant(tenant);
            }
            self.inner.store.insert(record)?;
        }
        Ok(self.user_view(&principal, tenant))
    }

    // ------------------------------------------------------------ OTP / magic

    pub fn request_otp(
        &self,
        identifier: &str,
        tenant_raw: Option<&str>,
        purpose: &str,
        delivery_method: Option<&str>,
    ) -> Result<OtpRequestOutcome, AppError> {
        let (kind, normalized) = self.detect_identifier(identifier)?;
        let tenant = self.resolve_tenant(tenant_raw)?;
        let purpose = match purpose {
            "registration" | "login" | "email_verification" | "phone_verification"
            | "password_reset" => purpose.to_string(),
            _ => return Err(AppError::validation("invalid OTP purpose")),
        };
        let method = match delivery_method.unwrap_or(if kind == "email" { "email" } else { "sms" })
        {
            "email" => "email",
            "phone" | "sms" => "sms",
            other => {
                return Err(AppError::validation(format!(
                    "invalid delivery method {other}"
                )))
            }
        };
        if (kind == "email" && method != "email") || (kind == "phone" && method != "sms") {
            return Err(AppError::validation(
                "delivery method does not match identifier type",
            ));
        }
        let existing = self.find_principal_by_identifier(&normalized)?;
        let now = self.now();
        let session_id = Uuid::now_v7();
        let code = eghil_identity::generate_otp_code(6);
        let code_hash = sha256_hex(&format!("otp:{session_id}:{code}"));
        let expires_at = now + Duration::seconds(self.inner.config.challenge_ttl_secs);
        let mut record = AuthRecord::new(
            KIND_OTP,
            session_id.to_string(),
            json!({
                "identifier": normalized,
                "identifier_type": kind,
                "purpose": purpose,
                "delivery_method": method,
                "code_hash": code_hash,
                "attempts": 0,
                "max_attempts": 5u32,
                "consumed_at": Value::Null,
                "verified": false,
                "tenant_id": tenant,
                "user_id": existing.as_ref().map(|p| p.id),
            }),
            now,
        )
        .tenant(tenant)
        .expires(expires_at);
        if let Some(principal) = &existing {
            record = record.principal(principal.id);
        }
        self.inner.store.insert(record)?;
        let body = format!(
            "Your one-time code is {code}. It expires in {} seconds.",
            self.inner.config.challenge_ttl_secs
        );
        match method {
            "email" => {
                let body = self.render_email_template(
                    tenant,
                    "otp",
                    &json!({
                        "code": code,
                        "email": normalized,
                        "tenant_name": self.inner.config.rp_name,
                    }),
                );
                self.inner.notifier.send(OutboundMessage::Email {
                    to: normalized.clone(),
                    subject: "Your verification code".into(),
                    body,
                })?
            }
            _ => self.inner.notifier.send(OutboundMessage::Sms {
                to: normalized.clone(),
                body,
            })?,
        }
        self.audit_event(
            AuthAuditEvent::new("auth.otp.requested", true)
                .tenant(tenant)
                .meta(json!({ "purpose": purpose, "session_id": session_id })),
        );
        Ok(OtpRequestOutcome {
            session_id,
            sent_to: mask_identifier(&normalized, &kind),
            delivery_method: method.to_string(),
            expires_at,
            retry_after_seconds: 30,
            code: self.inner.config.expose_test_codes.then_some(code),
        })
    }

    pub fn verify_otp(
        &self,
        session_id: Uuid,
        code: &str,
        meta: &RequestMeta,
        for_login: bool,
    ) -> Result<OtpVerifyOutcome, AppError> {
        let key = session_id.to_string();
        let now = self.now();
        let mut code_ok = false;
        let mut attempts_exceeded = false;
        self.inner
            .store
            .update_with(KIND_OTP, &key, &mut |row| {
                if row.expired(now)
                    || row
                        .data
                        .get("consumed_at")
                        .is_some_and(|value| !value.is_null())
                {
                    return Err(invalid_token());
                }
                let attempts = row
                    .data
                    .get("attempts")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let max = row
                    .data
                    .get("max_attempts")
                    .and_then(Value::as_u64)
                    .unwrap_or(5);
                if attempts >= max {
                    attempts_exceeded = true;
                    return Err(invalid_token());
                }
                let expected = row
                    .data
                    .get("code_hash")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let candidate = sha256_hex(&format!("otp:{session_id}:{}", code.trim()));
                if crate::mfa::constant_time_eq(expected.as_bytes(), candidate.as_bytes()) {
                    code_ok = true;
                    row.data["verified"] = json!(true);
                    row.data["consumed_at"] = json!(now.unix_timestamp());
                    Ok(())
                } else {
                    row.data["attempts"] = json!(attempts + 1);
                    Ok(())
                }
            })
            .map_err(|error| {
                if attempts_exceeded {
                    invalid_token()
                } else {
                    error
                }
            })?;
        let record = self
            .inner
            .store
            .get(KIND_OTP, &key)?
            .ok_or_else(invalid_token)?;
        if !code_ok {
            let _ = record;
            return Ok(OtpVerifyOutcome {
                verified: false,
                message: "Invalid OTP code".into(),
                user_id: record_principal(&self.inner.store, KIND_OTP, &key),
                tokens: None,
                is_new_user: false,
                is_profile_complete: true,
            });
        }
        let identifier = record
            .data
            .get("identifier")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?
            .to_string();
        let identifier_type = record
            .data
            .get("identifier_type")
            .and_then(Value::as_str)
            .unwrap_or("email");
        let purpose = record
            .data
            .get("purpose")
            .and_then(Value::as_str)
            .unwrap_or("login")
            .to_string();
        let tenant: TenantId = serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        // Mark contact verified for verification/registration purposes.
        let mut principal = self.find_principal_by_identifier(&identifier)?;
        let mut is_new_user = false;
        if purpose == "registration" || purpose == "login" || for_login {
            if principal.is_none() {
                if !self.inner.config.lazy_registration && purpose != "registration" {
                    return Err(AppError::not_found("account"));
                }
                is_new_user = true;
                let created = Principal {
                    id: PrincipalId::new(),
                    status: PrincipalStatus::Active,
                    email: (identifier_type == "email").then_some(identifier.clone()),
                    phone: (identifier_type == "phone").then_some(identifier.clone()),
                    email_verified_at: None,
                    created_at: now,
                };
                let created = self.inner.principals.create(created)?;
                self.inner.memberships.grant(Membership {
                    id: MembershipId::new(),
                    principal_id: created.id,
                    tenant_id: tenant,
                    status: MembershipStatus::Active,
                    joined_at: now,
                })?;
                self.inner.store.insert(
                    AuthRecord::new(
                        KIND_PROFILE,
                        created.id.to_string(),
                        json!({ "is_profile_complete": false }),
                        now,
                    )
                    .tenant(tenant)
                    .principal(created.id),
                )?;
                principal = Some(created);
            } else if let Some(existing) = &principal {
                if self
                    .inner
                    .memberships
                    .active_for(existing.id, tenant)?
                    .is_none()
                {
                    return Err(AppError::denied("no active membership for this tenant"));
                }
            }
        }
        let principal = principal.ok_or_else(invalid_token)?;
        if identifier_type == "email" {
            self.inner.principals.mark_email_verified(principal.id)?;
        } else {
            let record = AuthRecord::new(
                KIND_PHONE_VERIFIED,
                principal.id.to_string(),
                json!({ "verified": true, "verified_at": now.unix_timestamp() }),
                now,
            )
            .principal(principal.id);
            if self
                .inner
                .store
                .get(KIND_PHONE_VERIFIED, &principal.id.to_string())?
                .is_some()
            {
                let _ = self.inner.store.update_with(
                    KIND_PHONE_VERIFIED,
                    &principal.id.to_string(),
                    &mut |row| {
                        row.data = json!({ "verified": true, "verified_at": now.unix_timestamp() });
                        Ok(())
                    },
                );
            } else {
                let _ = self.inner.store.insert(record);
            }
        }
        let profile_complete = self
            .inner
            .store
            .get(KIND_PROFILE, &principal.id.to_string())?
            .and_then(|r| r.data.get("is_profile_complete").and_then(Value::as_bool))
            .unwrap_or(true);
        let tokens = if for_login || purpose == "login" || purpose == "registration" {
            if self
                .inner
                .memberships
                .active_for(principal.id, tenant)?
                .is_none()
                && purpose == "registration"
            {
                let _ = self.inner.memberships.grant(Membership {
                    id: MembershipId::new(),
                    principal_id: principal.id,
                    tenant_id: tenant,
                    status: MembershipStatus::Active,
                    joined_at: now,
                });
            }
            Some(self.issue_login_tokens(&principal, tenant, None, false, "otp", meta)?)
        } else {
            None
        };
        if tokens.is_some() {
            self.record_login_event(principal.id, tenant, meta, true);
        }
        self.audit_event(
            AuthAuditEvent::new("auth.otp.verified", true)
                .principal(principal.id)
                .tenant(tenant)
                .meta(json!({ "purpose": purpose })),
        );
        Ok(OtpVerifyOutcome {
            verified: true,
            message: "OTP verified successfully".into(),
            user_id: Some(principal.id),
            tokens,
            is_new_user,
            is_profile_complete: profile_complete,
        })
    }

    pub fn request_magic_link(
        &self,
        identifier: &str,
        tenant_raw: Option<&str>,
    ) -> Result<PasswordResetRequestOutcome, AppError> {
        let (kind, normalized) = self.detect_identifier(identifier)?;
        let tenant = self.resolve_tenant(tenant_raw)?;
        let token = random_token(32);
        let now = self.now();
        let record = AuthRecord::new(
            KIND_MAGIC_LINK,
            sha256_hex(&token),
            json!({ "identifier": normalized, "identifier_type": kind, "tenant_id": tenant }),
            now,
        )
        .tenant(tenant)
        .expires(now + Duration::seconds(self.inner.config.challenge_ttl_secs));
        self.inner.store.insert(record)?;
        let link = format!(
            "{}/auth/magic-link/consume?token={token}",
            self.inner.config.base_url.trim_end_matches('/')
        );
        match kind.as_str() {
            "email" => {
                let body = self.render_email_template(
                    tenant,
                    "magic_link",
                    &json!({
                        "link": link,
                        "email": normalized,
                        "tenant_name": self.inner.config.rp_name,
                    }),
                );
                self.inner.notifier.send(OutboundMessage::Email {
                    to: normalized,
                    subject: "Your sign-in link".into(),
                    body,
                })?
            }
            _ => self.inner.notifier.send(OutboundMessage::Sms {
                to: normalized,
                body: format!("Sign in with this one-time link: {link}"),
            })?,
        }
        Ok(PasswordResetRequestOutcome {
            sent: true,
            token: self.inner.config.expose_test_codes.then_some(token),
        })
    }

    pub fn consume_magic_link(
        &self,
        token: &str,
        meta: &RequestMeta,
    ) -> Result<OtpVerifyOutcome, AppError> {
        let key = sha256_hex(token);
        let now = self.now();
        let record = self
            .inner
            .store
            .update_with(KIND_MAGIC_LINK, &key, &mut |row| {
                if row.expired(now)
                    || row
                        .data
                        .get("consumed_at")
                        .is_some_and(|value| !value.is_null())
                {
                    return Err(invalid_token());
                }
                row.data["consumed_at"] = json!(now.unix_timestamp());
                Ok(())
            })
            .map_err(|error| {
                if matches!(error.code.as_str(), "KSN_NOT_FOUND") {
                    invalid_token()
                } else {
                    error
                }
            })?;
        let identifier = record
            .data
            .get("identifier")
            .and_then(Value::as_str)
            .ok_or_else(invalid_token)?
            .to_string();
        let tenant: TenantId = serde_json::from_value(
            record
                .data
                .get("tenant_id")
                .cloned()
                .ok_or_else(invalid_token)?,
        )
        .map_err(|_| invalid_token())?;
        let (user, created) =
            if let Some(principal) = self.find_principal_by_identifier(&identifier)? {
                if self
                    .inner
                    .memberships
                    .active_for(principal.id, tenant)?
                    .is_none()
                {
                    return Err(AppError::denied("no active membership for this tenant"));
                }
                (self.user_view(&principal, Some(tenant)), false)
            } else if self.inner.config.lazy_registration {
                self.lazy_register(&identifier, Some(&tenant.to_string()))?
            } else {
                return Err(AppError::not_found("account"));
            };
        let principal = self
            .inner
            .principals
            .by_id(user.id)?
            .ok_or_else(invalid_token)?;
        let tokens =
            self.issue_login_tokens(&principal, tenant, None, false, "magic_link", meta)?;
        self.record_login_event(principal.id, tenant, meta, true);
        self.audit_event(
            AuthAuditEvent::new("auth.magic_link.consumed", true)
                .principal(principal.id)
                .tenant(tenant),
        );
        Ok(OtpVerifyOutcome {
            verified: true,
            message: "signed in".into(),
            user_id: Some(principal.id),
            tokens: Some(tokens),
            is_new_user: created,
            is_profile_complete: user.profile_complete,
        })
    }

    // --------------------------------------------------------- admin user ops

    pub fn set_principal_status(
        &self,
        principal_id: PrincipalId,
        status: PrincipalStatus,
    ) -> Result<UserView, AppError> {
        self.set_principal_status_scoped(principal_id, status, None)
    }

    pub(crate) fn set_principal_status_scoped(
        &self,
        principal_id: PrincipalId,
        status: PrincipalStatus,
        tenant: Option<TenantId>,
    ) -> Result<UserView, AppError> {
        self.inner.principals.update_status(principal_id, status)?;
        if status != PrincipalStatus::Active {
            self.logout_all(principal_id)?;
        }
        let principal = self
            .inner
            .principals
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("principal"))?;
        let mut event = AuthAuditEvent::new("auth.admin.principal_status", true)
            .principal(principal_id)
            .meta(json!({ "status": status }));
        if let Some(tenant) = tenant {
            event = event.tenant(tenant);
        }
        self.audit_event(event);
        Ok(self.user_view(&principal, tenant))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RefreshedTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub scope: String,
}

fn record_principal(store: &Arc<dyn AuthStore>, kind: &str, key: &str) -> Option<PrincipalId> {
    store
        .get(kind, key)
        .ok()
        .flatten()
        .and_then(|record| record.principal_id)
}

pub fn mask_identifier(value: &str, kind: &str) -> String {
    if kind == "email" {
        if let Some((local, domain)) = value.split_once('@') {
            let chars: Vec<char> = local.chars().collect();
            if chars.len() <= 3 {
                return format!("{}****@{domain}", chars.first().copied().unwrap_or('*'));
            }
            let first: String = chars.iter().take(2).collect();
            let last = chars.last().copied().unwrap_or('*');
            return format!("{first}****{last}@{domain}");
        }
    }
    let chars: Vec<char> = value.chars().collect();
    if chars.len() > 6 {
        let head: String = chars.iter().take(3).collect();
        let tail: String = chars
            .iter()
            .rev()
            .take(3)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        format!("{head}****{tail}")
    } else {
        value.to_string()
    }
}

fn session_fingerprint(meta: &RequestMeta) -> String {
    sha256_hex(
        format!(
            "{}|{}|{}",
            meta.user_agent.as_deref().unwrap_or(""),
            meta.device.as_deref().unwrap_or(""),
            meta.geolocation.as_deref().unwrap_or("")
        )
        .as_str(),
    )
}

fn principal_tenant_or_default(service: &AuthService, principal_id: PrincipalId) -> TenantId {
    service
        .default_tenant()
        .filter(|tenant| {
            service
                .memberships()
                .find(principal_id, *tenant)
                .ok()
                .flatten()
                .is_some()
        })
        .unwrap_or_else(TenantId::new)
}
