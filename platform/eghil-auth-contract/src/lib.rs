//! Persistence port for auth-owned records.
//!
//! Core accounts, credentials and memberships stay on the framework's existing
//! `PrincipalStore` / `CredentialStore` / `MembershipStore` ports. This port
//! holds the additive auth data: challenges, MFA factors, refresh families,
//! OIDC/SAML/SCIM configuration, passkeys, roles and risk history. A single
//! generic record shape keeps the Postgres and MySQL adapters small and makes
//! the in-memory implementation isomorphic to them.

use std::collections::BTreeMap;
use std::sync::RwLock;

use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AuthRecord {
    pub id: Uuid,
    pub kind: String,
    pub key: String,
    pub tenant_id: Option<TenantId>,
    pub principal_id: Option<PrincipalId>,
    pub data: Value,
    pub expires_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl AuthRecord {
    pub fn new(
        kind: impl Into<String>,
        key: impl Into<String>,
        data: Value,
        now: OffsetDateTime,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            kind: kind.into(),
            key: key.into(),
            tenant_id: None,
            principal_id: None,
            data,
            expires_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn tenant(mut self, tenant: TenantId) -> Self {
        self.tenant_id = Some(tenant);
        self
    }

    pub fn principal(mut self, principal: PrincipalId) -> Self {
        self.principal_id = Some(principal);
        self
    }

    pub fn expires(mut self, at: OffsetDateTime) -> Self {
        self.expires_at = Some(at);
        self
    }

    pub fn expired(&self, now: OffsetDateTime) -> bool {
        self.expires_at.is_some_and(|deadline| now >= deadline)
    }
}

/// Storage port. All methods are synchronous, matching the framework's
/// identity/token stores (SQL adapters bridge with their existing `block_on`).
pub trait AuthStore: Send + Sync {
    fn insert(&self, record: AuthRecord) -> Result<AuthRecord, AppError>;
    fn get(&self, kind: &str, key: &str) -> Result<Option<AuthRecord>, AppError>;
    fn get_by_id(&self, id: Uuid) -> Result<Option<AuthRecord>, AppError>;
    fn update(&self, record: AuthRecord) -> Result<AuthRecord, AppError>;
    /// Atomically load a record, apply `update` under the store lock/row lock,
    /// and persist it. This is the compare-and-consume edge for one-time
    /// challenges and refresh-token rotation: a losing concurrent caller sees
    /// the updated state on a subsequent read, never a duplicate success.
    fn update_with(
        &self,
        kind: &str,
        key: &str,
        update: &mut dyn FnMut(&mut AuthRecord) -> Result<(), AppError>,
    ) -> Result<AuthRecord, AppError>;
    fn delete(&self, kind: &str, key: &str) -> Result<(), AppError>;
    fn list(
        &self,
        kind: &str,
        tenant: Option<TenantId>,
        principal: Option<PrincipalId>,
    ) -> Result<Vec<AuthRecord>, AppError>;
    fn purge_expired(&self, now: OffsetDateTime) -> Result<usize, AppError>;
}

/// In-memory store for degraded boots and tests. Not durable across restarts.
#[derive(Default)]
pub struct InMemoryAuthStore {
    rows: RwLock<BTreeMap<Uuid, AuthRecord>>,
}

impl InMemoryAuthStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shared() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::new())
    }
}

impl AuthStore for InMemoryAuthStore {
    fn insert(&self, record: AuthRecord) -> Result<AuthRecord, AppError> {
        let mut rows = self.rows.write().unwrap();
        if rows
            .values()
            .any(|row| row.kind == record.kind && row.key == record.key)
        {
            return Err(AppError::conflict("auth record already exists"));
        }
        rows.insert(record.id, record.clone());
        Ok(record)
    }

    fn get(&self, kind: &str, key: &str) -> Result<Option<AuthRecord>, AppError> {
        Ok(self
            .rows
            .read()
            .unwrap()
            .values()
            .find(|row| row.kind == kind && row.key == key)
            .cloned())
    }

    fn get_by_id(&self, id: Uuid) -> Result<Option<AuthRecord>, AppError> {
        Ok(self.rows.read().unwrap().get(&id).cloned())
    }

    fn update(&self, mut record: AuthRecord) -> Result<AuthRecord, AppError> {
        let mut rows = self.rows.write().unwrap();
        let current = rows
            .get(&record.id)
            .ok_or_else(|| AppError::not_found("auth record"))?;
        if current.kind != record.kind || current.key != record.key {
            return Err(AppError::validation(
                "auth record kind/key is immutable on update",
            ));
        }
        record.created_at = current.created_at;
        record.updated_at = OffsetDateTime::now_utc();
        rows.insert(record.id, record.clone());
        Ok(record)
    }

    fn update_with(
        &self,
        kind: &str,
        key: &str,
        update: &mut dyn FnMut(&mut AuthRecord) -> Result<(), AppError>,
    ) -> Result<AuthRecord, AppError> {
        let mut rows = self.rows.write().unwrap();
        let id = rows
            .values()
            .find(|row| row.kind == kind && row.key == key)
            .map(|row| row.id)
            .ok_or_else(|| AppError::not_found("auth record"))?;
        let current = rows
            .get_mut(&id)
            .ok_or_else(|| AppError::not_found("auth record"))?;
        update(current)?;
        current.updated_at = OffsetDateTime::now_utc();
        Ok(current.clone())
    }

    fn delete(&self, kind: &str, key: &str) -> Result<(), AppError> {
        let mut rows = self.rows.write().unwrap();
        let id = rows
            .values()
            .find(|row| row.kind == kind && row.key == key)
            .map(|row| row.id);
        if let Some(id) = id {
            rows.remove(&id);
        }
        Ok(())
    }

    fn list(
        &self,
        kind: &str,
        tenant: Option<TenantId>,
        principal: Option<PrincipalId>,
    ) -> Result<Vec<AuthRecord>, AppError> {
        Ok(self
            .rows
            .read()
            .unwrap()
            .values()
            .filter(|row| {
                row.kind == kind
                    && tenant.is_none_or(|t| row.tenant_id == Some(t))
                    && principal.is_none_or(|p| row.principal_id == Some(p))
            })
            .cloned()
            .collect())
    }

    fn purge_expired(&self, now: OffsetDateTime) -> Result<usize, AppError> {
        let mut rows = self.rows.write().unwrap();
        let before = rows.len();
        rows.retain(|_, row| !row.expired(now));
        Ok(before - rows.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_kind_key_and_list_filters() {
        let store = InMemoryAuthStore::new();
        let tenant = TenantId::new();
        let principal = PrincipalId::new();
        let now = OffsetDateTime::now_utc();
        let rec = AuthRecord::new("challenge", "abc", serde_json::json!({"x": 1}), now)
            .tenant(tenant)
            .principal(principal);
        store.insert(rec.clone()).unwrap();
        assert!(store
            .insert(AuthRecord::new(
                "challenge",
                "abc",
                serde_json::json!({}),
                now
            ))
            .is_err());
        assert_eq!(
            store
                .list("challenge", Some(tenant), Some(principal))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            store
                .list("challenge", Some(TenantId::new()), None)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(store.list("other", None, None).unwrap().len(), 0);
        let mut updated = rec;
        updated.data = serde_json::json!({"x": 2});
        assert_eq!(store.update(updated).unwrap().data["x"], 2);
        store.delete("challenge", "abc").unwrap();
        assert!(store.get("challenge", "abc").unwrap().is_none());
    }
}
