//! Audit-chain integrity, export formats, retention, GDPR data subject
//! requests and security posture snapshots.

use eghil_foundation::{AppError, PrincipalId, TenantId};
use eghil_identity::{MembershipStatus, PrincipalStatus};
use serde_json::{json, Value};
use time::OffsetDateTime;

use crate::audit::{export_events, mask_pii, AuthAuditEvent};
use crate::mfa::sha256_hex;
use crate::service::{
    AuthService, KIND_AUDIT_EVENT, KIND_LOGIN_EVENT, KIND_MFA_TOTP, KIND_PASSKEY,
    KIND_PHONE_VERIFIED, KIND_PROFILE, KIND_REFRESH_FAMILY,
};
use crate::store::AuthRecord;

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

impl AuthService {
    /// Return every audit event visible to `tenant` (or all tenants for the
    /// platform operator), ordered oldest first for deterministic exports.
    pub fn audit_events_ascending(
        &self,
        tenant: Option<TenantId>,
        limit: usize,
    ) -> Result<Vec<Value>, AppError> {
        let mut records = self.store().list(KIND_AUDIT_EVENT, tenant, None)?;
        records.sort_by_key(|record| {
            (
                record
                    .data
                    .get("audit_sequence")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                record.created_at,
            )
        });
        if records.len() > limit {
            records = records.split_off(records.len() - limit);
        }
        Ok(records.into_iter().map(|record| record.data).collect())
    }

    pub fn export_audit_events(
        &self,
        tenant: Option<TenantId>,
        format: &str,
        mask: bool,
        limit: usize,
    ) -> Result<String, AppError> {
        let events = self.audit_events_ascending(tenant, limit.clamp(1, 10_000))?;
        export_events(&events, format, mask)
    }

    /// Verify the persisted hash chain across every audit event. Any mutation,
    /// deletion in the middle, reorder or forged link is reported.
    pub fn verify_audit_chain(&self) -> Result<Value, AppError> {
        let mut records = self.store().list(KIND_AUDIT_EVENT, None, None)?;
        records.sort_by_key(|record| {
            record
                .data
                .get("audit_sequence")
                .and_then(Value::as_u64)
                .unwrap_or(u64::MAX)
        });
        let mut previous_hash: Option<String> = None;
        let mut previous_sequence: Option<u64> = None;
        let mut verified = 0usize;
        for (index, record) in records.iter().enumerate() {
            let data = &record.data;
            let sequence = data
                .get("audit_sequence")
                .and_then(Value::as_u64)
                .ok_or_else(|| AppError::validation("audit record missing chain sequence"))?;
            let prev_hash = data
                .get("prev_hash")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::validation("audit record missing prev_hash"))?;
            let stored_hash = data
                .get("hash")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::validation("audit record missing hash"))?;
            if let (Some(prev_seq), Some(prev)) = (previous_sequence, previous_hash.as_deref()) {
                if sequence != prev_seq.saturating_add(1) {
                    return Ok(json!({
                        "valid": false,
                        "events": records.len(),
                        "verified": verified,
                        "broken_at": index,
                        "reason": "sequence_gap",
                    }));
                }
                if prev_hash != prev {
                    return Ok(json!({
                        "valid": false,
                        "events": records.len(),
                        "verified": verified,
                        "broken_at": index,
                        "reason": "prev_hash_mismatch",
                    }));
                }
            }
            let mut base = data.clone();
            if let Value::Object(map) = &mut base {
                map.remove("payload_hash");
                map.remove("audit_sequence");
                map.remove("prev_hash");
                map.remove("hash");
            }
            let computed_payload = sha256_hex(&serde_json::to_string(&base).unwrap_or_default());
            let stored_payload = data
                .get("payload_hash")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !stored_payload.is_empty() && computed_payload != stored_payload {
                return Ok(json!({
                    "valid": false,
                    "events": records.len(),
                    "verified": verified,
                    "broken_at": index,
                    "reason": "payload_tampered",
                }));
            }
            let expected_hash =
                sha256_hex(&format!("{}:{}:{}", stored_payload, prev_hash, sequence));
            if expected_hash != stored_hash {
                return Ok(json!({
                    "valid": false,
                    "events": records.len(),
                    "verified": verified,
                    "broken_at": index,
                    "reason": "hash_mismatch",
                }));
            }
            previous_hash = Some(stored_hash.to_string());
            previous_sequence = Some(sequence);
            verified += 1;
        }
        Ok(json!({
            "valid": true,
            "events": records.len(),
            "verified": verified,
            "last_sequence": previous_sequence,
            "last_hash": previous_hash,
        }))
    }

    /// Retention: remove audit events older than `cutoff`. When every event is
    /// removed the chain head is reset to genesis so new events start cleanly.
    pub fn purge_audit_events(&self, cutoff: OffsetDateTime) -> Result<usize, AppError> {
        let records = self.store().list(KIND_AUDIT_EVENT, None, None)?;
        let mut removed = 0usize;
        let mut remaining = 0usize;
        for record in records {
            if record.created_at < cutoff {
                self.store().delete(KIND_AUDIT_EVENT, &record.key)?;
                removed += 1;
            } else {
                remaining += 1;
            }
        }
        if removed > 0 && remaining == 0 {
            let now = self.now();
            let head = json!({
                "sequence": 0,
                "hash": GENESIS_HASH,
                "updated_at": now.unix_timestamp(),
                "reset_reason": "retention_purge",
            });
            if self
                .store()
                .get(crate::service::KIND_AUDIT_CHAIN_HEAD, "head")?
                .is_some()
            {
                self.store().update_with(
                    crate::service::KIND_AUDIT_CHAIN_HEAD,
                    "head",
                    &mut |row| {
                        row.data = head.clone();
                        Ok(())
                    },
                )?;
            } else {
                self.store().insert(AuthRecord::new(
                    crate::service::KIND_AUDIT_CHAIN_HEAD,
                    "head",
                    head,
                    now,
                ))?;
            }
        }
        self.record_audit(
            AuthAuditEvent::new("auth.audit.retention_purged", true)
                .meta(json!({ "removed": removed, "cutoff": cutoff.unix_timestamp() })),
        );
        Ok(removed)
    }

    pub fn audit_events_masked(
        &self,
        tenant: Option<TenantId>,
        limit: usize,
        mask: bool,
    ) -> Result<Vec<Value>, AppError> {
        let events = self.audit_events_ascending(tenant, limit)?;
        Ok(if mask {
            events.iter().map(mask_pii).collect()
        } else {
            events
        })
    }

    /// GDPR Article 15/20 style export of everything the system holds about a
    /// principal (secrets omitted, metadata masked where sensitive).
    pub fn export_user_data(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
    ) -> Result<Value, AppError> {
        self.get_user(tenant, principal_id)?;
        let principal = self
            .principals()
            .by_id(principal_id)?
            .ok_or_else(|| AppError::not_found("user"))?;
        let profile = self
            .store()
            .get(KIND_PROFILE, &principal_id.to_string())?
            .map(|record| record.data)
            .unwrap_or(Value::Null);
        let roles = self.roles_for_principal(tenant, principal_id)?;
        let sessions = self.list_session_families(tenant, Some(principal_id))?;
        let login_history: Vec<Value> = self
            .store()
            .list(KIND_LOGIN_EVENT, Some(tenant), Some(principal_id))?
            .into_iter()
            .map(|record| record.data)
            .collect();
        let audit: Vec<Value> = self
            .store()
            .list(KIND_AUDIT_EVENT, Some(tenant), Some(principal_id))?
            .into_iter()
            .map(|record| mask_pii(&record.data))
            .collect();
        let mfa_enabled = self
            .store()
            .get(KIND_MFA_TOTP, &principal_id.to_string())?
            .and_then(|record| record.data.get("confirmed").and_then(Value::as_bool))
            .unwrap_or(false);
        let passkeys = self
            .store()
            .list(KIND_PASSKEY, Some(tenant), Some(principal_id))?
            .into_iter()
            .map(|record| {
                json!({
                    "id": record.key,
                    "name": record.data.get("name"),
                    "created_at": record.data.get("created_at"),
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "exported_at": self.now().format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
            "principal": {
                "id": principal.id,
                "email": principal.email,
                "phone": principal.phone,
                "status": principal.status,
                "email_verified_at": principal.email_verified_at,
                "phone_verified": self.phone_verified(principal.id),
                "created_at": principal.created_at,
            },
            "tenant_id": tenant,
            "profile": profile,
            "roles": roles,
            "sessions": sessions,
            "login_history": login_history,
            "passkeys": passkeys,
            "audit_events": audit,
            "mfa_enabled": mfa_enabled,
            "password_status": self.password_status(principal_id, tenant).ok(),
        }))
    }

    /// GDPR Article 17 erasure: deactivate and anonymize the principal, revoke
    /// sessions and memberships, and delete profile/MFA/passkey/login records.
    pub fn erase_user_data(
        &self,
        tenant: TenantId,
        principal_id: PrincipalId,
    ) -> Result<Value, AppError> {
        self.get_user(tenant, principal_id)?;
        for record in self.list_session_families(tenant, Some(principal_id))? {
            let _ = self.revoke_family(&record.family_id, "gdpr_erasure");
        }
        if let Some(membership) = self.memberships().find(principal_id, tenant)? {
            let _ = self
                .memberships()
                .update_status(membership.id, MembershipStatus::Revoked);
        }
        let _ =
            self.set_principal_status_scoped(principal_id, PrincipalStatus::Deleted, Some(tenant));
        let _ = self.principals().update_contact(principal_id, None, None);
        let mut deleted = 0usize;
        let named_key = principal_id.to_string();
        for (kind, key) in [
            (KIND_PROFILE, named_key.clone()),
            (KIND_PHONE_VERIFIED, named_key.clone()),
            (KIND_MFA_TOTP, named_key.clone()),
            (crate::service::KIND_PASSWORD_HISTORY, named_key.clone()),
            (crate::service::KIND_CHALLENGE, named_key.clone()),
            (crate::service::KIND_MFA_TICKET, named_key.clone()),
        ] {
            if self.store().get(kind, &key)?.is_some() {
                self.store().delete(kind, &key)?;
                deleted += 1;
            }
        }
        for kind in [KIND_PASSKEY, KIND_LOGIN_EVENT, KIND_REFRESH_FAMILY] {
            for record in self.store().list(kind, Some(tenant), Some(principal_id))? {
                if kind == KIND_REFRESH_FAMILY {
                    let _ = self.revoke_family(&record.key, "gdpr_erasure");
                } else {
                    self.store().delete(kind, &record.key)?;
                    deleted += 1;
                }
            }
        }
        self.record_audit(
            AuthAuditEvent::new("auth.gdpr.user_erased", true)
                .tenant(tenant)
                .principal(principal_id)
                .meta(json!({ "deleted_records": deleted })),
        );
        Ok(json!({
            "erased": true,
            "principal_id": principal_id,
            "deleted_records": deleted,
        }))
    }

    pub fn security_posture(&self) -> Value {
        let active_kid = self.jwt().active_kid().to_string();
        json!({
            "issuer": self.config().issuer,
            "active_jwt_kid": active_kid,
            "jwks_kids": self.jwt().jwks()["keys"].as_array().map(|keys| {
                keys.iter().filter_map(|key| key.get("kid").and_then(Value::as_str).map(str::to_string)).collect::<Vec<_>>()
            }).unwrap_or_default(),
            "password_policy": self.password_policy(None),
            "audit_chain": self.verify_audit_chain().ok(),
            "risk": {
                "mfa_threshold": RiskThresholds::from_service(self),
            },
            "sessions_enabled": self.sessions().is_some(),
            "rate_limit_enabled": self.throttle_present(),
            "cache": self.cache().map(|cache| cache.snapshot()),
        })
    }
}

struct RiskThresholds;

impl RiskThresholds {
    fn from_service(service: &AuthService) -> Value {
        // The configured thresholds are fixed defaults unless a host injects a
        // custom engine; expose the safe defaults for dashboards.
        let _ = service;
        json!({ "mfa_threshold": 0.30, "block_threshold": 0.85 })
    }
}
