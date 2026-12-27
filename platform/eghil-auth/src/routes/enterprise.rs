//! HTTP routes for enterprise controls, compliance, extensions, sessions/devices
//! and GraphQL.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use eghil_foundation::{AppError, TenantId};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    created, err, ok, parse_principal, query_pair, require_admin, require_tenant, resolve_auth,
    with_cookie, ApiResult,
};
use crate::service::AuthService;
use crate::sharding::{ShardConfig, ShardManager};

pub fn router() -> Router<AuthService> {
    Router::new()
        // Public / account
        .route("/auth/password/strength", post(password_strength))
        .route("/auth/password/status", get(password_status))
        .route("/auth/password-policy", get(public_password_policy))
        .route("/auth/profile", patch(update_profile))
        .route("/auth/sudo", post(enter_sudo))
        .route("/auth/sudo/status", get(sudo_status))
        .route("/auth/sudo/leave", post(leave_sudo))
        .route("/auth/sessions", get(list_own_sessions))
        .route("/auth/sessions/revoke-all", post(revoke_all_sessions))
        .route("/auth/sessions/{family_id}", delete(revoke_own_session))
        .route("/auth/activity", get(login_activity))
        .route("/auth/devices", get(list_devices))
        .route("/auth/devices/{device_id}/trust", post(trust_device))
        .route("/auth/devices/{device_id}", delete(revoke_device))
        .route("/auth/tenant/branding", get(tenant_branding))
        .route("/auth/tenant/resolve-domain", get(resolve_domain))
        // Password policy
        .route(
            "/auth/admin/password-policy",
            get(admin_get_password_policy).patch(admin_set_password_policy),
        )
        .route(
            "/auth/admin/password-policy/presets",
            get(password_policy_presets),
        )
        // Tenants
        .route("/auth/admin/tenants", get(list_tenants).post(create_tenant))
        .route(
            "/auth/admin/tenants/{id}",
            get(get_tenant).delete(delete_tenant),
        )
        .route("/auth/admin/tenants/{id}/suspend", post(suspend_tenant))
        .route("/auth/admin/tenants/{id}/activate", post(activate_tenant))
        .route(
            "/auth/admin/tenants/{id}/settings",
            get(get_tenant_settings).patch(update_tenant_settings),
        )
        .route(
            "/auth/admin/tenants/{id}/domains",
            get(list_domains).post(claim_domain),
        )
        .route(
            "/auth/admin/tenants/{id}/domains/verify",
            post(verify_domain),
        )
        .route(
            "/auth/admin/tenants/{id}/domains/{domain}",
            delete(delete_domain),
        )
        // ABAC
        .route(
            "/auth/admin/policies",
            get(list_policies).post(create_policy),
        )
        .route("/auth/admin/policies/evaluate", post(evaluate_policies))
        .route("/auth/admin/policies/simulate", post(simulate_policy))
        .route(
            "/auth/admin/policies/{id}",
            get(get_policy).patch(update_policy).delete(delete_policy),
        )
        // Compliance
        .route("/auth/admin/audit/export", get(export_audit))
        .route("/auth/admin/audit/verify-chain", get(verify_audit_chain))
        .route("/auth/admin/audit/purge", post(purge_audit))
        .route("/auth/admin/audit/stream", get(stream_audit))
        .route("/auth/admin/users/{id}/export", get(export_user_data))
        .route("/auth/admin/users/{id}/erase", delete(erase_user_data))
        // Security / observability
        .route("/auth/admin/jwt/rotate", post(rotate_jwt))
        .route("/auth/admin/security/posture", get(security_posture))
        .route("/auth/admin/anomalies", get(anomaly_status))
        .route("/auth/admin/anomalies/record", post(record_anomaly))
        .route("/auth/admin/shards", get(shard_status))
        .route("/auth/admin/cache/stats", get(cache_stats))
        .route("/auth/admin/cache/invalidate", post(cache_invalidate))
        // Hooks
        .route("/auth/admin/hooks", get(list_hooks).post(create_hook))
        .route("/auth/admin/hooks/evaluate", post(evaluate_hook))
        .route("/auth/admin/hooks/{id}", delete(delete_hook))
        // Webhooks
        .route(
            "/auth/admin/webhooks",
            get(list_webhooks).post(create_webhook),
        )
        .route(
            "/auth/admin/webhooks/{id}",
            patch(update_webhook).delete(delete_webhook),
        )
        .route("/auth/admin/webhooks/{id}/test", post(test_webhook))
        .route(
            "/auth/admin/webhooks/deliveries",
            get(list_webhook_deliveries),
        )
        // GraphQL
        .route("/graphql", post(graphql))
}

fn tenant_path(service: &AuthService, raw: &str) -> Result<TenantId, (StatusCode, Json<Value>)> {
    if let Ok(uuid) = uuid::Uuid::parse_str(raw.trim()) {
        return Ok(TenantId::from_uuid(uuid));
    }
    if raw.trim().eq_ignore_ascii_case("dev") {
        if let Ok(tenant) = service.resolve_tenant(Some("dev")) {
            return Ok(tenant);
        }
    }
    service.get_tenant(raw).map(|tenant| tenant.id).map_err(err)
}

fn parse_tenant_id(raw: &str) -> Result<TenantId, (StatusCode, Json<Value>)> {
    uuid::Uuid::parse_str(raw.trim())
        .map(TenantId::from_uuid)
        .map_err(|_| err(AppError::validation("tenant_id must be a uuid")))
}

// ------------------------------------------------------------ account APIs

#[derive(Debug, Deserialize)]
struct PasswordStrengthBody {
    password: String,
}

async fn password_strength(
    State(service): State<AuthService>,
    Json(body): Json<PasswordStrengthBody>,
) -> ApiResult {
    Ok(ok(service.password_strength(&body.password)))
}

async fn password_status(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let status = service
        .password_status(context.principal_id, tenant)
        .map_err(err)?;
    Ok(ok(status))
}

async fn public_password_policy(
    State(service): State<AuthService>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let tenant = service
        .resolve_tenant(query_pair(&query, "tenant").as_deref())
        .ok();
    Ok(ok(
        serde_json::to_value(service.password_policy(tenant)).unwrap_or(Value::Null)
    ))
}

async fn update_profile(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(profile): Json<Value>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let user = service
        .update_profile(context.principal_id, context.tenant_id, profile)
        .map_err(err)?;
    Ok(ok(json!({ "user": user })))
}

#[derive(Debug, Deserialize)]
struct SudoBody {
    password: String,
}

async fn enter_sudo(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<SudoBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let status = service
        .enter_sudo(context.principal_id, tenant, &body.password)
        .map_err(err)?;
    Ok(ok(status))
}

async fn sudo_status(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    Ok(ok(service.sudo_status(context.principal_id, tenant)))
}

async fn leave_sudo(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    service.leave_sudo(context.principal_id, tenant);
    Ok(ok(json!({ "sudo": false })))
}

async fn list_own_sessions(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let current = context
        .claims
        .as_ref()
        .and_then(|claims| claims.sid.as_deref());
    let sessions = service
        .list_own_sessions(context.principal_id, tenant, current)
        .map_err(err)?;
    Ok(ok(json!({ "sessions": sessions })))
}

async fn revoke_own_session(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(family_id): Path<String>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    service
        .revoke_own_session(context.principal_id, tenant, &family_id)
        .map_err(err)?;
    Ok(ok(json!({ "revoked": true })))
}

async fn revoke_all_sessions(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    service.logout_all(context.principal_id).map_err(err)?;
    let cleared = service.clear_session_cookie().map_err(err)?;
    Ok(with_cookie(ok(json!({ "revoked": true })), cleared))
}

async fn login_activity(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(50);
    Ok(ok(service
        .login_activity(context.principal_id, tenant, limit)
        .map_err(err)?))
}

async fn list_devices(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let devices = service
        .list_devices(context.principal_id, tenant)
        .map_err(err)?;
    Ok(ok(json!({ "devices": devices })))
}

async fn trust_device(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let result = service
        .trust_device(context.principal_id, tenant, &device_id)
        .map_err(err)?;
    Ok(ok(result))
}

async fn revoke_device(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(device_id): Path<String>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    service
        .revoke_device(context.principal_id, tenant, &device_id)
        .map_err(err)?;
    Ok(ok(json!({ "revoked": true })))
}

async fn tenant_branding(
    State(service): State<AuthService>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let tenant = service
        .resolve_tenant(query_pair(&query, "tenant").as_deref())
        .map_err(err)?;
    Ok(ok(service.tenant_branding(tenant)))
}

async fn resolve_domain(
    State(service): State<AuthService>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let domain = query_pair(&query, "domain")
        .ok_or_else(|| err(AppError::validation("domain is required")))?;
    Ok(ok(service.resolve_custom_domain(&domain).map_err(err)?))
}

// ---------------------------------------------------------- password policy

async fn admin_get_password_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    Ok(ok(serde_json::to_value(
        service.password_policy(Some(tenant)),
    )
    .unwrap_or(Value::Null)))
}

async fn password_policy_presets(
    State(service): State<AuthService>,
    headers: HeaderMap,
) -> ApiResult {
    require_admin(&service, &headers)?;
    Ok(ok(crate::password_policy::PasswordPolicy::all_presets()))
}

async fn admin_set_password_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(patch): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let policy = service.set_password_policy(tenant, &patch).map_err(err)?;
    Ok(ok(serde_json::to_value(policy).unwrap_or(Value::Null)))
}

// ---------------------------------------------------------------- tenants

async fn list_tenants(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenants = service.list_tenants().map_err(err)?;
    Ok(ok(json!({ "tenants": tenants, "total": tenants.len() })))
}

#[derive(Debug, Deserialize)]
struct CreateTenantBody {
    name: String,
    slug: String,
    #[serde(default)]
    parent_tenant_id: Option<String>,
}

async fn create_tenant(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateTenantBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let parent = body
        .parent_tenant_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(parse_tenant_id)
        .transpose()?;
    let tenant = service
        .create_tenant(&body.name, &body.slug, parent)
        .map_err(err)?;
    Ok(created(serde_json::to_value(tenant).unwrap_or(Value::Null)))
}

async fn get_tenant(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant = service.get_tenant(&id).map_err(err)?;
    Ok(ok(serde_json::to_value(tenant).unwrap_or(Value::Null)))
}

async fn suspend_tenant(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    let tenant = service
        .set_tenant_status(tenant_id, "suspended")
        .map_err(err)?;
    Ok(ok(serde_json::to_value(tenant).unwrap_or(Value::Null)))
}

async fn activate_tenant(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    let tenant = service
        .set_tenant_status(tenant_id, "active")
        .map_err(err)?;
    Ok(ok(serde_json::to_value(tenant).unwrap_or(Value::Null)))
}

async fn delete_tenant(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let (principal, admin_tenant) = require_admin(&service, &headers)?;
    service.require_sudo(principal, admin_tenant).map_err(err)?;
    let tenant_id = tenant_path(&service, &id)?;
    let confirm = query_pair(&query, "confirm").as_deref() == Some("true");
    let tenant = service.delete_tenant(tenant_id, confirm).map_err(err)?;
    Ok(ok(serde_json::to_value(tenant).unwrap_or(Value::Null)))
}

async fn get_tenant_settings(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    Ok(ok(json!({
        "settings": service.get_tenant_settings(tenant_id),
        "branding": service.tenant_branding(tenant_id),
    })))
}

async fn update_tenant_settings(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(patch): Json<Value>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    let settings = service
        .update_tenant_settings(tenant_id, &patch)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(settings).unwrap_or(Value::Null)))
}

async fn list_domains(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    let domains = service.list_custom_domains(tenant_id).map_err(err)?;
    Ok(ok(json!({ "domains": domains })))
}

#[derive(Debug, Deserialize)]
struct DomainBody {
    domain: String,
}

async fn claim_domain(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<DomainBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    let domain = service
        .claim_custom_domain(tenant_id, &body.domain)
        .map_err(err)?;
    Ok(created(domain))
}

#[derive(Debug, Deserialize)]
struct VerifyDomainBody {
    domain: String,
    txt_value: String,
}

async fn verify_domain(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<VerifyDomainBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    let result = service
        .verify_custom_domain(tenant_id, &body.domain, &body.txt_value)
        .map_err(err)?;
    Ok(ok(result))
}

async fn delete_domain(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path((id, domain)): Path<(String, String)>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = tenant_path(&service, &id)?;
    service
        .delete_custom_domain(tenant_id, &domain)
        .map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

// ------------------------------------------------------------------- ABAC

async fn list_policies(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let policies = service.list_abac_policies(tenant).map_err(err)?;
    Ok(ok(json!({ "policies": policies })))
}

async fn create_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let policy = service.create_abac_policy(tenant, &input).map_err(err)?;
    Ok(created(serde_json::to_value(policy).unwrap_or(Value::Null)))
}

async fn get_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let policy = service.get_abac_policy(tenant, &id).map_err(err)?;
    Ok(ok(serde_json::to_value(policy).unwrap_or(Value::Null)))
}

async fn update_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(patch): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let policy = service
        .update_abac_policy(tenant, &id, &patch)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(policy).unwrap_or(Value::Null)))
}

async fn delete_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service.delete_abac_policy(tenant, &id).map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

async fn evaluate_policies(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let context = body.get("context").cloned().unwrap_or(body);
    if !context.is_object() {
        return Err(err(AppError::validation("context must be an object")));
    }
    let result = service.evaluate_abac(tenant, &context).map_err(err)?;
    Ok(ok(result))
}

#[derive(Debug, Deserialize)]
struct SimulateBody {
    policy: Value,
    #[serde(default)]
    context: Option<Value>,
}

async fn simulate_policy(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<SimulateBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let context = body.context.unwrap_or_else(|| json!({}));
    let result = service
        .simulate_abac_policy(tenant, &body.policy, &context)
        .map_err(err)?;
    Ok(ok(result))
}

// ------------------------------------------------------------- compliance

async fn export_audit(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let format = query_pair(&query, "format").unwrap_or_else(|| "json".into());
    let mask = query_pair(&query, "mask")
        .map(|value| matches!(value.as_str(), "true" | "1" | "yes"))
        .unwrap_or(false);
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1000);
    let body = service
        .export_audit_events(Some(tenant), &format, mask, limit)
        .map_err(err)?;
    let content_type = match format.to_ascii_lowercase().as_str() {
        "csv" => "text/csv; charset=utf-8",
        "cef" => "text/plain; charset=utf-8",
        "ndjson" | "jsonl" => "application/x-ndjson; charset=utf-8",
        _ => "application/json; charset=utf-8",
    };
    let mut response = (StatusCode::OK, body).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    Ok(response)
}

async fn verify_audit_chain(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    require_admin(&service, &headers)?;
    Ok(ok(service.verify_audit_chain().map_err(err)?))
}

#[derive(Debug, Deserialize)]
struct PurgeAuditBody {
    before: String,
}

async fn purge_audit(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<PurgeAuditBody>,
) -> ApiResult {
    let (principal, tenant) = require_admin(&service, &headers)?;
    service.require_sudo(principal, tenant).map_err(err)?;
    let cutoff = time::OffsetDateTime::parse(
        body.before.trim(),
        &time::format_description::well_known::Rfc3339,
    )
    .map_err(|_| err(AppError::validation("before must be an RFC3339 timestamp")))?;
    let removed = service.purge_audit_events(cutoff).map_err(err)?;
    Ok(ok(json!({ "removed": removed })))
}

async fn stream_audit(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let after = query
        .get("after")
        .and_then(|value| value.parse::<u64>().ok());
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(100)
        .min(1000);
    let events = service
        .audit_events_ascending(Some(tenant), 10_000)
        .map_err(err)?;
    let mut out = String::new();
    let mut last_sequence = after.unwrap_or(0);
    for event in events {
        let sequence = event
            .get("audit_sequence")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if sequence <= after.unwrap_or(0) {
            continue;
        }
        if out.lines().count() >= limit {
            break;
        }
        out.push_str(&serde_json::to_string(&event).unwrap_or_else(|_| "{}".into()));
        out.push('\n');
        last_sequence = last_sequence.max(sequence);
    }
    let mut response = (StatusCode::OK, out).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-ndjson; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(value) = HeaderValue::from_str(&last_sequence.to_string()) {
        response
            .headers_mut()
            .insert("x-audit-last-sequence", value);
    }
    Ok(response)
}

async fn export_user_data(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let principal = parse_principal(&id)?;
    let data = service.export_user_data(tenant, principal).map_err(err)?;
    Ok(ok(data))
}

async fn erase_user_data(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (admin_principal, tenant) = require_admin(&service, &headers)?;
    service.require_sudo(admin_principal, tenant).map_err(err)?;
    let principal = parse_principal(&id)?;
    let result = service.erase_user_data(tenant, principal).map_err(err)?;
    Ok(ok(result))
}

// -------------------------------------------------- security/observability

#[derive(Debug, Deserialize)]
struct RotateJwtBody {
    kid: String,
}

async fn rotate_jwt(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<RotateJwtBody>,
) -> ApiResult {
    let (principal, tenant) = require_admin(&service, &headers)?;
    service.require_sudo(principal, tenant).map_err(err)?;
    let result = service.rotate_jwt_key(&body.kid).map_err(err)?;
    Ok(ok(result))
}

async fn security_posture(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    require_admin(&service, &headers)?;
    Ok(ok(service.security_posture()))
}

async fn anomaly_status(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let metric = query_pair(&query, "metric").unwrap_or_else(|| "login_latency_ms".into());
    let samples = service.anomaly_samples(&metric);
    Ok(ok(json!({
        "metric": metric,
        "samples": samples,
        "sample_count": samples.len(),
        "counters": service.metric_counters(),
    })))
}

#[derive(Debug, Deserialize)]
struct AnomalyRecordBody {
    metric: String,
    value: f64,
}

async fn record_anomaly(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<AnomalyRecordBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    if body.metric.is_empty()
        || body.metric.len() > 96
        || !body
            .metric
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    {
        return Err(err(AppError::validation("metric name is invalid")));
    }
    if !body.value.is_finite() {
        return Err(err(AppError::validation("value must be finite")));
    }
    let anomalous = service.record_anomaly_metric(&body.metric, body.value);
    let samples = service.anomaly_samples(&body.metric);
    Ok(ok(json!({
        "metric": body.metric,
        "value": body.value,
        "anomalous": anomalous,
        "sample_count": samples.len(),
    })))
}

async fn cache_stats(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    require_admin(&service, &headers)?;
    match service.cache() {
        Some(cache) => {
            let mut snapshot = cache.snapshot();
            if let (Some(hits), Some(misses)) = (
                snapshot.get("hits").and_then(Value::as_u64),
                snapshot.get("misses").and_then(Value::as_u64),
            ) {
                snapshot["hit_ratio"] = json!(crate::cache::cache_hit_ratio(hits, misses));
            }
            Ok(ok(snapshot))
        }
        None => Ok(ok(json!({ "enabled": false, "l1_entries": 0 }))),
    }
}

#[derive(Debug, Deserialize)]
struct CacheInvalidateBody {
    #[serde(default)]
    key: Option<String>,
}

async fn cache_invalidate(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CacheInvalidateBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let Some(cache) = service.cache() else {
        return Ok(ok(json!({ "enabled": false })));
    };
    match body.key {
        Some(key) => {
            if key.is_empty() || key.len() > 512 {
                return Err(err(AppError::validation("cache key is invalid")));
            }
            cache.delete(&key);
            Ok(ok(json!({ "invalidated": key })))
        }
        None => {
            cache.clear();
            Ok(ok(json!({ "cleared": true })))
        }
    }
}

async fn shard_status(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let manager = ShardManager::new(vec![ShardConfig {
        shard_id: "default".into(),
        database_url: "configured-by-host".into(),
        weight: 1,
    }])
    .map_err(err)?;
    let mut status = manager.status();
    status["tenant_shard"] = json!(manager.shard_for_tenant(tenant).unwrap_or("default"));
    Ok(ok(status))
}

// ------------------------------------------------------------------ hooks

async fn list_hooks(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let hooks = service.list_hooks(tenant).map_err(err)?;
    Ok(ok(json!({ "hooks": hooks })))
}

async fn create_hook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let hook = service.create_hook(tenant, &input).map_err(err)?;
    Ok(created(hook))
}

async fn delete_hook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service.delete_hook(tenant, &id).map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct EvaluateHookBody {
    expression: String,
    #[serde(default)]
    context: Option<Value>,
}

async fn evaluate_hook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<EvaluateHookBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let context = body.context.unwrap_or_else(|| json!({}));
    let result = service
        .evaluate_hook_expression(&body.expression, &context)
        .map_err(err)?;
    Ok(ok(json!({ "result": result })))
}

// --------------------------------------------------------------- webhooks

async fn list_webhooks(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let webhooks = service.list_webhooks(tenant).map_err(err)?;
    Ok(ok(json!({ "webhooks": webhooks })))
}

async fn create_webhook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let (webhook, secret) = service.create_webhook(tenant, &input).map_err(err)?;
    Ok(created(json!({ "webhook": webhook, "secret": secret })))
}

async fn update_webhook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(patch): Json<Value>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let webhook = service.update_webhook(tenant, &id, &patch).map_err(err)?;
    Ok(ok(webhook))
}

async fn delete_webhook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service.delete_webhook(tenant, &id).map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct TestWebhookBody {
    #[serde(default)]
    event: Option<String>,
    #[serde(default)]
    data: Value,
}

async fn test_webhook(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<TestWebhookBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let _ = service.get_webhook(tenant, &id).map_err(err)?;
    let event = body.event.unwrap_or_else(|| "auth.webhook.test".into());
    let deliveries = service
        .dispatch_webhooks(
            tenant,
            &event,
            json!({ "event": event, "tenant_id": tenant, "data": body.data }),
            Some(&id),
        )
        .await
        .map_err(err)?;
    Ok(ok(json!({ "deliveries": deliveries })))
}

async fn list_webhook_deliveries(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(100);
    let deliveries = service
        .list_webhook_deliveries(tenant, query_pair(&query, "webhook_id").as_deref(), limit)
        .map_err(err)?;
    Ok(ok(json!({ "deliveries": deliveries })))
}

// ----------------------------------------------------------------- GraphQL

#[derive(Debug, Deserialize)]
struct GraphqlBody {
    query: String,
    #[serde(default)]
    variables: Value,
}

async fn graphql(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<GraphqlBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let result = service
        .graphql_query(
            &body.query,
            &body.variables,
            context.principal_id,
            context.tenant_id,
        )
        .map_err(err)?;
    Ok(ok(result))
}
