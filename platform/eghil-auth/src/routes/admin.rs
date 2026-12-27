//! Authenticated administration endpoints: users, roles, organizations,
//! subscriptions, sessions, audit events and SCIM tokens.

use std::collections::{BTreeMap, HashMap};

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{created, err, ok, parse_principal, query_pair, require_admin, ApiResult};
use crate::service::AuthService;

pub fn router() -> Router<AuthService> {
    Router::new()
        .route("/users/{id}/ban", post(source_ban_user))
        .route("/users/{id}/activate", post(source_activate_user))
        .route("/auth/roles", post(create_role).get(list_roles))
        .route(
            "/auth/roles/{id}",
            get(get_role).patch(update_role).delete(delete_role),
        )
        .route("/auth/roles/{id}/assign", post(assign_role))
        .route("/auth/roles/{id}/revoke", post(revoke_role_assignment))
        .route("/auth/admin/users", get(list_users))
        .route("/auth/admin/users/{id}", get(get_user))
        .route("/auth/admin/users/{id}/ban", post(admin_ban_user))
        .route("/auth/admin/users/{id}/activate", post(admin_activate_user))
        .route("/auth/admin/roles", get(list_roles).post(create_role))
        .route(
            "/auth/admin/roles/{id}",
            get(get_role).patch(update_role).delete(delete_role),
        )
        .route("/auth/admin/roles/{id}/assign", post(assign_role))
        .route(
            "/auth/admin/roles/{id}/revoke",
            post(revoke_role_assignment),
        )
        .route(
            "/auth/admin/organizations",
            get(list_organizations).post(create_organization),
        )
        .route(
            "/auth/admin/organizations/{slug}/tenants",
            post(link_tenant_to_organization),
        )
        .route(
            "/auth/admin/subscriptions",
            get(get_subscription).post(assign_subscription),
        )
        .route("/auth/admin/subscriptions/usage", post(record_usage))
        .route("/auth/admin/sessions", get(list_sessions))
        .route(
            "/auth/admin/sessions/{family_id}",
            axum::routing::delete(revoke_session),
        )
        .route("/auth/admin/audit", get(list_audit))
        .route("/auth/admin/scim/tokens", post(create_scim_token))
        .route(
            "/auth/admin/scim/tokens/{id}",
            axum::routing::delete(revoke_scim_token),
        )
}

fn path_principal(id: &str) -> Result<PrincipalId, (axum::http::StatusCode, Json<Value>)> {
    parse_principal(id)
}

async fn source_ban_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let user = service
        .ban_user(tenant, path_principal(&id)?)
        .map_err(err)?;
    Ok(ok(json!({ "banned": true, "user": user })))
}

async fn source_activate_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let user = service
        .activate_user(tenant, path_principal(&id)?)
        .map_err(err)?;
    Ok(ok(json!({ "activated": true, "user": user })))
}

async fn list_users(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let users = service.list_users(tenant).map_err(err)?;
    Ok(ok(json!({ "users": users })))
}

async fn get_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let user = service
        .get_user(tenant, path_principal(&id)?)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(user).unwrap_or(Value::Null)))
}

async fn admin_ban_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let user = service
        .ban_user(tenant, path_principal(&id)?)
        .map_err(err)?;
    Ok(ok(json!({ "banned": true, "user": user })))
}

async fn admin_activate_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let user = service
        .activate_user(tenant, path_principal(&id)?)
        .map_err(err)?;
    Ok(ok(json!({ "activated": true, "user": user })))
}

#[derive(Debug, Deserialize)]
struct CreateRoleBody {
    role_key: Option<String>,
    name: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    parent_role_key: Option<String>,
    #[serde(default)]
    auto_assign_domains: Vec<String>,
}

async fn create_role(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateRoleBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let role_key = body
        .role_key
        .or(body.name)
        .ok_or_else(|| err(AppError::validation("role_key is required")))?;
    let display_name = body.display_name.unwrap_or_else(|| role_key.clone());
    let mut role = service
        .create_role(tenant, &role_key, &display_name, body.permissions)
        .map_err(err)?;
    if let Some(parent) = body.parent_role_key.as_deref() {
        role = service
            .set_role_parent(tenant, &role.id, Some(parent))
            .map_err(err)?;
    }
    if !body.auto_assign_domains.is_empty() {
        role = service
            .set_role_auto_assign_domains(tenant, &role.id, body.auto_assign_domains)
            .map_err(err)?;
    }
    Ok(created(serde_json::to_value(role).unwrap_or(Value::Null)))
}

async fn list_roles(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let roles = service.list_roles(tenant).map_err(err)?;
    Ok(ok(json!({ "roles": roles })))
}

async fn get_role(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let role = service.get_role(tenant, &id).map_err(err)?;
    Ok(ok(serde_json::to_value(role).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct UpdateRoleBody {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    permissions: Option<Vec<String>>,
    #[serde(default)]
    active: Option<bool>,
    #[serde(default)]
    parent_role_key: Option<Value>,
    #[serde(default)]
    auto_assign_domains: Option<Vec<String>>,
}

async fn update_role(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<UpdateRoleBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let mut role = service
        .update_role(
            tenant,
            &id,
            body.display_name.as_deref(),
            body.permissions,
            body.active,
        )
        .map_err(err)?;
    if let Some(parent) = body.parent_role_key {
        let parent = parent.as_str().map(str::to_string);
        role = service
            .set_role_parent(tenant, &role.id, parent.as_deref())
            .map_err(err)?;
    }
    if let Some(domains) = body.auto_assign_domains {
        role = service
            .set_role_auto_assign_domains(tenant, &role.id, domains)
            .map_err(err)?;
    }
    Ok(ok(serde_json::to_value(role).unwrap_or(Value::Null)))
}

async fn delete_role(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service.delete_role(tenant, &id).map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct AssignRoleBody {
    principal_id: String,
    #[serde(default)]
    expires_at: Option<String>,
}

async fn assign_role(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<AssignRoleBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let expires_at = body
        .expires_at
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            time::OffsetDateTime::parse(
                value.trim(),
                &time::format_description::well_known::Rfc3339,
            )
            .map_err(|_| err(AppError::validation("expires_at must be RFC3339")))
        })
        .transpose()?;
    service
        .assign_role_with_expiry(tenant, path_principal(&body.principal_id)?, &id, expires_at)
        .map_err(err)?;
    Ok(ok(json!({ "assigned": true })))
}

async fn revoke_role_assignment(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<AssignRoleBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service
        .revoke_role_assignment(tenant, path_principal(&body.principal_id)?, &id)
        .map_err(err)?;
    Ok(ok(json!({ "revoked": true })))
}

#[derive(Debug, Deserialize)]
struct CreateOrganizationBody {
    name: String,
    slug: String,
    #[serde(default)]
    parent_id: Option<String>,
}

async fn create_organization(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateOrganizationBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let org = service
        .create_organization(&body.name, &body.slug, body.parent_id.as_deref())
        .map_err(err)?;
    Ok(created(serde_json::to_value(org).unwrap_or(Value::Null)))
}

async fn list_organizations(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    require_admin(&service, &headers)?;
    let orgs = service.list_organizations().map_err(err)?;
    Ok(ok(json!({ "organizations": orgs })))
}

#[derive(Debug, Deserialize)]
struct LinkTenantBody {
    tenant_id: String,
}

async fn link_tenant_to_organization(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(body): Json<LinkTenantBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let tenant_id = uuid::Uuid::parse_str(body.tenant_id.trim())
        .map(TenantId::from_uuid)
        .map_err(|_| err(AppError::validation("tenant_id must be a uuid")))?;
    let org = service
        .link_tenant_to_organization(&slug, tenant_id)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(org).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct AssignSubscriptionBody {
    plan_id: String,
    #[serde(default)]
    current_usage: BTreeMap<String, i64>,
}

async fn assign_subscription(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<AssignSubscriptionBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let sub = service
        .assign_subscription(tenant, &body.plan_id, body.current_usage)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(sub).unwrap_or(Value::Null)))
}

async fn get_subscription(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let sub = service.get_subscription(tenant).map_err(err)?;
    Ok(ok(serde_json::to_value(sub).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct RecordUsageBody {
    resource: String,
    amount: i64,
}

async fn record_usage(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<RecordUsageBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let sub = service
        .record_usage(tenant, &body.resource, body.amount)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(sub).unwrap_or(Value::Null)))
}

async fn list_sessions(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let principal = query_pair(&query, "principal_id")
        .map(|value| parse_principal(&value))
        .transpose()?;
    let sessions = service
        .list_session_families(tenant, principal)
        .map_err(err)?;
    Ok(ok(json!({ "sessions": sessions })))
}

async fn revoke_session(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(family_id): Path<String>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    if family_id.is_empty() || family_id.len() > 128 {
        return Err(err(AppError::validation("family_id is invalid")));
    }
    service
        .revoke_family(&family_id, "admin_revoke")
        .map_err(err)?;
    Ok(ok(json!({ "revoked": true })))
}

async fn list_audit(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(100);
    let events = service
        .list_audit_events(Some(tenant), limit)
        .map_err(err)?;
    Ok(ok(json!({ "events": events })))
}

#[derive(Debug, Deserialize)]
struct CreateScimTokenBody {
    #[serde(default)]
    description: String,
}

async fn create_scim_token(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateScimTokenBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let (id, token) = service
        .create_scim_token(tenant, &body.description)
        .map_err(err)?;
    Ok(created(
        json!({ "id": id, "token": token, "description": body.description }),
    ))
}

async fn revoke_scim_token(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let uuid = uuid::Uuid::parse_str(id.trim())
        .map_err(|_| err(AppError::validation("token id must be a uuid")))?;
    service.revoke_scim_token(tenant, uuid).map_err(err)?;
    Ok(ok(json!({ "revoked": true })))
}
