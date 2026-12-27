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

/// Recursively mask PII in audit metadata or export values. Emails, phone
/// numbers, IP addresses and common secret/token keys are redacted while
/// preserving enough shape for correlation.
pub fn mask_pii(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let lower = key.to_ascii_lowercase();
                    let sensitive = [
                        "password",
                        "secret",
                        "token",
                        "authorization",
                        "cookie",
                        "otp",
                        "code",
                        "refresh",
                        "access_token",
                        "client_secret",
                        "private_key",
                    ]
                    .iter()
                    .any(|needle| lower.contains(needle));
                    if sensitive {
                        (key.clone(), Value::String("[REDACTED]".into()))
                    } else if lower.contains("email")
                        || lower.contains("phone")
                        || lower.contains("ip")
                        || lower == "user_agent"
                    {
                        (key.clone(), Value::String("[MASKED]".into()))
                    } else {
                        (key.clone(), mask_pii(value))
                    }
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(mask_pii).collect()),
        Value::String(text) => Value::String(mask_text_pii(text)),
        other => other.clone(),
    }
}

fn mask_text_pii(text: &str) -> String {
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        if token.contains('@') && token.contains('.') {
            out.push("[MASKED_EMAIL]".to_string());
        } else if token.parse::<std::net::IpAddr>().is_ok() {
            out.push("[MASKED_IP]".to_string());
        } else if token.len() >= 7
            && token.starts_with('+')
            && token[1..].chars().all(|c| c.is_ascii_digit())
        {
            out.push("[MASKED_PHONE]".to_string());
        } else {
            out.push(token.to_string());
        }
    }
    out.join(" ")
}

/// CEF escaping per ArcSight: backslashes, pipes, newlines.
fn cef_escape(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('\n', " ")
        .replace('\r', " ")
}

/// Serialize an audit event as a CEF line compatible with the source format
/// (`CEF:0|AuthPlatform|SSO|1.0|action|action|severity|...`).
pub fn event_to_cef(event: &Value) -> String {
    let action = event
        .get("event")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let actor = event
        .get("actor_id")
        .and_then(Value::as_str)
        .or_else(|| event.get("principal_id").and_then(Value::as_str))
        .unwrap_or("-");
    let resource = event
        .get("principal_id")
        .and_then(Value::as_str)
        .or_else(|| event.get("tenant_id").and_then(Value::as_str))
        .unwrap_or("-");
    let success = event
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let severity = if success { "3" } else { "7" };
    let ext = format!(
        "act={} msg={} outcome={} tenant={}",
        cef_escape(actor),
        cef_escape(resource),
        if success { "success" } else { "failure" },
        cef_escape(
            event
                .get("tenant_id")
                .and_then(Value::as_str)
                .unwrap_or("-")
        )
    );
    format!(
        "CEF:0|AuthPlatform|SSO|1.0|{}|{}|{}|{}",
        cef_escape(action),
        cef_escape(action),
        severity,
        ext
    )
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Export audit events in json, csv, ndjson or cef form. Metadata is masked
/// when `mask` is true.
pub fn export_events(events: &[Value], format: &str, mask: bool) -> Result<String, AppError> {
    let rows: Vec<Value> = events
        .iter()
        .map(|event| if mask { mask_pii(event) } else { event.clone() })
        .collect();
    match format.to_ascii_lowercase().as_str() {
        "json" => serde_json::to_string(&rows)
            .map_err(|_| AppError::internal("audit export serialization failed")),
        "ndjson" | "jsonl" => {
            let mut out = String::new();
            for row in &rows {
                out.push_str(
                    &serde_json::to_string(row)
                        .map_err(|_| AppError::internal("audit export serialization failed"))?,
                );
                out.push('\n');
            }
            Ok(out)
        }
        "cef" => Ok(rows.iter().map(event_to_cef).collect::<Vec<_>>().join("\n")),
        "csv" => {
            let mut out = String::from(
                "id,event,success,principal_id,tenant_id,actor_id,ip,user_agent,occurred_at,audit_sequence,prev_hash,hash,metadata\n",
            );
            for row in &rows {
                let field = |key: &str| {
                    let value = row.get(key).cloned().unwrap_or(Value::Null);
                    let text = match value {
                        Value::Null => String::new(),
                        Value::String(text) => text,
                        other => other.to_string(),
                    };
                    csv_escape(&text)
                };
                out.push_str(&format!(
                    "{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                    field("id"),
                    field("event"),
                    field("success"),
                    field("principal_id"),
                    field("tenant_id"),
                    field("actor_id"),
                    field("ip"),
                    field("user_agent"),
                    field("occurred_at"),
                    field("audit_sequence"),
                    field("prev_hash"),
                    field("hash"),
                    field("metadata"),
                ));
            }
            Ok(out)
        }
        other => Err(AppError::validation(format!(
            "unsupported audit export format: {other}"
        ))),
    }
}
