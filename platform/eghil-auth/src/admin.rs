//! Native administration: roles/permissions, organizations, tenant
//! subscriptions, user/session administration and audit event queries.

use std::collections::BTreeMap;

use eghil_foundation::{AppError, PrincipalId, TenantId};
use eghil_identity::PrincipalStatus;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::AuthAuditEvent;
use crate::service::{
    AuthService, UserView, KIND_AUDIT_EVENT, KIND_ORGANIZATION, KIND_REFRESH_FAMILY, KIND_ROLE,
    KIND_ROLE_ASSIGNMENT, KIND_SUBSCRIPTION, KIND_TENANT_LINK,
};
use crate::store::AuthRecord;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleView {
    pub id: String,
    pub tenant_id: TenantId,
    pub role_key: String,
    pub display_name: String,
    pub permissions: Vec<String>,
    pub active: bool,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizationView {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub parent_id: Option<String>,
    #[serde(default)]
    pub tenant_ids: Vec<String>,
    #[serde(with = "time::serde::iso8601")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionView {
    pub tenant_id: TenantId,
    pub plan_id: String,
    pub status: String,
    pub features: Vec<String>,
    pub quotas: BTreeMap<String, i64>,
    pub current_usage: BTreeMap<String, i64>,
    #[serde(with = "time::serde::iso8601")]
    pub assigned_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionFamilyView {
    pub family_id: String,
    pub principal_id: PrincipalId,
    pub tenant_id: TenantId,
    #[serde(default)]
    pub revoked_at: Option<i64>,
    #[serde(default)]
    pub client_id: Option<String>,
}

fn validate_role_key(key: &str) -> Result<(), AppError> {
    let valid = !key.is_empty()
        && key.len() <= 96
        && key.as_bytes()[0].is_ascii_lowercase()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !valid {
        return Err(AppError::validation(
            "role_key must match ^[a-z][a-z0-9_-]{0,95}$",
        ));
    }
    Ok(())
}

fn validate_permissions(permissions: &mut Vec<String>) -> Result<(), AppError> {
    for permission in permissions.iter() {
        if permission.is_empty()
            || permission.len() > 128
            || !permission.contains('.')
            || !permission.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'.' | b'_' | b':' | b'-')
            })
        {
            return Err(AppError::validation(
                "permissions must be capability names like resource.operation",
            ));
        }
    }
    permissions.sort();
    permissions.dedup();
    Ok(())
}

impl AuthService {
    // --------------------------------------------------------------- roles

    pub fn create_role(
        &self,
        tenant: TenantId,
        role_key: &str,
        display_name: &str,
        mut permissions: Vec<String>,
    ) -> Result<RoleView, AppError> {
        let role_key = role_key.trim();
        validate_role_key(role_key)?;
        let display_name = display_name.trim();
        if display_name.is_empty()
            || display_name.len() > 160
            || display_name.chars().any(char::is_control)
        {
            return Err(AppError::validation("display_name is required"));
        }
        validate_permissions(&mut permissions)?;
        let key = format!("{tenant}:{role_key}");
        if self.store().get(KIND_ROLE, &key)?.is_some() {
            return Err(AppError::conflict("role_key already exists"));
        }
        let now = self.now();
        let view = RoleView {
            id: Uuid::now_v7().to_string(),
            tenant_id: tenant,
            role_key: role_key.to_string(),
            display_name: display_name.to_string(),
            permissions,
            active: true,
            created_at: now,
        };
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("role serialization failed"))?;
        self.store()
            .insert(AuthRecord::new(KIND_ROLE, key, data, now).tenant(tenant))?;
        self.record_audit(
            AuthAuditEvent::new("auth.roles.created", true)
                .tenant(tenant)
                .meta(json!({ "role_key": role_key })),
        );
        Ok(view)
    }

    fn role_from_record(record: &AuthRecord) -> Result<RoleView, AppError> {
        serde_json::from_value(record.data.clone())
            .map_err(|_| AppError::internal("role record is corrupt"))
    }

    fn find_role_record(&self, tenant: TenantId, id_or_key: &str) -> Result<AuthRecord, AppError> {
        let by_key = format!("{tenant}:{id_or_key}");
        if let Some(record) = self.store().get(KIND_ROLE, &by_key)? {
            if record.tenant_id == Some(tenant) {
                return Ok(record);
            }
        }
        self.store()
            .list(KIND_ROLE, Some(tenant), None)?
            .into_iter()
            .find(|record| {
                record.data.get("id").and_then(Value::as_str) == Some(id_or_key)
                    || record.data.get("role_key").and_then(Value::as_str) == Some(id_or_key)
            })
            .ok_or_else(|| AppError::not_found("role"))
    }

    pub fn get_role(&self, tenant: TenantId, id_or_key: &str) -> Result<RoleView, AppError> {
        Self::role_from_record(&self.find_role_record(tenant, id_or_key)?)
    }

    pub fn list_roles(&self, tenant: TenantId) -> Result<Vec<RoleView>, AppError> {
        let mut roles = self
            .store()
            .list(KIND_ROLE, Some(tenant), None)?
            .iter()
            .map(Self::role_from_record)
            .collect::<Result<Vec<_>, _>>()?;
        roles.sort_by(|a, b| a.role_key.cmp(&b.role_key));
        Ok(roles)
    }

    pub fn update_role(
        &self,
        tenant: TenantId,
        id_or_key: &str,
        display_name: Option<&str>,
        permissions: Option<Vec<String>>,
        active: Option<bool>,
    ) -> Result<RoleView, AppError> {
        let record = self.find_role_record(tenant, id_or_key)?;
        let mut view = Self::role_from_record(&record)?;
        if let Some(name) = display_name {
            let name = name.trim();
            if name.is_empty() || name.len() > 160 || name.chars().any(char::is_control) {
                return Err(AppError::validation("display_name is invalid"));
            }
            view.display_name = name.to_string();
        }
        if let Some(mut permissions) = permissions {
            validate_permissions(&mut permissions)?;
            view.permissions = permissions;
        }
        if let Some(active) = active {
            view.active = active;
        }
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("role serialization failed"))?;
        self.store()
            .update_with(KIND_ROLE, &record.key, &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        self.record_audit(
            AuthAuditEvent::new("auth.roles.updated", true)
                .tenant(tenant)
                .meta(json!({ "role_key": view.role_key })),
        );
        Ok(view)
    }

    pub fn delete_role(&self, tenant: TenantId, id_or_key: &str) -> Result<(), AppError> {
        let record = self.find_role_record(tenant, id_or_key)?;
        self.store().delete(KIND_ROLE, &record.key)?;
        for assignment in self
            .store()
            .list(KIND_ROLE_ASSIGNMENT, Some(tenant), None)?
        {
            if assignment.data.get("role_id").and_then(Value::as_str)
                == record.data.get("id").and_then(Value::as_str)
            {
                let _ = self.store().delete(KIND_ROLE_ASSIGNMENT, &assignment.key);
            }
        }
        self.record_audit(
            AuthAuditEvent::new("auth.roles.deleted", true)
                .tenant(tenant)
                .meta(json!({ "role_key": record.data.get("role_key") })),
        );
        Ok(())
    }

    pub fn assign_role(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
        role_id_or_key: &str,
    ) -> Result<(), AppError> {
        let role_record = self.find_role_record(tenant, role_id_or_key)?;
        let role = Self::role_from_record(&role_record)?;
        if !role.active {
            return Err(AppError::validation("role is inactive"));
        }
        if self
            .memberships()
            .active_for(principal_id, tenant)?
            .is_none()
        {
            return Err(AppError::not_found("membership"));
        }
        let key = format!("{tenant}:{principal_id}:{}", role.id);
        if self.store().get(KIND_ROLE_ASSIGNMENT, &key)?.is_some() {
            return Ok(());
        }
        let now = self.now();
        let data = json!({
            "tenant_id": tenant,
            "principal_id": principal_id,
            "role_id": role.id,
            "role_key": role.role_key,
            "assigned_at": now.unix_timestamp(),
        });
        self.store().insert(
            AuthRecord::new(KIND_ROLE_ASSIGNMENT, key, data, now)
                .tenant(tenant)
                .principal(principal_id),
        )?;
        self.record_audit(
            AuthAuditEvent::new("auth.roles.assigned", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "role_key": role.role_key })),
        );
        Ok(())
    }

    pub fn revoke_role_assignment(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
        role_id_or_key: &str,
    ) -> Result<(), AppError> {
        let role = self.get_role(tenant, role_id_or_key)?;
        let key = format!("{tenant}:{principal_id}:{}", role.id);
        self.store().delete(KIND_ROLE_ASSIGNMENT, &key)?;
        self.record_audit(
            AuthAuditEvent::new("auth.roles.revoked", true)
                .principal(principal_id)
                .tenant(tenant)
                .meta(json!({ "role_key": role.role_key })),
        );
        Ok(())
    }

    pub fn roles_for_principal(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
    ) -> Result<Vec<RoleView>, AppError> {
        let assignments =
            self.store()
                .list(KIND_ROLE_ASSIGNMENT, Some(tenant), Some(principal_id))?;
        let roles = self
            .store()
            .list(KIND_ROLE, Some(tenant), None)?
            .iter()
            .filter_map(|record| Self::role_from_record(record).ok())
            .filter(|role| role.active)
            .collect::<Vec<_>>();
        let role_ids: std::collections::BTreeSet<String> = assignments
            .iter()
            .filter_map(|record| {
                record
                    .data
                    .get("role_id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        Ok(roles
            .into_iter()
            .filter(|role| role_ids.contains(&role.id))
            .collect())
    }

    pub fn is_admin(&self, tenant: TenantId, principal_id: PrincipalId) -> bool {
        let capabilities: std::collections::BTreeSet<String> = self
            .roles_for_principal(tenant, principal_id)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|role| role.permissions)
            .collect();
        capabilities.contains("auth.admin")
            || capabilities.contains("identity.roles.manage")
            || capabilities.contains("identity.capabilities.grant")
    }

    // ------------------------------------------------------- organizations

    fn org_from_record(record: &AuthRecord) -> Result<OrganizationView, AppError> {
        serde_json::from_value(record.data.clone())
            .map_err(|_| AppError::internal("organization record is corrupt"))
    }

    pub fn create_organization(
        &self,
        name: &str,
        slug: &str,
        parent_id: Option<&str>,
    ) -> Result<OrganizationView, AppError> {
        let name = name.trim();
        if name.is_empty() || name.len() > 160 || name.chars().any(char::is_control) {
            return Err(AppError::validation("organization name is invalid"));
        }
        let slug = slug.trim().to_ascii_lowercase();
        if slug.is_empty()
            || slug.len() > 96
            || slug.starts_with('-')
            || slug.ends_with('-')
            || !slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return Err(AppError::validation("organization slug is invalid"));
        }
        if self.store().get(KIND_ORGANIZATION, &slug)?.is_some() {
            return Err(AppError::conflict("organization slug already exists"));
        }
        if let Some(parent) = parent_id {
            let parent_record = self
                .store()
                .get(KIND_ORGANIZATION, parent)?
                .or_else(|| {
                    self.store()
                        .list(KIND_ORGANIZATION, None, None)
                        .ok()?
                        .into_iter()
                        .find(|record| {
                            record.data.get("id").and_then(Value::as_str) == Some(parent)
                        })
                })
                .ok_or_else(|| AppError::not_found("parent organization"))?;
            let parent_slug = parent_record.key;
            let mut current = Some(parent_slug.clone());
            while let Some(slug_value) = current {
                if slug_value == slug {
                    return Err(AppError::validation("organization hierarchy cycle"));
                }
                current = self
                    .store()
                    .get(KIND_ORGANIZATION, &slug_value)?
                    .and_then(|record| {
                        record
                            .data
                            .get("parent_id")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    });
            }
        }
        let now = self.now();
        let view = OrganizationView {
            id: Uuid::now_v7().to_string(),
            name: name.to_string(),
            slug: slug.clone(),
            parent_id: parent_id.map(str::to_string),
            tenant_ids: Vec::new(),
            created_at: now,
        };
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("organization serialization failed"))?;
        self.store()
            .insert(AuthRecord::new(KIND_ORGANIZATION, slug, data, now))?;
        self.record_audit(
            AuthAuditEvent::new("auth.organizations.created", true)
                .meta(json!({ "organization_id": view.id, "slug": view.slug })),
        );
        Ok(view)
    }

    pub fn list_organizations(&self) -> Result<Vec<OrganizationView>, AppError> {
        let mut out = Vec::new();
        for record in self.store().list(KIND_ORGANIZATION, None, None)? {
            out.push(Self::org_from_record(&record)?);
        }
        out.sort_by(|a, b| a.slug.cmp(&b.slug));
        Ok(out)
    }

    pub fn link_tenant_to_organization(
        &self,
        slug: &str,
        tenant: TenantId,
    ) -> Result<OrganizationView, AppError> {
        let record = self
            .store()
            .get(KIND_ORGANIZATION, slug)?
            .ok_or_else(|| AppError::not_found("organization"))?;
        let mut view = Self::org_from_record(&record)?;
        if view.tenant_ids.iter().any(|id| id == &tenant.to_string()) {
            return Ok(view);
        }
        view.tenant_ids.push(tenant.to_string());
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("organization serialization failed"))?;
        self.store()
            .update_with(KIND_ORGANIZATION, slug, &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        let now = self.now();
        let link_key = tenant.to_string();
        let link_data = json!({ "organization_id": view.id, "organization_slug": view.slug, "tenant_id": tenant });
        if self.store().get(KIND_TENANT_LINK, &link_key)?.is_some() {
            self.store()
                .update_with(KIND_TENANT_LINK, &link_key, &mut |row| {
                    row.data = link_data.clone();
                    Ok(())
                })?;
        } else {
            self.store().insert(
                AuthRecord::new(KIND_TENANT_LINK, link_key, link_data, now).tenant(tenant),
            )?;
        }
        self.record_audit(
            AuthAuditEvent::new("auth.organizations.tenant_linked", true)
                .tenant(tenant)
                .meta(json!({ "organization_id": view.id, "slug": view.slug })),
        );
        Ok(view)
    }

    // -------------------------------------------------------- subscriptions

    fn plan_definition(plan_id: &str) -> Result<(Vec<String>, BTreeMap<String, i64>), AppError> {
        let mut quotas = BTreeMap::new();
        match plan_id {
            "free" => {
                quotas.insert("users".into(), 5);
                quotas.insert("api_calls".into(), 100);
                Ok((vec!["basic_access".into()], quotas))
            }
            "pro" => {
                quotas.insert("users".into(), 50);
                quotas.insert("api_calls".into(), 10_000);
                Ok((
                    vec![
                        "basic_access".into(),
                        "advanced_reporting".into(),
                        "sso".into(),
                    ],
                    quotas,
                ))
            }
            "enterprise" => {
                quotas.insert("users".into(), 10_000);
                quotas.insert("api_calls".into(), 10_000_000);
                Ok((
                    vec![
                        "basic_access".into(),
                        "advanced_reporting".into(),
                        "sso".into(),
                        "scim".into(),
                        "audit_export".into(),
                    ],
                    quotas,
                ))
            }
            other => Err(AppError::validation(format!(
                "unknown subscription plan {other}"
            ))),
        }
    }

    pub fn assign_subscription(
        &self,
        tenant: TenantId,
        plan_id: &str,
        current_usage: BTreeMap<String, i64>,
    ) -> Result<SubscriptionView, AppError> {
        let (features, quotas) = Self::plan_definition(plan_id)?;
        let now = self.now();
        let view = SubscriptionView {
            tenant_id: tenant,
            plan_id: plan_id.to_string(),
            status: "active".into(),
            features,
            quotas,
            current_usage,
            assigned_at: now,
        };
        let data = serde_json::to_value(&view)
            .map_err(|_| AppError::internal("subscription serialization failed"))?;
        let key = tenant.to_string();
        if self.store().get(KIND_SUBSCRIPTION, &key)?.is_some() {
            self.store()
                .update_with(KIND_SUBSCRIPTION, &key, &mut |row| {
                    row.data = data.clone();
                    Ok(())
                })?;
        } else {
            self.store()
                .insert(AuthRecord::new(KIND_SUBSCRIPTION, key, data, now).tenant(tenant))?;
        }
        self.record_audit(
            AuthAuditEvent::new("auth.subscription.assigned", true)
                .tenant(tenant)
                .meta(json!({ "plan_id": plan_id })),
        );
        Ok(view)
    }

    pub fn get_subscription(&self, tenant: TenantId) -> Result<Option<SubscriptionView>, AppError> {
        let Some(record) = self.store().get(KIND_SUBSCRIPTION, &tenant.to_string())? else {
            return Ok(None);
        };
        serde_json::from_value(record.data)
            .map(Some)
            .map_err(|_| AppError::internal("subscription record is corrupt"))
    }

    pub fn check_feature_access(&self, tenant: TenantId, feature: &str) -> Result<bool, AppError> {
        Ok(self
            .get_subscription(tenant)?
            .filter(|sub| sub.status == "active" || sub.status == "trialing")
            .is_some_and(|sub| sub.features.iter().any(|item| item == feature)))
    }

    pub fn record_usage(
        &self,
        tenant: TenantId,
        resource: &str,
        amount: i64,
    ) -> Result<SubscriptionView, AppError> {
        if amount < 0 {
            return Err(AppError::validation("usage amount must be non-negative"));
        }
        let mut sub = self
            .get_subscription(tenant)?
            .ok_or_else(|| AppError::validation("no subscription"))?;
        let current = sub.current_usage.entry(resource.to_string()).or_insert(0);
        *current = current.saturating_add(amount);
        if let Some(limit) = sub.quotas.get(resource) {
            if *current > *limit {
                return Err(AppError::cap_limit("subscription quota exceeded"));
            }
        }
        self.assign_subscription(tenant, &sub.plan_id, sub.current_usage)
    }

    // -------------------------------------------------- sessions and audit

    pub fn list_session_families(
        &self,
        tenant: TenantId,
        principal: Option<PrincipalId>,
    ) -> Result<Vec<SessionFamilyView>, AppError> {
        let mut out = Vec::new();
        for record in self
            .store()
            .list(KIND_REFRESH_FAMILY, Some(tenant), principal)?
        {
            let principal_id: PrincipalId = serde_json::from_value(
                record
                    .data
                    .get("principal_id")
                    .cloned()
                    .unwrap_or(Value::Null),
            )
            .map_err(|_| AppError::internal("session family record is corrupt"))?;
            out.push(SessionFamilyView {
                family_id: record.key,
                principal_id,
                tenant_id: tenant,
                revoked_at: record.data.get("revoked_at").and_then(Value::as_i64),
                client_id: record
                    .data
                    .get("client_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        }
        Ok(out)
    }

    pub fn list_users(&self, tenant: TenantId) -> Result<Vec<UserView>, AppError> {
        let mut out = Vec::new();
        for principal in self.principals().list_all()? {
            if self.memberships().find(principal.id, tenant)?.is_some() {
                out.push(self.user_view(&principal, Some(tenant)));
            }
        }
        out.sort_by_key(|user| user.created_at);
        Ok(out)
    }

    pub fn get_user(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
    ) -> Result<UserView, AppError> {
        let principal = self
            .principals()
            .by_id(principal_id)?
            .filter(|_| {
                self.memberships()
                    .find(principal_id, tenant)
                    .ok()
                    .flatten()
                    .is_some()
            })
            .ok_or_else(|| AppError::not_found("user"))?;
        Ok(self.user_view(&principal, Some(tenant)))
    }

    pub fn ban_user(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
    ) -> Result<UserView, AppError> {
        self.get_user(tenant, principal_id)?;
        self.set_principal_status_scoped(principal_id, PrincipalStatus::Suspended, Some(tenant))
    }

    pub fn activate_user(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
    ) -> Result<UserView, AppError> {
        self.get_user(tenant, principal_id)?;
        if let Some(membership) = self.memberships().find(principal_id, tenant)? {
            self.memberships()
                .update_status(membership.id, eghil_identity::MembershipStatus::Active)?;
        }
        self.set_principal_status_scoped(principal_id, PrincipalStatus::Active, Some(tenant))
    }

    pub fn list_audit_events(
        &self,
        tenant: Option<TenantId>,
        limit: usize,
    ) -> Result<Vec<Value>, AppError> {
        let mut records = self.store().list(KIND_AUDIT_EVENT, tenant, None)?;
        records.sort_by_key(|record| record.created_at);
        records.reverse();
        Ok(records
            .into_iter()
            .take(limit.min(1000))
            .map(|record| record.data)
            .collect())
    }
}
