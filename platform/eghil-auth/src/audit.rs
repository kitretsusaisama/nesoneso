//! Auth event sink. The native service emits security events to this port; a
//! host wires an immutable audit writer (hash-chained `audit_records`) while
//! tests and degraded boots use the in-memory sink.

use std::sync::{Arc, Mutex};

use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthAuditEvent {
    pub id: Uuid,
    pub event: String,
    pub success: bool,
    #[serde(default)]
    pub principal_id: Option<PrincipalId>,
    #[serde(default)]
    pub tenant_id: Option<TenantId>,
    #[serde(default)]
    pub actor_id: Option<PrincipalId>,
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub metadata: Value,
    #[serde(with = "time::serde::iso8601")]
    pub occurred_at: OffsetDateTime,
}

impl AuthAuditEvent {
    pub fn new(event: &str, success: bool) -> Self {
        Self {
            id: Uuid::now_v7(),
            event: event.to_string(),
            success,
            principal_id: None,
            tenant_id: None,
            actor_id: None,
            ip: None,
            user_agent: None,
            metadata: Value::Null,
            occurred_at: OffsetDateTime::now_utc(),
        }
    }

    pub fn principal(mut self, id: PrincipalId) -> Self {
        self.principal_id = Some(id);
        self
    }

    pub fn actor(mut self, id: PrincipalId) -> Self {
        self.actor_id = Some(id);
        self
    }

    pub fn tenant(mut self, id: TenantId) -> Self {
        self.tenant_id = Some(id);
        self
    }

    pub fn meta(mut self, value: Value) -> Self {
        self.metadata = value;
        self
    }
}

pub trait AuthAuditSink: Send + Sync {
    fn record(&self, event: AuthAuditEvent) -> Result<(), AppError>;
}

/// Log-only fallback. Never logs credentials, tokens, OTP codes or PII.
pub struct TracingAuditSink;

impl AuthAuditSink for TracingAuditSink {
    fn record(&self, event: AuthAuditEvent) -> Result<(), AppError> {
        tracing::info!(
            target: "eghil::auth::audit",
            event = %event.event,
            success = event.success,
            principal_id = ?event.principal_id,
            tenant_id = ?event.tenant_id,
            actor_id = ?event.actor_id,
            "auth event"
        );
        Ok(())
    }
}

/// Process-local captured sink for tests and degraded development boots.
#[derive(Default)]
pub struct InMemoryAuditSink {
    events: Mutex<Vec<AuthAuditEvent>>,
}

impl InMemoryAuditSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shared() -> Arc<Self> {
        Arc::new(Self::new())
    }

    pub fn events(&self) -> Vec<AuthAuditEvent> {
        self.events.lock().unwrap().clone()
    }

    pub fn events_named(&self, name: &str) -> Vec<AuthAuditEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.event == name)
            .cloned()
            .collect()
    }
}

impl AuthAuditSink for InMemoryAuditSink {
    fn record(&self, event: AuthAuditEvent) -> Result<(), AppError> {
        let mut events = self.events.lock().unwrap();
        if events.len() >= 10_000 {
            events.remove(0);
        }
        events.push(event);
        Ok(())
    }
}
