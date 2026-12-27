//! Enterprise controls: tenant lifecycle/settings/branding/custom domains,
//! ABAC policy engine with simulation, sudo mode, trusted devices, session
//! governance and dynamic role support.

use std::collections::BTreeMap;

use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::AuthAuditEvent;
use crate::mfa::sha256_hex;
use crate::service::{
    AuthService, RequestMeta, KIND_ABAC_POLICY, KIND_AUDIT_EVENT, KIND_DEVICE, KIND_REFRESH_FAMILY,
    KIND_SUDO, KIND_TENANT, KIND_TENANT_DOMAIN, KIND_TENANT_SETTINGS,
};
use crate::store::AuthRecord;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TenantView {
    pub id: TenantId,
    pub name: String,
    pub slug: String,
    pub status: String,
    #[serde(default)]
    pub parent_tenant_id: Option<TenantId>,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TenantSettings {
    pub display_name: Option<String>,
    pub logo_url: Option<String>,
    pub primary_color: String,
    pub secondary_color: String,
    pub accent_color: String,
    pub support_email: Option<String>,
    pub custom_domain: Option<String>,
    pub email_templates: BTreeMap<String, String>,
    pub max_concurrent_sessions: Option<usize>,
    pub require_mfa_for_privileged: bool,
    pub registration_open: Option<bool>,
    pub allowed_email_domains: Vec<String>,
}

impl Default for TenantSettings {
    fn default() -> Self {
        Self {
            display_name: None,
            logo_url: None,
            primary_color: "#2563eb".into(),
            secondary_color: "#0f172a".into(),
            accent_color: "#38bdf8".into(),
            support_email: None,
            custom_domain: None,
            email_templates: BTreeMap::new(),
            max_concurrent_sessions: None,
            require_mfa_for_privileged: false,
            registration_open: None,
            allowed_email_domains: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PolicyCondition {
    pub attribute: String,
    pub operator: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbacPolicy {
    pub id: String,
    pub tenant_id: TenantId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub effect: String,
    pub permissions: Vec<String>,
    #[serde(default)]
    pub conditions: Vec<PolicyCondition>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_active")]
    pub active: bool,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
}

fn default_active() -> bool {
    true
}

fn validate_slug(slug: &str) -> Result<String, AppError> {
    let slug = slug.trim().to_ascii_lowercase();
    if slug.is_empty()
        || slug.len() > 96
        || slug.starts_with('-')
        || slug.ends_with('-')
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(AppError::validation(
            "tenant slug must match [a-z0-9_-]{1,96} and not start/end with '-'",
        ));
    }
    Ok(slug)
}

fn validate_domain(domain: &str) -> Result<String, AppError> {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() || domain.len() > 253 || !domain.contains('.') {
        return Err(AppError::validation("domain must be a valid hostname"));
    }
    for label in domain.split('.') {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(AppError::validation("domain label is invalid"));
        }
    }
    Ok(domain)
}

fn validate_color(name: &str, value: &str) -> Result<(), AppError> {
    let valid = value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::validation(format!(
            "{name} must be a #RRGGBB color"
        )));
    }
    Ok(())
}

impl AuthService {
    // ------------------------------------------------------------- tenants

    fn tenant_from_record(record: &AuthRecord) -> Result<TenantView, AppError> {
        serde_json::from_value(record.data.clone())
            .map_err(|_| AppError::internal("tenant record is corrupt"))
    }

    pub fn create_tenant(
        &self,
        name: &str,
        slug: &str,
        parent_tenant_id: Option<TenantId>,
    ) -> Result<TenantView, AppError> {
        let name = name.trim();
        if name.is_empty() || name.len() > 160 || name.chars().any(char::is_control) {
            return Err(AppError::validation("tenant name is invalid"));
        }
        let slug = validate_slug(slug)?;
        if self
            .store()
            .list(KIND_TENANT, None, None)?
            .iter()
            .any(|record| record.data.get("slug").and_then(Value::as_str) == Some(slug.as_str()))
        {
            return Err(AppError::conflict("tenant slug already exists"));
        }
        let now = self.now();
        let view = TenantView {
            id: TenantId::new(),
            name: name.to_string(),
            slug,
            status: "active".into(),
            parent_tenant_id,
            created_at: now,
        };
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("tenant serialization failed"))?;
        self.store()
            .insert(AuthRecord::new(KIND_TENANT, view.id.to_string(), data, now).tenant(view.id))?;
        self.record_audit(
            AuthAuditEvent::new("auth.tenant.created", true)
                .tenant(view.id)
                .meta(json!({ "slug": view.slug, "name": view.name })),
        );
        Ok(view)
    }

    pub fn list_tenants(&self) -> Result<Vec<TenantView>, AppError> {
        let mut tenants = Vec::new();
        for record in self.store().list(KIND_TENANT, None, None)? {
            tenants.push(Self::tenant_from_record(&record)?);
        }
        tenants.sort_by(|a, b| a.slug.cmp(&b.slug));
        Ok(tenants)
    }

    pub fn get_tenant(&self, id_or_slug: &str) -> Result<TenantView, AppError> {
        let lookup = id_or_slug.trim();
        if let Ok(uuid) = Uuid::parse_str(lookup) {
            if let Some(record) = self.store().get(KIND_TENANT, &uuid.to_string())? {
                return Self::tenant_from_record(&record);
            }
        }
        self.store()
            .list(KIND_TENANT, None, None)?
            .iter()
            .find(|record| {
                record.data.get("slug").and_then(Value::as_str) == Some(lookup)
                    || record.data.get("id").and_then(Value::as_str) == Some(lookup)
            })
            .map(Self::tenant_from_record)
            .transpose()?
            .ok_or_else(|| AppError::not_found("tenant"))
    }

    pub fn set_tenant_status(
        &self,
        tenant: TenantId,
        status: &str,
    ) -> Result<TenantView, AppError> {
        let status = status.trim().to_ascii_lowercase();
        if !matches!(status.as_str(), "active" | "suspended" | "deleted") {
            return Err(AppError::validation(
                "tenant status must be active, suspended or deleted",
            ));
        }
        let key = tenant.to_string();
        let record = self
            .store()
            .get(KIND_TENANT, &key)?
            .ok_or_else(|| AppError::not_found("tenant"))?;
        let mut view = Self::tenant_from_record(&record)?;
        view.status = status.clone();
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("tenant serialization failed"))?;
        self.store().update_with(KIND_TENANT, &key, &mut |row| {
            row.data = data.clone();
            Ok(())
        })?;
        if status != "active" {
            for user in self.list_users(tenant)? {
                for family in self.list_session_families(tenant, Some(user.id))? {
                    let _ = self.revoke_family(&family.family_id, &format!("tenant_{status}"));
                }
            }
        }
        self.record_audit(
            AuthAuditEvent::new("auth.tenant.status_changed", true)
                .tenant(tenant)
                .meta(json!({ "status": status, "slug": view.slug })),
        );
        Ok(view)
    }

    pub fn delete_tenant(&self, tenant: TenantId, confirm: bool) -> Result<TenantView, AppError> {
        if !confirm {
            return Err(AppError::validation(
                "tenant deletion requires confirm=true",
            ));
        }
        let view = self.set_tenant_status(tenant, "deleted")?;
        self.record_audit(
            AuthAuditEvent::new("auth.tenant.deleted", true)
                .tenant(tenant)
                .meta(json!({ "slug": view.slug })),
        );
        Ok(view)
    }

    pub(crate) fn ensure_tenant_active(&self, tenant: TenantId) -> Result<(), AppError> {
        if let Some(record) = self.store().get(KIND_TENANT, &tenant.to_string())? {
            let status = record
                .data
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("active");
            if status != "active" {
                return Err(AppError::denied(format!("tenant is {status}")));
            }
        }
        Ok(())
    }

    // ------------------------------------------------------ settings/branding

    pub fn get_tenant_settings(&self, tenant: TenantId) -> TenantSettings {
        let cache_key = format!("auth:tenant-settings:{tenant}");
        if let Some(cache) = self.cache() {
            if let Some(raw) = cache.get(&cache_key) {
                if let Ok(settings) = serde_json::from_str::<TenantSettings>(&raw) {
                    return settings;
                }
            }
        }
        let settings = self
            .store()
            .get(KIND_TENANT_SETTINGS, &tenant.to_string())
            .ok()
            .flatten()
            .and_then(|record| serde_json::from_value::<TenantSettings>(record.data).ok())
            .unwrap_or_default();
        if let Some(cache) = self.cache() {
            if let Ok(raw) = serde_json::to_string(&settings) {
                cache.set(&cache_key, &raw, std::time::Duration::from_secs(60));
            }
        }
        settings
    }

    pub fn update_tenant_settings(
        &self,
        tenant: TenantId,
        patch: &Value,
    ) -> Result<TenantSettings, AppError> {
        let object = patch
            .as_object()
            .ok_or_else(|| AppError::validation("settings patch must be an object"))?;
        let mut merged = serde_json::to_value(self.get_tenant_settings(tenant))
            .map_err(|_| AppError::internal("tenant settings serialization failed"))?;
        for (key, value) in object {
            if !merged.as_object().is_some_and(|map| map.contains_key(key)) {
                return Err(AppError::validation(format!(
                    "unknown tenant settings field: {key}"
                )));
            }
            if key == "email_templates" {
                let Some(templates) = value.as_object() else {
                    return Err(AppError::validation(
                        "email_templates must be an object of name -> template",
                    ));
                };
                if templates.len() > 64 {
                    return Err(AppError::validation("too many email templates"));
                }
                for (name, template) in templates {
                    let valid_name = !name.is_empty()
                        && name.len() <= 64
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                    let valid_body = template.as_str().is_some_and(|body| {
                        body.len() <= 16_384 && !body.chars().any(char::is_control)
                    });
                    if !valid_name || !valid_body {
                        return Err(AppError::validation(
                            "email template names/bodies are invalid",
                        ));
                    }
                }
            }
            merged[key] = value.clone();
        }
        let settings: TenantSettings = serde_json::from_value(merged)
            .map_err(|_| AppError::validation("tenant settings fields are invalid"))?;
        validate_color("primary_color", &settings.primary_color)?;
        validate_color("secondary_color", &settings.secondary_color)?;
        validate_color("accent_color", &settings.accent_color)?;
        if let Some(logo) = &settings.logo_url {
            crate::oidc::validate_external_url(logo)?;
        }
        if let Some(domain) = &settings.custom_domain {
            validate_domain(domain)?;
        }
        if let Some(limit) = settings.max_concurrent_sessions {
            if limit == 0 || limit > 1000 {
                return Err(AppError::validation(
                    "max_concurrent_sessions must be between 1 and 1000",
                ));
            }
        }
        if settings.allowed_email_domains.len() > 100 {
            return Err(AppError::validation("too many allowed_email_domains"));
        }
        let now = self.now();
        let key = tenant.to_string();
        let data = serde_json::to_value(&settings)
            .map_err(|_| AppError::internal("tenant settings serialization failed"))?;
        if self.store().get(KIND_TENANT_SETTINGS, &key)?.is_some() {
            self.store()
                .update_with(KIND_TENANT_SETTINGS, &key, &mut |row| {
                    row.data = data.clone();
                    Ok(())
                })?;
        } else {
            self.store()
                .insert(AuthRecord::new(KIND_TENANT_SETTINGS, key, data, now).tenant(tenant))?;
        }
        if let Some(cache) = self.cache() {
            cache.delete(&format!("auth:tenant-settings:{tenant}"));
        }
        self.record_audit(AuthAuditEvent::new("auth.tenant.settings_updated", true).tenant(tenant));
        Ok(settings)
    }

    pub fn tenant_branding(&self, tenant: TenantId) -> Value {
        let settings = self.get_tenant_settings(tenant);
        let tenant_view = self
            .store()
            .get(KIND_TENANT, &tenant.to_string())
            .ok()
            .flatten()
            .and_then(|record| Self::tenant_from_record(&record).ok());
        json!({
            "tenant_id": tenant,
            "name": tenant_view.as_ref().map(|t| t.name.clone()).or(settings.display_name.clone()).unwrap_or_else(|| "Eghil".into()),
            "slug": tenant_view.as_ref().map(|t| t.slug.clone()),
            "logo_url": settings.logo_url,
            "colors": {
                "primary": settings.primary_color,
                "secondary": settings.secondary_color,
                "accent": settings.accent_color,
            },
            "support_email": settings.support_email,
            "custom_domain": settings.custom_domain,
            "registration_open": settings.registration_open,
        })
    }

    /// Render a tenant-overridable email template. Defaults are plain-text and
    /// never embed secrets beyond the caller-supplied variables.
    pub fn render_email_template(
        &self,
        tenant: TenantId,
        template_name: &str,
        variables: &Value,
    ) -> String {
        let settings = self.get_tenant_settings(tenant);
        let default = match template_name {
            "verify_email" => {
                "Verify your account by opening {{link}}\nOr enter this token: {{token}}"
            }
            "password_reset" => {
                "Reset your password by opening {{link}}\nOr enter this token: {{token}}"
            }
            "magic_link" => "Sign in by opening {{link}}",
            "otp" => "Your verification code is {{code}}",
            "welcome" => "Welcome to {{tenant_name}}!",
            _ => "{{message}}",
        };
        let template = settings
            .email_templates
            .get(template_name)
            .map(String::as_str)
            .unwrap_or(default);
        render_template(template, variables)
    }

    // ------------------------------------------------------ custom domains

    pub fn list_custom_domains(&self, tenant: TenantId) -> Result<Vec<Value>, AppError> {
        let mut out = Vec::new();
        for record in self.store().list(KIND_TENANT_DOMAIN, Some(tenant), None)? {
            out.push(record.data);
        }
        out.sort_by(|a, b| {
            a.get("domain")
                .and_then(Value::as_str)
                .cmp(&b.get("domain").and_then(Value::as_str))
        });
        Ok(out)
    }

    pub fn claim_custom_domain(&self, tenant: TenantId, domain: &str) -> Result<Value, AppError> {
        let domain = validate_domain(domain)?;
        if self.store().get(KIND_TENANT_DOMAIN, &domain)?.is_some() {
            return Err(AppError::conflict("custom domain is already claimed"));
        }
        let now = self.now();
        let challenge = sha256_hex(&format!("eghil-domain-verify:{tenant}:{domain}"));
        let data = json!({
            "domain": domain,
            "tenant_id": tenant,
            "status": "pending",
            "verification_token": challenge,
            "created_at": now.unix_timestamp(),
        });
        self.store().insert(
            AuthRecord::new(KIND_TENANT_DOMAIN, domain.clone(), data.clone(), now).tenant(tenant),
        )?;
        let mut settings = self.get_tenant_settings(tenant);
        if settings.custom_domain.is_none() {
            let mut patch = json!({});
            patch["custom_domain"] = json!(domain);
            let _ = self.update_tenant_settings(tenant, &patch);
        } else {
            settings.custom_domain = settings.custom_domain.or(Some(domain.clone()));
        }
        self.record_audit(
            AuthAuditEvent::new("auth.tenant.domain_claimed", true)
                .tenant(tenant)
                .meta(json!({ "domain": domain })),
        );
        Ok(data)
    }

    pub fn verify_custom_domain(
        &self,
        tenant: TenantId,
        domain: &str,
        txt_value: &str,
    ) -> Result<Value, AppError> {
        let domain = validate_domain(domain)?;
        let record = self
            .store()
            .get(KIND_TENANT_DOMAIN, &domain)?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("custom domain"))?;
        let expected = record
            .data
            .get("verification_token")
            .and_then(Value::as_str)
            .unwrap_or("");
        if expected.is_empty()
            || !crate::mfa::constant_time_eq(expected.as_bytes(), txt_value.trim().as_bytes())
        {
            return Err(AppError::validation(
                "TXT verification record does not match",
            ));
        }
        let now = self.now();
        self.store()
            .update_with(KIND_TENANT_DOMAIN, &domain, &mut |row| {
                row.data["status"] = json!("verified");
                row.data["verified_at"] = json!(now.unix_timestamp());
                Ok(())
            })?;
        self.record_audit(
            AuthAuditEvent::new("auth.tenant.domain_verified", true)
                .tenant(tenant)
                .meta(json!({ "domain": domain })),
        );
        Ok(json!({ "domain": domain, "tenant_id": tenant, "status": "verified" }))
    }

    pub fn delete_custom_domain(&self, tenant: TenantId, domain: &str) -> Result<(), AppError> {
        let domain = validate_domain(domain)?;
        let record = self
            .store()
            .get(KIND_TENANT_DOMAIN, &domain)?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("custom domain"))?;
        self.store().delete(KIND_TENANT_DOMAIN, &record.key)?;
        let settings = self.get_tenant_settings(tenant);
        if settings.custom_domain.as_deref() == Some(domain.as_str()) {
            let _ = self.update_tenant_settings(tenant, &json!({ "custom_domain": Value::Null }));
        }
        Ok(())
    }

    pub fn resolve_custom_domain(&self, domain: &str) -> Result<Value, AppError> {
        let domain = validate_domain(domain)?;
        let Some(record) = self.store().get(KIND_TENANT_DOMAIN, &domain)? else {
            return Err(AppError::not_found("custom domain"));
        };
        let tenant: TenantId =
            serde_json::from_value(record.data.get("tenant_id").cloned().unwrap_or(Value::Null))
                .map_err(|_| AppError::internal("custom domain record is corrupt"))?;
        Ok(json!({
            "domain": domain,
            "tenant_id": tenant,
            "status": record.data.get("status"),
            "branding": self.tenant_branding(tenant),
        }))
    }

    // ----------------------------------------------------------- ABAC

    fn validate_abac_policy(policy: &AbacPolicy) -> Result<(), AppError> {
        if policy.name.trim().is_empty()
            || policy.name.len() > 160
            || policy.description.len() > 1024
            || policy.name.chars().any(char::is_control)
        {
            return Err(AppError::validation("policy name/description is invalid"));
        }
        if !matches!(policy.effect.as_str(), "allow" | "deny") {
            return Err(AppError::validation("policy effect must be allow or deny"));
        }
        if policy.permissions.is_empty() || policy.permissions.len() > 64 {
            return Err(AppError::validation(
                "policy requires between 1 and 64 permissions",
            ));
        }
        for permission in &policy.permissions {
            let valid = !permission.is_empty()
                && permission.len() <= 128
                && permission.bytes().all(|b| {
                    b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || matches!(b, b'.' | b'_' | b':' | b'-' | b'*')
                });
            if !valid {
                return Err(AppError::validation("policy permission pattern is invalid"));
            }
        }
        if policy.conditions.len() > 32 {
            return Err(AppError::validation("policy has too many conditions"));
        }
        for condition in &policy.conditions {
            if condition.attribute.is_empty()
                || condition.attribute.len() > 128
                || !condition
                    .attribute
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return Err(AppError::validation(
                    "policy condition attribute is invalid",
                ));
            }
            if !matches!(
                condition.operator.as_str(),
                "eq" | "ne"
                    | "in"
                    | "not_in"
                    | "contains"
                    | "starts_with"
                    | "gt"
                    | "gte"
                    | "lt"
                    | "lte"
                    | "exists"
            ) {
                return Err(AppError::validation(format!(
                    "unsupported policy condition operator: {}",
                    condition.operator
                )));
            }
        }
        Ok(())
    }

    fn abac_from_input(
        tenant: TenantId,
        input: &Value,
        existing: Option<&AbacPolicy>,
        now: OffsetDateTime,
    ) -> Result<AbacPolicy, AppError> {
        let mut base = match existing {
            Some(policy) => serde_json::to_value(policy)
                .map_err(|_| AppError::internal("policy serialization failed"))?,
            None => json!({
                "id": Uuid::now_v7().to_string(),
                "tenant_id": tenant,
                "name": "",
                "description": "",
                "effect": "allow",
                "permissions": [],
                "conditions": [],
                "priority": 0,
                "active": true,
                "created_at": now
                    .format(&time::format_description::well_known::Rfc3339)
                    .map_err(|_| AppError::internal("timestamp formatting failed"))?,
            }),
        };
        let object = input
            .as_object()
            .ok_or_else(|| AppError::validation("policy body must be a JSON object"))?;
        for (key, value) in object {
            if matches!(key.as_str(), "id" | "tenant_id" | "created_at") {
                continue;
            }
            if !base.as_object().is_some_and(|map| map.contains_key(key)) {
                return Err(AppError::validation(format!("unknown policy field: {key}")));
            }
            base[key] = value.clone();
        }
        let policy: AbacPolicy = serde_json::from_value(base)
            .map_err(|_| AppError::validation("policy fields are invalid"))?;
        Self::validate_abac_policy(&policy)?;
        Ok(policy)
    }

    pub fn create_abac_policy(
        &self,
        tenant: TenantId,
        input: &Value,
    ) -> Result<AbacPolicy, AppError> {
        let now = self.now();
        let mut policy = Self::abac_from_input(tenant, input, None, now)?;
        policy.id = Uuid::now_v7().to_string();
        let key = format!("{tenant}:{}", policy.id);
        let data = serde_json::to_value(&policy)
            .map_err(|_| AppError::internal("policy serialization failed"))?;
        self.store()
            .insert(AuthRecord::new(KIND_ABAC_POLICY, key, data, now).tenant(tenant))?;
        self.record_audit(
            AuthAuditEvent::new("auth.policy.created", true)
                .tenant(tenant)
                .meta(
                    json!({ "policy_id": policy.id, "name": policy.name, "effect": policy.effect }),
                ),
        );
        Ok(policy)
    }

    pub fn list_abac_policies(&self, tenant: TenantId) -> Result<Vec<AbacPolicy>, AppError> {
        let mut policies = Vec::new();
        for record in self.store().list(KIND_ABAC_POLICY, Some(tenant), None)? {
            policies.push(
                serde_json::from_value::<AbacPolicy>(record.data)
                    .map_err(|_| AppError::internal("policy record is corrupt"))?,
            );
        }
        policies.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)));
        Ok(policies)
    }

    pub fn get_abac_policy(&self, tenant: TenantId, id: &str) -> Result<AbacPolicy, AppError> {
        let key = format!("{tenant}:{id}");
        let record = self
            .store()
            .get(KIND_ABAC_POLICY, &key)?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("policy"))?;
        serde_json::from_value(record.data)
            .map_err(|_| AppError::internal("policy record is corrupt"))
    }

    pub fn update_abac_policy(
        &self,
        tenant: TenantId,
        id: &str,
        patch: &Value,
    ) -> Result<AbacPolicy, AppError> {
        let existing = self.get_abac_policy(tenant, id)?;
        let policy = Self::abac_from_input(tenant, patch, Some(&existing), self.now())?;
        let key = format!("{tenant}:{id}");
        let data = serde_json::to_value(&policy)
            .map_err(|_| AppError::internal("policy serialization failed"))?;
        self.store()
            .update_with(KIND_ABAC_POLICY, &key, &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        self.record_audit(
            AuthAuditEvent::new("auth.policy.updated", true)
                .tenant(tenant)
                .meta(json!({ "policy_id": id })),
        );
        Ok(policy)
    }

    pub fn delete_abac_policy(&self, tenant: TenantId, id: &str) -> Result<(), AppError> {
        let _ = self.get_abac_policy(tenant, id)?;
        self.store()
            .delete(KIND_ABAC_POLICY, &format!("{tenant}:{id}"))?;
        self.record_audit(
            AuthAuditEvent::new("auth.policy.deleted", true)
                .tenant(tenant)
                .meta(json!({ "policy_id": id })),
        );
        Ok(())
    }

    /// Evaluate tenant ABAC policy set against a context. Deny overrides
    /// allow; absence of a matching allow is a default deny.
    pub fn evaluate_abac(&self, tenant: TenantId, context: &Value) -> Result<Value, AppError> {
        let policies = self.list_abac_policies(tenant)?;
        let outcome = evaluate_policy_set(&policies, context);
        self.record_audit(
            AuthAuditEvent::new("auth.policy.evaluated", true)
                .tenant(tenant)
                .meta(json!({
                    "allowed": outcome["allowed"],
                    "decision": outcome["decision"],
                    "matched_policy": outcome["matched_policy"],
                })),
        );
        Ok(outcome)
    }

    /// Simulate a proposed policy without persisting it. Reports the draft's
    /// own match and how it would combine with the existing tenant policies.
    pub fn simulate_abac_policy(
        &self,
        tenant: TenantId,
        draft: &Value,
        context: &Value,
    ) -> Result<Value, AppError> {
        let draft_policy = Self::abac_from_input(tenant, draft, None, self.now())?;
        let draft_match = policy_matches(&draft_policy, context);
        let existing = self.list_abac_policies(tenant)?;
        let current = evaluate_policy_set(&existing, context);
        let mut combined_policies = existing;
        combined_policies.push(draft_policy.clone());
        let combined = evaluate_policy_set(&combined_policies, context);
        Ok(json!({
            "draft_matches": draft_match,
            "draft_effect": draft_policy.effect,
            "draft_decision": if draft_match { draft_policy.effect.clone() } else { "no_match".into() },
            "current": current,
            "combined": combined,
        }))
    }

    // ---------------------------------------------------------- sudo mode

    pub fn enter_sudo(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        password: &str,
    ) -> Result<Value, AppError> {
        if !self.verify_password_for_confirm(principal_id, password)? {
            self.record_audit(
                AuthAuditEvent::new("auth.sudo.failed", false)
                    .principal(principal_id)
                    .tenant(tenant),
            );
            return Err(crate::error::invalid_credentials());
        }
        let now = self.now();
        let expires_at = now + time::Duration::seconds(900);
        let key = format!("{tenant}:{principal_id}");
        let data = json!({
            "principal_id": principal_id,
            "tenant_id": tenant,
            "granted_at": now.unix_timestamp(),
            "expires_at": expires_at.unix_timestamp(),
        });
        let record = AuthRecord::new(KIND_SUDO, key.clone(), data, now)
            .tenant(tenant)
            .principal(principal_id);
        if self.store().get(KIND_SUDO, &key)?.is_some() {
            self.store().update_with(KIND_SUDO, &key, &mut |row| {
                row.data["granted_at"] = json!(now.unix_timestamp());
                row.data["expires_at"] = json!(expires_at.unix_timestamp());
                Ok(())
            })?;
        } else {
            self.store().insert(record)?;
        }
        self.record_audit(
            AuthAuditEvent::new("auth.sudo.granted", true)
                .principal(principal_id)
                .tenant(tenant),
        );
        Ok(json!({
            "sudo": true,
            "expires_at": expires_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
            "ttl_seconds": 900,
        }))
    }

    pub fn sudo_status(&self, principal_id: PrincipalId, tenant: TenantId) -> Value {
        let key = format!("{tenant}:{principal_id}");
        let expires_at = self
            .store()
            .get(KIND_SUDO, &key)
            .ok()
            .flatten()
            .and_then(|record| record.data.get("expires_at").and_then(Value::as_i64));
        let now = self.now().unix_timestamp();
        let active = expires_at.is_some_and(|expires| expires > now);
        json!({
            "sudo": active,
            "expires_at": expires_at.filter(|_| active),
            "remaining_seconds": expires_at.filter(|_| active).map(|expires| expires - now),
        })
    }

    pub fn require_sudo(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
    ) -> Result<(), AppError> {
        let status = self.sudo_status(principal_id, tenant);
        if status.get("sudo").and_then(Value::as_bool) == Some(true) {
            Ok(())
        } else {
            Err(AppError::denied(
                "sudo mode is required for this operation; confirm your password at /auth/sudo",
            ))
        }
    }

    pub fn leave_sudo(&self, principal_id: PrincipalId, tenant: TenantId) {
        let _ = self
            .store()
            .delete(KIND_SUDO, &format!("{tenant}:{principal_id}"));
    }

    // ------------------------------------------------------------- devices

    pub(crate) fn record_device_seen(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        meta: &RequestMeta,
        success: bool,
    ) -> Result<(), AppError> {
        let Some(device) = meta
            .device
            .clone()
            .filter(|value| !value.trim().is_empty() && value.len() <= 256)
        else {
            return Ok(());
        };
        let fingerprint = sha256_hex(
            format!(
                "{}|{}|{}",
                meta.user_agent.as_deref().unwrap_or(""),
                device,
                meta.geolocation.as_deref().unwrap_or("")
            )
            .as_str(),
        );
        let id = sha256_hex(&device);
        let key = format!("{tenant}:{principal_id}:{id}");
        let now = self.now().unix_timestamp();
        if self.store().get(KIND_DEVICE, &key)?.is_some() {
            self.store().update_with(KIND_DEVICE, &key, &mut |row| {
                row.data["last_seen_at"] = json!(now);
                row.data["ip"] = json!(meta.ip);
                row.data["user_agent"] = json!(meta.user_agent);
                row.data["fingerprint"] = json!(fingerprint);
                if success {
                    let count = row
                        .data
                        .get("success_count")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    row.data["success_count"] = json!(count + 1);
                } else {
                    let count = row
                        .data
                        .get("failure_count")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    row.data["failure_count"] = json!(count + 1);
                }
                Ok(())
            })?;
        } else {
            let data = json!({
                "id": id,
                "device_id": device,
                "principal_id": principal_id,
                "tenant_id": tenant,
                "fingerprint": fingerprint,
                "ip": meta.ip,
                "user_agent": meta.user_agent,
                "trusted": false,
                "first_seen_at": now,
                "last_seen_at": now,
                "success_count": if success { 1 } else { 0 },
                "failure_count": if success { 0 } else { 1 },
            });
            self.store().insert(
                AuthRecord::new(KIND_DEVICE, key, data, self.now())
                    .tenant(tenant)
                    .principal(principal_id),
            )?;
        }
        Ok(())
    }

    pub fn list_devices(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
    ) -> Result<Vec<Value>, AppError> {
        let mut devices: Vec<Value> = self
            .store()
            .list(KIND_DEVICE, Some(tenant), Some(principal_id))?
            .into_iter()
            .map(|record| record.data)
            .collect();
        devices.sort_by_key(|device| {
            device
                .get("last_seen_at")
                .and_then(Value::as_i64)
                .unwrap_or(0)
        });
        devices.reverse();
        Ok(devices)
    }

    pub fn trust_device(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        device_id: &str,
    ) -> Result<Value, AppError> {
        let id = sha256_hex(device_id.trim());
        let key = format!("{tenant}:{principal_id}:{id}");
        let record = self
            .store()
            .get(KIND_DEVICE, &key)?
            .filter(|record| record.principal_id == Some(principal_id))
            .ok_or_else(|| AppError::not_found("device"))?;
        let now = self.now().unix_timestamp();
        self.store().update_with(KIND_DEVICE, &key, &mut |row| {
            row.data["trusted"] = json!(true);
            row.data["trusted_at"] = json!(now);
            Ok(())
        })?;
        self.record_audit(
            AuthAuditEvent::new("auth.device.trusted", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "device_id": record.data.get("device_id") })),
        );
        Ok(json!({ "trusted": true, "device_id": record.data.get("device_id") }))
    }

    pub fn revoke_device(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        device_id: &str,
    ) -> Result<(), AppError> {
        let id = sha256_hex(device_id.trim());
        let key = format!("{tenant}:{principal_id}:{id}");
        let record = self
            .store()
            .get(KIND_DEVICE, &key)?
            .filter(|record| record.principal_id == Some(principal_id))
            .ok_or_else(|| AppError::not_found("device"))?;
        self.store().delete(KIND_DEVICE, &key)?;
        let device_id = record
            .data
            .get("device_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        for family in self.list_session_families(tenant, Some(principal_id))? {
            if family.device.as_deref() == Some(device_id.as_str()) {
                let _ = self.revoke_family(&family.family_id, "device_revoked");
            }
        }
        self.record_audit(
            AuthAuditEvent::new("auth.device.revoked", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "device_id": device_id })),
        );
        Ok(())
    }

    pub fn is_device_trusted(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        device_id: &str,
    ) -> bool {
        let id = sha256_hex(device_id.trim());
        self.store()
            .get(KIND_DEVICE, &format!("{tenant}:{principal_id}:{id}"))
            .ok()
            .flatten()
            .and_then(|record| record.data.get("trusted").and_then(Value::as_bool))
            .unwrap_or(false)
    }

    // -------------------------------------------------- sessions/activity

    pub(crate) fn enforce_concurrent_sessions(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
        keep_family_id: Option<&str>,
    ) -> Result<(), AppError> {
        let Some(limit) = self.get_tenant_settings(tenant).max_concurrent_sessions else {
            return Ok(());
        };
        let mut active: Vec<AuthRecord> = self
            .store()
            .list(KIND_REFRESH_FAMILY, Some(tenant), Some(principal_id))?
            .into_iter()
            .filter(|record| record.data.get("revoked_at").is_none_or(Value::is_null))
            .collect();
        if active.len() <= limit {
            return Ok(());
        }
        active.sort_by_key(|record| {
            record
                .data
                .get("created_at")
                .and_then(Value::as_i64)
                .unwrap_or(record.created_at.unix_timestamp())
        });
        let mut excess = active.len().saturating_sub(limit);
        for record in active {
            if excess == 0 {
                break;
            }
            if Some(record.key.as_str()) == keep_family_id {
                continue;
            }
            let _ = self.revoke_family(&record.key, "concurrent_session_limit");
            excess -= 1;
        }
        Ok(())
    }

    pub fn list_own_sessions(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        current_sid: Option<&str>,
    ) -> Result<Vec<Value>, AppError> {
        let mut sessions = Vec::new();
        let now = self.now().unix_timestamp();
        for family in self.list_session_families(tenant, Some(principal_id))? {
            sessions.push(json!({
                "family_id": family.family_id,
                "current": current_sid == Some(family.family_id.as_str()),
                "active": family.revoked_at.is_none(),
                "revoked_at": family.revoked_at,
                "client_id": family.client_id,
                "ip": family.ip,
                "user_agent": family.user_agent,
                "device": family.device,
                "fingerprint": family.fingerprint,
                "created_at": family.created_at,
                "last_seen_at": family.last_seen_at,
                "age_seconds": family.created_at.map(|created| now - created),
            }));
        }
        Ok(sessions)
    }

    pub fn revoke_own_session(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        family_id: &str,
    ) -> Result<(), AppError> {
        let family = self
            .store()
            .get(KIND_REFRESH_FAMILY, family_id)?
            .filter(|record| record.tenant_id == Some(tenant))
            .filter(|record| {
                record
                    .data
                    .get("principal_id")
                    .cloned()
                    .and_then(|value| serde_json::from_value::<PrincipalId>(value).ok())
                    == Some(principal_id)
            })
            .ok_or_else(|| AppError::not_found("session"))?;
        self.revoke_family(&family.key, "user_revoked")
    }

    pub fn login_activity(
        &self,
        principal_id: PrincipalId,
        tenant: TenantId,
        limit: usize,
    ) -> Result<Value, AppError> {
        let mut history: Vec<Value> = self
            .store()
            .list(
                crate::service::KIND_LOGIN_EVENT,
                Some(tenant),
                Some(principal_id),
            )?
            .into_iter()
            .map(|record| record.data)
            .collect();
        history.sort_by(|a, b| {
            b.get("at")
                .and_then(Value::as_str)
                .cmp(&a.get("at").and_then(Value::as_str))
        });
        let last_login = history
            .iter()
            .find(|entry| entry.get("success").and_then(Value::as_bool) == Some(true))
            .cloned();
        Ok(json!({
            "last_login": last_login,
            "history": history.into_iter().take(limit.clamp(1, 500)).collect::<Vec<_>>(),
        }))
    }

    pub fn admin_tenants_overview(&self) -> Result<Value, AppError> {
        let tenants = self.list_tenants()?;
        Ok(json!({ "tenants": tenants, "total": tenants.len() }))
    }

    pub fn audit_tenant_events(
        &self,
        tenant: TenantId,
        limit: usize,
    ) -> Result<Vec<Value>, AppError> {
        Ok(self
            .store()
            .list(KIND_AUDIT_EVENT, Some(tenant), None)?
            .into_iter()
            .rev()
            .take(limit.clamp(1, 1000))
            .map(|record| record.data)
            .collect())
    }
}

// ------------------------------------------------------------ ABAC helpers

fn render_template(template: &str, variables: &Value) -> String {
    let mut out = template.to_string();
    if let Value::Object(map) = variables {
        for (key, value) in map {
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            out = out.replace(&format!("{{{{{key}}}}}"), &text);
        }
    }
    out
}

fn abac_lookup<'a>(context: &'a Value, path: &str) -> Option<&'a Value> {
    if let Some(value) = lookup_dotted(context, path) {
        return Some(value);
    }
    for prefix in ["subject", "attributes", "resource"] {
        if let Some(value) = context.get(prefix).and_then(|v| lookup_dotted(v, path)) {
            return Some(value);
        }
    }
    None
}

fn lookup_dotted<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = value;
    for segment in path.split('.') {
        current = current.get(segment)?;
    }
    Some(current)
}

fn json_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
}

fn condition_matches(condition: &PolicyCondition, context: &Value) -> bool {
    let actual = abac_lookup(context, &condition.attribute);
    match condition.operator.as_str() {
        "exists" => {
            let expected = condition.value.as_bool().unwrap_or(true);
            actual.is_some() == expected
        }
        "eq" => actual == Some(&condition.value),
        "ne" => actual != Some(&condition.value),
        "in" => match actual {
            Some(Value::String(text)) => condition.value.as_array().is_some_and(|items| {
                items
                    .iter()
                    .any(|item| item == &Value::String(text.clone()))
            }),
            Some(Value::Array(values)) => condition
                .value
                .as_array()
                .is_some_and(|allowed| values.iter().any(|value| allowed.contains(value))),
            Some(other) => condition
                .value
                .as_array()
                .is_some_and(|items| items.contains(other)),
            None => false,
        },
        "not_in" => {
            let membership = condition_matches(
                &PolicyCondition {
                    attribute: condition.attribute.clone(),
                    operator: "in".into(),
                    value: condition.value.clone(),
                },
                context,
            );
            !membership
        }
        "contains" => match actual {
            Some(Value::String(text)) => condition
                .value
                .as_str()
                .is_some_and(|needle| text.contains(needle)),
            Some(Value::Array(items)) => {
                condition
                    .value
                    .as_array()
                    .is_some_and(|needles| needles.iter().all(|needle| items.contains(needle)))
                    || items.contains(&condition.value)
            }
            _ => false,
        },
        "starts_with" => actual
            .and_then(Value::as_str)
            .zip(condition.value.as_str())
            .is_some_and(|(text, prefix)| text.starts_with(prefix)),
        "gt" | "gte" | "lt" | "lte" => actual
            .and_then(json_number)
            .zip(json_number(&condition.value))
            .is_some_and(|(a, b)| match condition.operator.as_str() {
                "gt" => a > b,
                "gte" => a >= b,
                "lt" => a < b,
                _ => a <= b,
            }),
        _ => false,
    }
}

fn permission_matches(pattern: &str, requested: &str) -> bool {
    if pattern == "*" || pattern == requested {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return requested == prefix || requested.starts_with(&format!("{prefix}."));
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return requested.starts_with(prefix);
    }
    false
}

fn policy_matches(policy: &AbacPolicy, context: &Value) -> bool {
    if !policy.active {
        return false;
    }
    let permission = context
        .get("permission")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            let resource = context.get("resource").and_then(Value::as_str);
            let action = context.get("action").and_then(Value::as_str);
            resource.zip(action).map(|(r, a)| format!("{r}.{a}"))
        });
    let permission_ok = match &permission {
        Some(permission) => policy
            .permissions
            .iter()
            .any(|pattern| permission_matches(pattern, permission)),
        None => policy.permissions.iter().any(|pattern| pattern == "*"),
    };
    permission_ok
        && policy
            .conditions
            .iter()
            .all(|condition| condition_matches(condition, context))
}

fn evaluate_policy_set(policies: &[AbacPolicy], context: &Value) -> Value {
    let mut allowed_by: Vec<String> = Vec::new();
    let mut denied_by: Vec<String> = Vec::new();
    let mut matched = Vec::new();
    let mut sorted: Vec<&AbacPolicy> = policies.iter().filter(|policy| policy.active).collect();
    sorted.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)));
    for policy in sorted {
        if policy_matches(policy, context) {
            matched.push(json!({
                "id": policy.id,
                "name": policy.name,
                "effect": policy.effect,
                "priority": policy.priority,
                "permissions": policy.permissions,
            }));
            if policy.effect == "deny" {
                denied_by.push(policy.name.clone());
            } else {
                allowed_by.push(policy.name.clone());
            }
        }
    }
    if denied_by.first().is_some() {
        return json!({
            "allowed": false,
            "decision": "deny",
            "reason": "explicit_deny",
            "matched_policy": matched.iter().find(|entry| entry["effect"] == "deny").cloned(),
            "matched_policies": matched,
            "allowed_by": allowed_by,
            "denied_by": denied_by,
        });
    }
    if allowed_by.first().is_some() {
        return json!({
            "allowed": true,
            "decision": "allow",
            "reason": "explicit_allow",
            "matched_policy": matched.iter().find(|entry| entry["effect"] == "allow").cloned(),
            "matched_policies": matched,
            "allowed_by": allowed_by,
            "denied_by": denied_by,
        });
    }
    json!({
        "allowed": false,
        "decision": "deny",
        "reason": "default_deny",
        "matched_policy": Value::Null,
        "matched_policies": [],
        "allowed_by": [],
        "denied_by": [],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(effect: &str, permission: &str, conditions: Vec<PolicyCondition>) -> AbacPolicy {
        AbacPolicy {
            id: "p1".into(),
            tenant_id: TenantId::new(),
            name: "test".into(),
            description: String::new(),
            effect: effect.into(),
            permissions: vec![permission.into()],
            conditions,
            priority: 0,
            active: true,
            created_at: OffsetDateTime::now_utc(),
        }
    }

    #[test]
    fn abac_conditions_and_deny_override() {
        let allow = policy(
            "allow",
            "documents.read",
            vec![PolicyCondition {
                attribute: "subject.department".into(),
                operator: "eq".into(),
                value: json!("finance"),
            }],
        );
        let deny = policy(
            "deny",
            "documents.read",
            vec![PolicyCondition {
                attribute: "resource.classification".into(),
                operator: "in".into(),
                value: json!(["secret", "top_secret"]),
            }],
        );
        let context = json!({
            "permission": "documents.read",
            "subject": { "department": "finance" },
            "resource": { "classification": "public" }
        });
        let result = evaluate_policy_set(&[allow.clone(), deny.clone()], &context);
        assert_eq!(result["allowed"], true);
        let secret = json!({
            "permission": "documents.read",
            "subject": { "department": "finance" },
            "resource": { "classification": "secret" }
        });
        assert_eq!(
            evaluate_policy_set(&[allow, deny], &secret)["allowed"],
            false
        );
        assert_eq!(evaluate_policy_set(&[], &secret)["reason"], "default_deny");
    }

    #[test]
    fn template_rendering_and_validation() {
        assert_eq!(
            render_template(
                "Hello {{name}}, code {{code}}",
                &json!({"name": "A", "code": 42})
            ),
            "Hello A, code 42"
        );
        assert!(validate_domain("app.example.com").is_ok());
        assert!(validate_domain("bad domain").is_err());
        assert!(validate_color("primary_color", "#a1B2c3").is_ok());
        assert!(validate_color("primary_color", "red").is_err());
    }
}
