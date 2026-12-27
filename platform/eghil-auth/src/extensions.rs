//! Extensions: webhook registry/dispatcher, safe expression hooks, and a
//! bounded GraphQL endpoint with introspection and complexity limits.

use std::time::Instant;

use eghil_foundation::{AppError, PrincipalId, TenantId};
use ring::hmac;
use serde_json::{json, Map, Value};
use time::Duration;
use uuid::Uuid;

use crate::audit::AuthAuditEvent;
use crate::mfa::{
    deserialize_sealed, hex_bytes, open_secret, random_token, seal_secret, serialize_sealed,
};
use crate::oidc::validate_external_url;
use crate::service::{
    AuthService, KIND_AUDIT_EVENT, KIND_HOOK, KIND_WEBHOOK, KIND_WEBHOOK_DELIVERY,
};
use crate::store::AuthRecord;

const GRAPHQL_MAX_COMPLEXITY: usize = 200;
const GRAPHQL_MAX_DEPTH: usize = 12;
const WEBHOOK_MAX_PER_TENANT: usize = 32;
const WEBHOOK_MAX_EVENTS: usize = 32;
const WEBHOOK_MAX_ATTEMPTS: u32 = 3;

// ============================================================== webhooks

fn event_matches(pattern: &str, event: &str) -> bool {
    if pattern == "*" || pattern == event {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return event == prefix || event.starts_with(&format!("{prefix}."));
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return event.starts_with(prefix);
    }
    false
}

fn validate_webhook_event(pattern: &str) -> Result<(), AppError> {
    let valid = !pattern.is_empty()
        && pattern.len() <= 96
        && pattern.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-' | b'*')
        });
    if valid {
        Ok(())
    } else {
        Err(AppError::validation("webhook event pattern is invalid"))
    }
}

pub fn hmac_sha256_hex(secret: &[u8], payload: &[u8]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let tag = hmac::sign(&key, payload);
    hex_bytes(tag.as_ref())
}

fn webhook_view(record: &AuthRecord) -> Value {
    json!({
        "id": record.data.get("id"),
        "tenant_id": record.data.get("tenant_id"),
        "url": record.data.get("url"),
        "events": record.data.get("events"),
        "description": record.data.get("description"),
        "active": record.data.get("active"),
        "created_at": record.data.get("created_at"),
        "updated_at": record.data.get("updated_at"),
    })
}

impl AuthService {
    pub fn create_webhook(
        &self,
        tenant: TenantId,
        input: &Value,
    ) -> Result<(Value, String), AppError> {
        let url = input
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .ok_or_else(|| AppError::validation("webhook url is required"))?;
        validate_external_url(url)?;
        if let Some(host) = reqwest::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
        {
            if host.starts_with("169.254.")
                || host.starts_with("10.")
                || host.starts_with("192.168.")
                || host == "metadata.google.internal"
            {
                return Err(AppError::validation(
                    "webhook URL targets a private address",
                ));
            }
        }
        let events: Vec<String> = match input.get("events").and_then(Value::as_array) {
            Some(items) if !items.is_empty() => items
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_string())
                .collect(),
            _ => vec!["*".to_string()],
        };
        if events.len() > WEBHOOK_MAX_EVENTS {
            return Err(AppError::validation("too many webhook events"));
        }
        for pattern in &events {
            validate_webhook_event(pattern)?;
        }
        let description = input
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if description.len() > 256 || description.chars().any(char::is_control) {
            return Err(AppError::validation("webhook description is invalid"));
        }
        let existing = self.store().list(KIND_WEBHOOK, Some(tenant), None)?;
        if existing.len() >= WEBHOOK_MAX_PER_TENANT {
            return Err(AppError::cap_limit("webhook limit reached for tenant"));
        }
        let active = input.get("active").and_then(Value::as_bool).unwrap_or(true);
        let now = self.now();
        let id = Uuid::now_v7().to_string();
        let secret = format!("whsec_{}", random_token(32));
        let sealed = seal_secret(&self.config().sealing_key, &secret)?;
        let data = json!({
            "id": id,
            "tenant_id": tenant,
            "url": url,
            "events": events,
            "description": description,
            "active": active,
            "secret_sealed": serialize_sealed(&sealed),
            "created_at": now.unix_timestamp(),
            "updated_at": now.unix_timestamp(),
        });
        self.store().insert(
            AuthRecord::new(KIND_WEBHOOK, format!("{tenant}:{id}"), data.clone(), now)
                .tenant(tenant),
        )?;
        self.record_audit(
            AuthAuditEvent::new("auth.webhook.created", true)
                .tenant(tenant)
                .meta(json!({ "webhook_id": id, "url": url, "events": events })),
        );
        Ok((
            webhook_view(&AuthRecord::new(KIND_WEBHOOK, id, data, now)),
            secret,
        ))
    }

    pub fn list_webhooks(&self, tenant: TenantId) -> Result<Vec<Value>, AppError> {
        let mut out: Vec<Value> = self
            .store()
            .list(KIND_WEBHOOK, Some(tenant), None)?
            .iter()
            .map(webhook_view)
            .collect();
        out.sort_by_key(|item| item.get("created_at").and_then(Value::as_i64).unwrap_or(0));
        Ok(out)
    }

    pub fn get_webhook(&self, tenant: TenantId, id: &str) -> Result<AuthRecord, AppError> {
        self.store()
            .get(KIND_WEBHOOK, &format!("{tenant}:{id}"))?
            .filter(|record| record.tenant_id == Some(tenant))
            .ok_or_else(|| AppError::not_found("webhook"))
    }

    pub fn update_webhook(
        &self,
        tenant: TenantId,
        id: &str,
        patch: &Value,
    ) -> Result<Value, AppError> {
        let record = self.get_webhook(tenant, id)?;
        let mut data = record.data.clone();
        if let Some(url) = patch.get("url").and_then(Value::as_str) {
            validate_external_url(url.trim())?;
            data["url"] = json!(url.trim());
        }
        if let Some(events) = patch.get("events").and_then(Value::as_array) {
            if events.is_empty() || events.len() > WEBHOOK_MAX_EVENTS {
                return Err(AppError::validation("webhook events are invalid"));
            }
            let mut cleaned = Vec::new();
            for item in events {
                let pattern = item.as_str().unwrap_or("");
                validate_webhook_event(pattern)?;
                cleaned.push(pattern.to_string());
            }
            data["events"] = json!(cleaned);
        }
        if let Some(active) = patch.get("active").and_then(Value::as_bool) {
            data["active"] = json!(active);
        }
        if let Some(description) = patch.get("description").and_then(Value::as_str) {
            if description.len() > 256 || description.chars().any(char::is_control) {
                return Err(AppError::validation("webhook description is invalid"));
            }
            data["description"] = json!(description);
        }
        data["updated_at"] = json!(self.now().unix_timestamp());
        self.store()
            .update_with(KIND_WEBHOOK, &record.key, &mut |row| {
                row.data = data.clone();
                Ok(())
            })?;
        let updated = self.get_webhook(tenant, id)?;
        Ok(webhook_view(&updated))
    }

    pub fn delete_webhook(&self, tenant: TenantId, id: &str) -> Result<(), AppError> {
        let record = self.get_webhook(tenant, id)?;
        self.store().delete(KIND_WEBHOOK, &record.key)?;
        self.record_audit(
            AuthAuditEvent::new("auth.webhook.deleted", true)
                .tenant(tenant)
                .meta(json!({ "webhook_id": id })),
        );
        Ok(())
    }

    pub fn list_webhook_deliveries(
        &self,
        tenant: TenantId,
        webhook_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Value>, AppError> {
        let mut deliveries: Vec<Value> = self
            .store()
            .list(KIND_WEBHOOK_DELIVERY, Some(tenant), None)?
            .into_iter()
            .map(|record| record.data)
            .filter(|data| {
                webhook_id
                    .is_none_or(|id| data.get("webhook_id").and_then(Value::as_str) == Some(id))
            })
            .collect();
        deliveries.sort_by_key(|item| item.get("created_at").and_then(Value::as_i64).unwrap_or(0));
        deliveries.reverse();
        deliveries.truncate(limit.clamp(1, 1000));
        Ok(deliveries)
    }

    /// Hook invoked from the audit pipeline. Spawns background delivery so a
    /// slow or failing webhook endpoint never blocks authentication.
    pub(crate) fn emit_webhook_event(
        &self,
        tenant: Option<TenantId>,
        event: &AuthAuditEvent,
        data: &Value,
    ) {
        let Some(tenant) = tenant else { return };
        let service = self.clone();
        let event_name = event.event.clone();
        let payload = json!({
            "event": event.event,
            "id": event.id,
            "success": event.success,
            "principal_id": event.principal_id,
            "tenant_id": tenant,
            "actor_id": event.actor_id,
            "occurred_at": event.occurred_at,
            "data": data,
        });
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = service
                    .dispatch_webhooks(tenant, &event_name, payload, None)
                    .await;
            });
        }
    }

    /// Deliver an event to matching active webhooks. With `only` set only that
    /// webhook id is targeted (admin test endpoint). Returns delivery records.
    pub async fn dispatch_webhooks(
        &self,
        tenant: TenantId,
        event: &str,
        payload: Value,
        only: Option<&str>,
    ) -> Result<Vec<Value>, AppError> {
        let webhooks = self.store().list(KIND_WEBHOOK, Some(tenant), None)?;
        let mut deliveries = Vec::new();
        for webhook in webhooks {
            if let Some(only) = only {
                if webhook.data.get("id").and_then(Value::as_str) != Some(only) {
                    continue;
                }
            }
            if webhook.data.get("active").and_then(Value::as_bool) != Some(true) && only.is_none() {
                continue;
            }
            let subscribed = webhook
                .data
                .get("events")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|pattern| event_matches(pattern, event))
                })
                .unwrap_or(false);
            if !subscribed && only.is_none() {
                continue;
            }
            let delivery = self.deliver_webhook(&webhook, event, &payload).await;
            deliveries.push(delivery);
        }
        Ok(deliveries)
    }

    async fn deliver_webhook(&self, webhook: &AuthRecord, event: &str, payload: &Value) -> Value {
        let now = self.now();
        let delivery_id = Uuid::now_v7().to_string();
        let webhook_id = webhook
            .data
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let url = webhook
            .data
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let secret_result = webhook
            .data
            .get("secret_sealed")
            .ok_or_else(|| AppError::internal("webhook secret missing"))
            .and_then(deserialize_sealed)
            .and_then(|envelope| open_secret(&self.config().sealing_key, &envelope));
        let secret = match secret_result {
            Ok(secret) => secret,
            Err(_) => {
                let record_data = json!({
                    "id": delivery_id,
                    "webhook_id": webhook_id,
                    "event": event,
                    "url": url,
                    "status": "failed",
                    "attempts": 0,
                    "http_status": Value::Null,
                    "error": "webhook secret unavailable",
                    "created_at": now.unix_timestamp(),
                });
                let tenant = webhook
                    .tenant_id
                    .or_else(|| {
                        webhook
                            .data
                            .get("tenant_id")
                            .cloned()
                            .and_then(|v| serde_json::from_value(v).ok())
                    })
                    .unwrap_or_else(TenantId::new);
                let _ = self.store().insert(
                    AuthRecord::new(
                        KIND_WEBHOOK_DELIVERY,
                        delivery_id.clone(),
                        record_data.clone(),
                        now,
                    )
                    .tenant(tenant),
                );
                return record_data;
            }
        };
        let envelope = json!({
            "id": delivery_id,
            "event": event,
            "created_at": now.unix_timestamp(),
            "data": payload.get("data").cloned().unwrap_or(payload.clone()),
        });
        let body = serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_string());
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build();
        let mut attempts = 0u32;
        let mut last_status: Option<u16> = None;
        let mut last_error: Option<String> = None;
        let started = Instant::now();
        match client {
            Ok(client) => {
                while attempts < WEBHOOK_MAX_ATTEMPTS {
                    attempts += 1;
                    let timestamp = self.now().unix_timestamp();
                    let signed = format!("{timestamp}.{body}");
                    let signature = hmac_sha256_hex(secret.as_bytes(), signed.as_bytes());
                    let result = client
                        .post(&url)
                        .header("Content-Type", "application/json")
                        .header("User-Agent", "eghil-auth-webhook/1.0")
                        .header("X-Eghil-Event", event)
                        .header("X-Eghil-Timestamp", timestamp.to_string())
                        .header("X-Eghil-Signature", format!("v1={signature}"))
                        .header("X-Eghil-Delivery", &delivery_id)
                        .body(body.clone())
                        .send()
                        .await;
                    match result {
                        Ok(response) => {
                            let status = response.status().as_u16();
                            last_status = Some(status);
                            if response.status().is_success() {
                                last_error = None;
                                break;
                            }
                            last_error = Some(format!("HTTP {status}"));
                        }
                        Err(error) => {
                            last_status = None;
                            last_error = Some(if error.is_timeout() {
                                "request timeout".to_string()
                            } else {
                                "request failed".to_string()
                            });
                        }
                    }
                    if attempts < WEBHOOK_MAX_ATTEMPTS {
                        tokio::time::sleep(std::time::Duration::from_millis(100 * attempts as u64))
                            .await;
                    }
                }
            }
            Err(_) => {
                last_error = Some("HTTP client initialization failed".into());
            }
        }
        let delivered =
            last_error.is_none() && last_status.is_some_and(|status| (200..300).contains(&status));
        let data = json!({
            "id": delivery_id,
            "webhook_id": webhook_id,
            "event": event,
            "url": url,
            "status": if delivered { "delivered" } else { "failed" },
            "attempts": attempts,
            "http_status": last_status,
            "error": last_error,
            "duration_ms": started.elapsed().as_millis() as i64,
            "created_at": now.unix_timestamp(),
        });
        let tenant = webhook
            .tenant_id
            .or_else(|| {
                webhook
                    .data
                    .get("tenant_id")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
            })
            .unwrap_or_else(TenantId::new);
        let record = AuthRecord::new(KIND_WEBHOOK_DELIVERY, delivery_id, data.clone(), now)
            .tenant(tenant)
            .expires(now + Duration::days(30));
        let _ = self.store().insert(record);
        data
    }

    // ============================================================== hooks

    pub fn create_hook(&self, tenant: TenantId, input: &Value) -> Result<Value, AppError> {
        let name = input
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty() && name.len() <= 96)
            .ok_or_else(|| AppError::validation("hook name is required"))?;
        let phase = input
            .get("phase")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation("hook phase is required"))?;
        if !matches!(
            phase,
            "pre_login"
                | "post_login"
                | "pre_register"
                | "post_register"
                | "pre_password_change"
                | "post_password_change"
                | "pre_token"
                | "post_token"
        ) {
            return Err(AppError::validation("unsupported hook phase"));
        }
        let action = input
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("block");
        if !matches!(action, "block" | "allow" | "log") {
            return Err(AppError::validation(
                "hook action must be block, allow or log",
            ));
        }
        let condition = input
            .get("condition")
            .and_then(Value::as_str)
            .unwrap_or("true")
            .trim()
            .to_string();
        if condition.len() > 1024 {
            return Err(AppError::validation("hook condition is too long"));
        }
        // Validate the expression parses against a sample context.
        let _ = eval_expression(&condition, &json!({}))?;
        let message = input
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("blocked by policy hook")
            .trim()
            .to_string();
        if message.is_empty() || message.len() > 256 || message.chars().any(char::is_control) {
            return Err(AppError::validation("hook message is invalid"));
        }
        let active = input.get("active").and_then(Value::as_bool).unwrap_or(true);
        let now = self.now();
        let id = Uuid::now_v7().to_string();
        let data = json!({
            "id": id,
            "tenant_id": tenant,
            "name": name,
            "phase": phase,
            "action": action,
            "condition": condition,
            "message": message,
            "active": active,
            "created_at": now.unix_timestamp(),
        });
        self.store().insert(
            AuthRecord::new(KIND_HOOK, format!("{tenant}:{id}"), data.clone(), now).tenant(tenant),
        )?;
        self.record_audit(
            AuthAuditEvent::new("auth.hook.created", true)
                .tenant(tenant)
                .meta(json!({ "hook_id": id, "phase": phase, "action": action })),
        );
        Ok(data)
    }

    pub fn list_hooks(&self, tenant: TenantId) -> Result<Vec<Value>, AppError> {
        Ok(self
            .store()
            .list(KIND_HOOK, Some(tenant), None)?
            .into_iter()
            .map(|record| record.data)
            .collect())
    }

    pub fn delete_hook(&self, tenant: TenantId, id: &str) -> Result<(), AppError> {
        let key = format!("{tenant}:{id}");
        if self
            .store()
            .get(KIND_HOOK, &key)?
            .filter(|record| record.tenant_id == Some(tenant))
            .is_none()
        {
            return Err(AppError::not_found("hook"));
        }
        self.store().delete(KIND_HOOK, &key)?;
        Ok(())
    }

    /// Evaluate hooks for a phase. Returns `Err(denied)` when a block hook
    /// fires; `allow` hooks short-circuit subsequent block hooks.
    pub fn run_hook_phase(
        &self,
        tenant: Option<TenantId>,
        phase: &str,
        context: &Value,
    ) -> Result<Option<Value>, AppError> {
        let Some(tenant) = tenant else {
            return Ok(None);
        };
        let mut hooks = self.store().list(KIND_HOOK, Some(tenant), None)?;
        hooks.sort_by_key(|record| record.created_at);
        let mut fired = Vec::new();
        for record in hooks {
            if record.data.get("active").and_then(Value::as_bool) != Some(true)
                || record.data.get("phase").and_then(Value::as_str) != Some(phase)
            {
                continue;
            }
            let condition = record
                .data
                .get("condition")
                .and_then(Value::as_str)
                .unwrap_or("true");
            let result = eval_expression(condition, context)?;
            if !truthy(&result) {
                continue;
            }
            let action = record
                .data
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("block");
            let name = record
                .data
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("hook")
                .to_string();
            fired.push(json!({ "hook": name, "action": action }));
            match action {
                "allow" => return Ok(Some(json!({ "allowed": true, "hooks": fired }))),
                "block" => {
                    let message = record
                        .data
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("blocked by policy hook");
                    return Err(AppError::denied(message));
                }
                _ => {}
            }
        }
        if fired.is_empty() {
            Ok(None)
        } else {
            Ok(Some(json!({ "hooks": fired })))
        }
    }

    pub fn evaluate_hook_expression(
        &self,
        expression: &str,
        context: &Value,
    ) -> Result<Value, AppError> {
        eval_expression(expression, context)
    }

    pub(crate) fn enforce_hooks(
        &self,
        tenant: TenantId,
        phase: &str,
        context: &Value,
    ) -> Result<(), AppError> {
        self.run_hook_phase(Some(tenant), phase, context)
            .map(|_| ())
    }

    // ============================================================== GraphQL

    pub fn graphql_query(
        &self,
        query: &str,
        variables: &Value,
        principal: PrincipalId,
        tenant: Option<TenantId>,
    ) -> Result<Value, AppError> {
        if query.is_empty() || query.len() > 32 * 1024 {
            return Err(AppError::validation("GraphQL query is empty or too large"));
        }
        let fields = parse_graphql(query, variables)?;
        let (complexity, depth) = measure_complexity(&fields, 0);
        if complexity > GRAPHQL_MAX_COMPLEXITY {
            return Err(AppError::validation(format!(
                "GraphQL query complexity {complexity} exceeds limit {GRAPHQL_MAX_COMPLEXITY}"
            )));
        }
        if depth > GRAPHQL_MAX_DEPTH {
            return Err(AppError::validation(format!(
                "GraphQL query depth {depth} exceeds limit {GRAPHQL_MAX_DEPTH}"
            )));
        }
        let mut data = Map::new();
        for field in &fields {
            let response_key = field.alias.clone().unwrap_or_else(|| field.name.clone());
            let value = self.resolve_graphql_root(field, principal, tenant)?;
            let projected = project_selection(&value, &field.selection, variables);
            data.insert(response_key, projected);
        }
        Ok(json!({ "data": Value::Object(data) }))
    }

    fn resolve_graphql_root(
        &self,
        field: &GraphqlField,
        principal: PrincipalId,
        tenant: Option<TenantId>,
    ) -> Result<Value, AppError> {
        match field.name.as_str() {
            "__typename" => Ok(json!("Query")),
            "__schema" => Ok(graphql_schema()),
            "__type" => {
                let name = field.args.get("name").and_then(Value::as_str).unwrap_or("");
                let schema = graphql_schema();
                let found = schema
                    .get("types")
                    .and_then(Value::as_array)
                    .and_then(|types| {
                        types
                            .iter()
                            .find(|item| item.get("name").and_then(Value::as_str) == Some(name))
                    })
                    .cloned()
                    .ok_or_else(|| AppError::validation("unknown GraphQL type"))?;
                Ok(found)
            }
            "version" => Ok(json!("1.0.0")),
            "me" => {
                let user = self.get_user_or_view(principal, tenant)?;
                Ok(serde_json::to_value(user).unwrap_or(Value::Null))
            }
            "user" => {
                let id = field
                    .args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::validation("user(id) is required"))?;
                let tenant =
                    tenant.ok_or_else(|| AppError::denied("tenant context is required"))?;
                if !self.is_admin(tenant, principal) {
                    return Err(AppError::denied("administrator role is required"));
                }
                let id = Uuid::parse_str(id)
                    .map(PrincipalId::from_uuid)
                    .map_err(|_| AppError::validation("user id must be a uuid"))?;
                let user = self.get_user(tenant, id)?;
                Ok(serde_json::to_value(user).unwrap_or(Value::Null))
            }
            "users" => {
                let tenant =
                    tenant.ok_or_else(|| AppError::denied("tenant context is required"))?;
                if !self.is_admin(tenant, principal) {
                    return Err(AppError::denied("administrator role is required"));
                }
                let limit = field
                    .args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .min(200) as usize;
                let users = self.list_users(tenant)?;
                let values: Vec<Value> = users
                    .into_iter()
                    .take(limit)
                    .map(|user| serde_json::to_value(user).unwrap_or(Value::Null))
                    .collect();
                Ok(Value::Array(values))
            }
            "roles" => {
                let tenant =
                    tenant.ok_or_else(|| AppError::denied("tenant context is required"))?;
                if !self.is_admin(tenant, principal) {
                    return Err(AppError::denied("administrator role is required"));
                }
                Ok(serde_json::to_value(self.list_roles(tenant)?).unwrap_or(Value::Null))
            }
            "myPermissions" => {
                let tenant =
                    tenant.ok_or_else(|| AppError::denied("tenant context is required"))?;
                Ok(json!({ "permissions": self.effective_permissions(tenant, principal)? }))
            }
            "tenant" => {
                let tenant =
                    tenant.ok_or_else(|| AppError::denied("tenant context is required"))?;
                Ok(self.tenant_branding(tenant))
            }
            "audit" => {
                let tenant =
                    tenant.ok_or_else(|| AppError::denied("tenant context is required"))?;
                if !self.is_admin(tenant, principal) {
                    return Err(AppError::denied("administrator role is required"));
                }
                let limit = field
                    .args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .min(500) as usize;
                let mut events: Vec<Value> = self
                    .store()
                    .list(KIND_AUDIT_EVENT, Some(tenant), None)?
                    .into_iter()
                    .map(|record| record.data)
                    .collect();
                events.sort_by_key(|event| {
                    event
                        .get("audit_sequence")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                });
                events.reverse();
                events.truncate(limit);
                Ok(Value::Array(events))
            }
            other => Err(AppError::validation(format!(
                "unknown GraphQL field: {other}"
            ))),
        }
    }
}

/// Safe recursive-descent expression evaluator used by hooks and exposed for
/// admin diagnostics. Supports arithmetic, comparisons, boolean logic, string
/// literals and dotted context variable lookup.
pub fn eval_simple(expression: &str) -> Result<Value, AppError> {
    eval_expression(expression, &json!({}))
}

pub fn eval_expression(expression: &str, context: &Value) -> Result<Value, AppError> {
    let tokens = tokenize_expression(expression)?;
    let mut parser = ExprParser {
        tokens: &tokens,
        position: 0,
        context,
    };
    let value = parser.parse_or()?;
    if parser.position != tokens.len() {
        return Err(AppError::validation(
            "unexpected trailing tokens in expression",
        ));
    }
    Ok(value)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::Null => false,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ExprToken {
    Number(f64),
    String(String),
    Ident(String),
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Not,
}

fn tokenize_expression(expression: &str) -> Result<Vec<ExprToken>, AppError> {
    if expression.len() > 4096 {
        return Err(AppError::validation("expression is too long"));
    }
    let chars: Vec<char> = expression.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let number: f64 = text
                .parse()
                .map_err(|_| AppError::validation("invalid number literal"))?;
            tokens.push(ExprToken::Number(number));
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let mut text = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    text.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                } else {
                    text.push(chars[i]);
                }
                i += 1;
            }
            if i >= chars.len() {
                return Err(AppError::validation("unterminated string literal"));
            }
            i += 1;
            tokens.push(ExprToken::String(text));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            tokens.push(ExprToken::Ident(text));
            continue;
        }
        let next = chars.get(i + 1).copied();
        let (token, advance) = match (ch, next) {
            ('=', Some('=')) => (ExprToken::Eq, 2),
            ('!', Some('=')) => (ExprToken::Ne, 2),
            ('<', Some('=')) => (ExprToken::Le, 2),
            ('>', Some('=')) => (ExprToken::Ge, 2),
            ('&', Some('&')) => (ExprToken::And, 2),
            ('|', Some('|')) => (ExprToken::Or, 2),
            ('(', _) => (ExprToken::LParen, 1),
            (')', _) => (ExprToken::RParen, 1),
            ('+', _) => (ExprToken::Plus, 1),
            ('-', _) => (ExprToken::Minus, 1),
            ('*', _) => (ExprToken::Star, 1),
            ('/', _) => (ExprToken::Slash, 1),
            ('%', _) => (ExprToken::Percent, 1),
            ('<', _) => (ExprToken::Lt, 1),
            ('>', _) => (ExprToken::Gt, 1),
            ('!', _) => (ExprToken::Not, 1),
            _ => {
                return Err(AppError::validation(format!(
                    "unexpected character in expression: {ch}"
                )))
            }
        };
        tokens.push(token);
        i += advance;
    }
    Ok(tokens)
}

struct ExprParser<'a> {
    tokens: &'a [ExprToken],
    position: usize,
    context: &'a Value,
}

impl<'a> ExprParser<'a> {
    fn peek(&self) -> Option<&ExprToken> {
        self.tokens.get(self.position)
    }

    fn next(&mut self) -> Option<ExprToken> {
        let token = self.tokens.get(self.position).cloned();
        if token.is_some() {
            self.position += 1;
        }
        token
    }

    fn parse_or(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(ExprToken::Or)) {
            self.next();
            let right = self.parse_and()?;
            left = Value::Bool(truthy(&left) || truthy(&right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_comparison()?;
        while matches!(self.peek(), Some(ExprToken::And)) {
            self.next();
            let right = self.parse_comparison()?;
            left = Value::Bool(truthy(&left) && truthy(&right));
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_additive()?;
        loop {
            let operator = match self.peek() {
                Some(ExprToken::Eq) => "eq",
                Some(ExprToken::Ne) => "ne",
                Some(ExprToken::Lt) => "lt",
                Some(ExprToken::Le) => "le",
                Some(ExprToken::Gt) => "gt",
                Some(ExprToken::Ge) => "ge",
                _ => break,
            };
            self.next();
            let right = self.parse_additive()?;
            let result = match operator {
                "eq" => left == right,
                "ne" => left != right,
                _ => {
                    let a = left.as_f64().unwrap_or(f64::NAN);
                    let b = right.as_f64().unwrap_or(f64::NAN);
                    if a.is_nan() || b.is_nan() {
                        false
                    } else {
                        match operator {
                            "lt" => a < b,
                            "le" => a <= b,
                            "gt" => a > b,
                            _ => a >= b,
                        }
                    }
                }
            };
            left = Value::Bool(result);
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_multiplicative()?;
        while matches!(self.peek(), Some(ExprToken::Plus) | Some(ExprToken::Minus)) {
            let plus = matches!(self.next(), Some(ExprToken::Plus));
            let right = self.parse_multiplicative()?;
            if plus && (left.is_string() || right.is_string()) {
                left = Value::String(format!(
                    "{}{}",
                    value_to_string(&left),
                    value_to_string(&right)
                ));
            } else {
                let a = left.as_f64().unwrap_or(0.0);
                let b = right.as_f64().unwrap_or(0.0);
                left = number_value(if plus { a + b } else { a - b });
            }
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_unary()?;
        while matches!(
            self.peek(),
            Some(ExprToken::Star) | Some(ExprToken::Slash) | Some(ExprToken::Percent)
        ) {
            let operator = self.next().unwrap();
            let right = self.parse_unary()?;
            let a = left.as_f64().unwrap_or(0.0);
            let b = right.as_f64().unwrap_or(0.0);
            let value = match operator {
                ExprToken::Star => a * b,
                ExprToken::Slash => {
                    if b == 0.0 {
                        return Err(AppError::validation("division by zero in expression"));
                    }
                    a / b
                }
                _ => {
                    if b == 0.0 {
                        return Err(AppError::validation("modulo by zero in expression"));
                    }
                    a % b
                }
            };
            left = number_value(value);
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Value, AppError> {
        match self.next() {
            Some(ExprToken::Minus) => {
                let value = self.parse_unary()?;
                Ok(number_value(-value.as_f64().unwrap_or(0.0)))
            }
            Some(ExprToken::Not) => {
                let value = self.parse_unary()?;
                Ok(Value::Bool(!truthy(&value)))
            }
            Some(ExprToken::Number(number)) => Ok(number_value(number)),
            Some(ExprToken::String(text)) => Ok(Value::String(text)),
            Some(ExprToken::Ident(ident)) => match ident.as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                "null" => Ok(Value::Null),
                _ => Ok(lookup_context(self.context, &ident)
                    .cloned()
                    .unwrap_or(Value::Null)),
            },
            Some(ExprToken::LParen) => {
                let value = self.parse_or()?;
                if !matches!(self.next(), Some(ExprToken::RParen)) {
                    return Err(AppError::validation("missing closing parenthesis"));
                }
                Ok(value)
            }
            _ => Err(AppError::validation("invalid expression")),
        }
    }
}

fn number_value(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < (i64::MAX as f64) {
        json!(value as i64)
    } else if value.is_finite() {
        json!(value)
    } else {
        Value::Null
    }
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn lookup_context<'a>(context: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = context;
    for segment in path.split('.') {
        current = current.get(segment)?;
    }
    Some(current)
}

// GraphQL parser / projection

#[derive(Debug, Clone)]
struct GraphqlField {
    alias: Option<String>,
    name: String,
    args: Map<String, Value>,
    selection: Vec<GraphqlField>,
}

fn parse_graphql(query: &str, variables: &Value) -> Result<Vec<GraphqlField>, AppError> {
    // Strip optional operation header by starting at the first top-level '{'.
    let start = query
        .find('{')
        .ok_or_else(|| AppError::validation("GraphQL query has no selection set"))?;
    let chars: Vec<char> = query[start..].chars().collect();
    let mut cursor = GqlCursor {
        chars: &chars,
        pos: 0,
    };
    let fields = cursor.selection_set(variables)?;
    Ok(fields)
}

struct GqlCursor<'a> {
    chars: &'a [char],
    pos: usize,
}

impl<'a> GqlCursor<'a> {
    fn skip_space(&mut self) {
        loop {
            while self.pos < self.chars.len()
                && (self.chars[self.pos].is_whitespace() || self.chars[self.pos] == ',')
            {
                self.pos += 1;
            }
            if self.pos < self.chars.len() && self.chars[self.pos] == '#' {
                while self.pos < self.chars.len() && self.chars[self.pos] != '\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_space();
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        self.skip_space();
        let ch = self.chars.get(self.pos).copied();
        if ch.is_some() {
            self.pos += 1;
        }
        ch
    }

    fn expect(&mut self, expected: char) -> Result<(), AppError> {
        if self.next() == Some(expected) {
            Ok(())
        } else {
            Err(AppError::validation(format!(
                "GraphQL syntax error: expected '{expected}'"
            )))
        }
    }

    fn identifier(&mut self) -> Result<String, AppError> {
        self.skip_space();
        let start = self.pos;
        while self.pos < self.chars.len()
            && (self.chars[self.pos].is_ascii_alphanumeric()
                || self.chars[self.pos] == '_'
                || self.chars[self.pos] == '.')
        {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(AppError::validation(
                "GraphQL syntax error: expected identifier",
            ));
        }
        Ok(self.chars[start..self.pos].iter().collect())
    }

    fn selection_set(&mut self, variables: &Value) -> Result<Vec<GraphqlField>, AppError> {
        self.expect('{')?;
        let mut fields = Vec::new();
        loop {
            match self.peek() {
                Some('}') => {
                    self.next();
                    break;
                }
                None => {
                    return Err(AppError::validation(
                        "GraphQL syntax error: unclosed selection set",
                    ))
                }
                Some('.') => {
                    // Spread/fragment syntax `... on Type { ... }` — skip
                    // the directive and merge the nested selection.
                    self.pos += 3;
                    self.skip_space();
                    // optional `on TypeName`
                    if self.peek().is_some_and(|ch| ch.is_ascii_alphabetic()) {
                        let _ = self.identifier()?;
                    }
                    if self.peek() == Some('{') {
                        let nested = self.selection_set(variables)?;
                        fields.extend(nested);
                    }
                    continue;
                }
                Some('@') => {
                    // Skip directive invocation.
                    self.next();
                    let _ = self.identifier()?;
                    if self.peek() == Some('(') {
                        self.skip_balanced_parens()?;
                    }
                    continue;
                }
                _ => {}
            }
            let first = self.identifier()?;
            let (alias, name) = if self.peek() == Some(':') {
                self.next();
                (Some(first), self.identifier()?)
            } else {
                (None, first)
            };
            let mut args = Map::new();
            if self.peek() == Some('(') {
                self.next();
                loop {
                    if self.peek() == Some(')') {
                        self.next();
                        break;
                    }
                    let key = self.identifier()?;
                    self.expect(':')?;
                    let value = self.value(variables)?;
                    args.insert(key, value);
                    if self.peek() == Some(')') {
                        self.next();
                        break;
                    }
                }
            }
            let selection = if self.peek() == Some('{') {
                self.selection_set(variables)?
            } else {
                Vec::new()
            };
            fields.push(GraphqlField {
                alias,
                name,
                args,
                selection,
            });
        }
        Ok(fields)
    }

    fn skip_balanced_parens(&mut self) -> Result<(), AppError> {
        self.expect('(')?;
        let mut depth = 1usize;
        while let Some(ch) = self.next() {
            if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                if depth == 0 {
                    return Ok(());
                }
            }
        }
        Err(AppError::validation(
            "GraphQL syntax error: unclosed directive",
        ))
    }

    fn value(&mut self, variables: &Value) -> Result<Value, AppError> {
        match self.peek() {
            Some('"') => self.string_literal(),
            Some('$') => {
                self.next();
                let name = self.identifier()?;
                Ok(variables.get(&name).cloned().unwrap_or(Value::Null))
            }
            Some('[') => {
                self.next();
                let mut items = Vec::new();
                loop {
                    if self.peek() == Some(']') {
                        self.next();
                        break;
                    }
                    items.push(self.value(variables)?);
                    if self.peek() == Some(']') {
                        self.next();
                        break;
                    }
                }
                Ok(Value::Array(items))
            }
            Some('{') => {
                self.next();
                let mut object = Map::new();
                loop {
                    if self.peek() == Some('}') {
                        self.next();
                        break;
                    }
                    let key = self.identifier()?;
                    self.expect(':')?;
                    let value = self.value(variables)?;
                    object.insert(key, value);
                    if self.peek() == Some('}') {
                        self.next();
                        break;
                    }
                }
                Ok(Value::Object(object))
            }
            Some(_) => {
                let token = self.identifier()?;
                if let Ok(number) = token.parse::<f64>() {
                    return Ok(number_value(number));
                }
                Ok(match token.as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    "null" => Value::Null,
                    _ => json!(token),
                })
            }
            None => Err(AppError::validation("GraphQL syntax error: expected value")),
        }
    }

    fn string_literal(&mut self) -> Result<Value, AppError> {
        self.expect('"')?;
        let mut text = String::new();
        while let Some(ch) = self.next() {
            if ch == '"' {
                return Ok(Value::String(text));
            }
            if ch == '\\' {
                if let Some(escaped) = self.next() {
                    text.push(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                }
            } else {
                text.push(ch);
            }
        }
        Err(AppError::validation(
            "GraphQL syntax error: unterminated string",
        ))
    }
}

fn measure_complexity(fields: &[GraphqlField], depth: usize) -> (usize, usize) {
    let mut total = fields.len();
    let mut max_depth = depth + usize::from(!fields.is_empty());
    for field in fields {
        if !field.selection.is_empty() {
            let (nested, nested_depth) = measure_complexity(&field.selection, depth + 1);
            total += nested;
            max_depth = max_depth.max(nested_depth);
        }
    }
    (total, max_depth)
}

fn project_selection(value: &Value, selection: &[GraphqlField], variables: &Value) -> Value {
    if selection.is_empty() {
        return value.clone();
    }
    match value {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| project_selection(item, selection, variables))
                .collect(),
        ),
        Value::Object(_) => {
            let mut out = Map::new();
            for field in selection {
                let key = field.alias.clone().unwrap_or_else(|| field.name.clone());
                if field.name == "__typename" {
                    out.insert(key, json!("Object"));
                    continue;
                }
                let field_value = value.get(&field.name).cloned().unwrap_or(Value::Null);
                if field.name == "fields"
                    && field_value.is_array()
                    && field
                        .args
                        .get("includeDeprecated")
                        .is_some_and(|v| v != &Value::Bool(true))
                {
                    let filtered: Vec<Value> = field_value
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|item| {
                            item.get("isDeprecated").and_then(Value::as_bool) != Some(true)
                        })
                        .collect();
                    out.insert(key, Value::Array(filtered));
                    continue;
                }
                out.insert(
                    key,
                    project_selection(&field_value, &field.selection, variables),
                );
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

fn graphql_schema() -> Value {
    let field = |name: &str, kind: &str| {
        json!({
            "name": name,
            "kind": kind,
            "args": [],
            "type": { "name": if kind == "SCALAR" { name } else { name }, "kind": kind, "ofType": Value::Null },
            "isDeprecated": false,
            "deprecationReason": Value::Null,
        })
    };
    json!({
        "queryType": { "name": "Query" },
        "mutationType": { "name": "Mutation" },
        "subscriptionType": Value::Null,
        "types": [
            {
                "kind": "OBJECT",
                "name": "Query",
                "description": "Eghil Auth GraphQL query root",
                "fields": [
                    field("version", "SCALAR"),
                    field("me", "OBJECT"),
                    field("user", "OBJECT"),
                    field("users", "LIST"),
                    field("roles", "LIST"),
                    field("myPermissions", "OBJECT"),
                    field("tenant", "OBJECT"),
                    field("audit", "LIST"),
                ],
                "interfaces": [],
                "enumValues": Value::Null,
                "possibleTypes": Value::Null,
            },
            {
                "kind": "OBJECT",
                "name": "Mutation",
                "description": "Administrative mutations are performed through REST endpoints",
                "fields": [],
                "interfaces": [],
                "enumValues": Value::Null,
                "possibleTypes": Value::Null,
            },
            {
                "kind": "OBJECT",
                "name": "User",
                "description": "An auth principal",
                "fields": [
                    field("id", "SCALAR"),
                    field("email", "SCALAR"),
                    field("phone", "SCALAR"),
                    field("status", "SCALAR"),
                    field("email_verified", "SCALAR"),
                    field("phone_verified", "SCALAR"),
                    field("tenant_id", "SCALAR"),
                    field("profile_complete", "SCALAR"),
                    field("created_at", "SCALAR"),
                ],
                "interfaces": [],
                "enumValues": Value::Null,
                "possibleTypes": Value::Null,
            },
            {
                "kind": "OBJECT",
                "name": "Role",
                "description": "A tenant RBAC role",
                "fields": [
                    field("id", "SCALAR"),
                    field("role_key", "SCALAR"),
                    field("display_name", "SCALAR"),
                    field("permissions", "LIST"),
                    field("active", "SCALAR"),
                ],
                "interfaces": [],
                "enumValues": Value::Null,
                "possibleTypes": Value::Null,
            },
            { "kind": "SCALAR", "name": "String", "description": "String value", "fields": Value::Null, "interfaces": Value::Null, "enumValues": Value::Null, "possibleTypes": Value::Null },
            { "kind": "SCALAR", "name": "Boolean", "description": "Boolean value", "fields": Value::Null, "interfaces": Value::Null, "enumValues": Value::Null, "possibleTypes": Value::Null },
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expression_evaluator_handles_arithmetic_and_logic() {
        assert_eq!(eval_simple("10 + 20").unwrap(), json!(30));
        assert_eq!(eval_simple("(2 + 3) * 4 - 5").unwrap(), json!(15));
        assert_eq!(eval_simple("10 % 3").unwrap(), json!(1));
        assert_eq!(eval_simple("-4 + 10").unwrap(), json!(6));
        let context = json!({ "subject": { "department": "finance", "level": 3 } });
        assert_eq!(
            eval_expression(
                "subject.department == \"finance\" && subject.level >= 3",
                &context
            )
            .unwrap(),
            json!(true)
        );
        assert_eq!(
            eval_expression(
                "subject.department == \"finance\" && subject.level > 5",
                &context
            )
            .unwrap(),
            json!(false)
        );
        assert!(eval_simple("1 / 0").is_err());
        assert!(eval_simple("unknown + 1").is_ok());
    }

    #[test]
    fn hmac_signature_is_deterministic() {
        let a = hmac_sha256_hex(b"secret", b"payload");
        let b = hmac_sha256_hex(b"secret", b"payload");
        let c = hmac_sha256_hex(b"secret", b"payload2");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
    }
}
