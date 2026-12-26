//! Policy engine evaluating authorization access decisions.

use super::decision_cache::DecisionCache;
use super::permission::Permission;
use super::role::Role;
use kernel::digest::content::ContentDigest;
use kernel::error::AppError;
use kernel::identity::TenantId;
use std::collections::HashMap;

/// Evaluates access decisions across roles and explicit permission grants.
#[derive(Default)]
pub struct PolicyEvaluator {
    roles: HashMap<String, Role>,
    cache: DecisionCache,
    policy_version: u64,
}

impl PolicyEvaluator {
    pub fn new() -> Self {
        Self {
            roles: HashMap::new(),
            cache: DecisionCache::new(),
            policy_version: 0,
        }
    }

    pub fn register_role(&mut self, role: Role) {
        self.roles.insert(role.name.clone(), role);
        self.policy_version = self.policy_version.wrapping_add(1);
        self.cache.invalidate();
    }

    pub fn check_permission(
        &self,
        assigned_roles: &[String],
        required_permission: &Permission,
    ) -> Result<(), AppError> {
        for role_name in assigned_roles {
            if let Some(role) = self.roles.get(role_name) {
                if role.allows(required_permission) {
                    return Ok(());
                }
            }
        }
        Err(AppError::forbidden(format!(
            "Missing required permission: {}",
            required_permission
        )))
    }

    /// Evaluates permission with caching by subject, role set, tenant, and policy version.
    pub fn check_permission_cached(
        &self,
        subject: &str,
        assigned_roles: &[String],
        required_permission: &Permission,
    ) -> Result<(), AppError> {
        self.check_permission_cached_scoped(None, subject, assigned_roles, required_permission)
    }

    /// Evaluates permission with a tenant-scoped cache key.
    pub fn check_permission_cached_for_tenant(
        &self,
        tenant_id: &TenantId,
        subject: &str,
        assigned_roles: &[String],
        required_permission: &Permission,
    ) -> Result<(), AppError> {
        self.check_permission_cached_scoped(
            Some(tenant_id),
            subject,
            assigned_roles,
            required_permission,
        )
    }

    fn check_permission_cached_scoped(
        &self,
        tenant_id: Option<&TenantId>,
        subject: &str,
        assigned_roles: &[String],
        required_permission: &Permission,
    ) -> Result<(), AppError> {
        let cache_key = self.cache_key(tenant_id, subject, assigned_roles);
        if let Some(allowed) = self.cache.get(&cache_key, required_permission) {
            return if allowed {
                Ok(())
            } else {
                Err(AppError::forbidden(format!(
                    "Missing required permission: {}",
                    required_permission
                )))
            };
        }

        let result = self.check_permission(assigned_roles, required_permission);
        self.cache
            .insert(&cache_key, required_permission.clone(), result.is_ok());
        result
    }

    fn cache_key(
        &self,
        tenant_id: Option<&TenantId>,
        subject: &str,
        assigned_roles: &[String],
    ) -> String {
        let mut roles: Vec<&str> = assigned_roles.iter().map(String::as_str).collect();
        roles.sort_unstable();
        roles.dedup();
        let tenant = tenant_id.map(|id| id.to_string()).unwrap_or_default();
        let canonical = format!(
            "v{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.policy_version,
            tenant,
            subject,
            roles.join("\u{1f}")
        );
        ContentDigest::of_bytes(canonical.as_bytes()).to_hex()
    }

    /// Evaluates tenant-scoped permission ensuring caller cannot access another tenant's resource (AUTHZ-001).
    pub fn check_tenant_permission(
        &self,
        caller_tenant: &TenantId,
        target_tenant: &TenantId,
        assigned_roles: &[String],
        required_permission: &Permission,
    ) -> Result<(), AppError> {
        if caller_tenant != target_tenant {
            return Err(AppError::forbidden(format!(
                "Tenant boundary violation: caller {caller_tenant} cannot access resource of tenant {target_tenant}"
            )));
        }
        self.check_permission(assigned_roles, required_permission)
    }

    /// Invalidates all cached authorization decisions.
    pub fn invalidate_cache(&self) {
        self.cache.invalidate();
    }
}
