//! A0 authorization decision API + read-only identity role proof.
//!
//! Every endpoint is tenant-bound, authenticated, revision-pinned, and returns
//! RFC 9457 `application/problem+json` errors. The implementation wraps the
//! existing `AuthService` role/permission administration surface, so the
//! decision API and the admin API share one source of truth.

use std::collections::{BTreeSet, HashMap};

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{resolve_auth, ApiError};
use crate::service::AuthService;

pub fn router() -> Router<AuthService> {
    Router::new()
        .route("/authz/check", post(check))
        .route("/authz/batch", post(batch))
        .route("/authz/explain", post(explain))
        .route("/authz/effective", get(effective))
        .route("/authz/permissions", get(permissions))
        .route("/identity/roles", get(identity_roles))
}

const PROBLEM_JSON: &str = "application/problem+json";

fn request_id(headers: &HeaderMap) -> String {
    headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty() && value.len() <= 128)
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string())
}

fn problem_response(
    status: StatusCode,
    code: &str,
    detail: &str,
    instance: &str,
    request_id: &str,
) -> Response {
    let body = json!({
        "type": format!("urn:eghil:problem:{code}"),
        "title": status.canonical_reason().unwrap_or("Request failed"),
        "status": status.as_u16(),
        "detail": detail,
        "instance": instance,
        "code": code,
        "trace_id": request_id,
        "errors": [],
    });
    let mut response = (status, Json(body)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(PROBLEM_JSON),
    );
    response
}

fn app_error(err: AppError, instance: &str, request_id: &str) -> Response {
    let status = crate::error::status_for(&err);
    let code = match err.code.as_str() {
        "ERR_VALIDATION" => "validation_failed",
        "ERR_DENIED" => "forbidden",
        "ERR_UNAUTHENTICATED" => "unauthenticated",
        "ERR_NOT_FOUND" => "not_found",
        "ERR_CONFLICT" => "state_conflict",
        rest => rest,
    };
    let detail = if err.public_message.trim().is_empty() {
        status.canonical_reason().unwrap_or("request failed")
    } else {
        err.public_message.trim()
    };
    problem_response(status, code, detail, instance, request_id)
}

fn from_api_error((status, Json(body)): ApiError, instance: &str, request_id: &str) -> Response {
    let code = body
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("request_failed");
    let detail = body
        .get("detail")
        .or_else(|| body.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| status.canonical_reason().unwrap_or("request failed"));
    problem_response(status, code, detail, instance, request_id)
}

fn revision_headers(mut response: Response, revision: u64) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        HeaderName::from_static("x-authz-revision"),
        HeaderValue::from_str(&revision.to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("0")),
    );
    headers.insert(
        header::ETAG,
        HeaderValue::from_str(&format!("\"authz-{revision}\""))
            .unwrap_or_else(|_| HeaderValue::from_static("\"authz-0\"")),
    );
    response
}

fn json_revision(value: Value, revision: u64, request_id: &str) -> Response {
    let response = Json(value).into_response();
    let response = revision_headers(response, revision);
    if let Ok(value) = HeaderValue::from_str(request_id) {
        let mut response = response;
        response
            .headers_mut()
            .insert(HeaderName::from_static("x-request-id"), value);
        response
    } else {
        response
    }
}

fn valid_capability(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && value.len() <= 128
        && value.contains('.')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | ':' | '-'))
}

fn parse_principal(raw: &str) -> Result<PrincipalId, String> {
    Uuid::parse_str(raw.trim())
        .map(PrincipalId::from_uuid)
        .map_err(|_| "principal_id must be a uuid".to_string())
}

fn caller_context(
    service: &AuthService,
    headers: &HeaderMap,
    instance: &str,
    request_id: &str,
) -> Result<(PrincipalId, TenantId, Vec<String>), Response> {
    let auth = resolve_auth(service, headers)
        .map_err(|error| from_api_error(error, instance, request_id))?;
    let tenant = auth.tenant_id.ok_or_else(|| {
        problem_response(
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "tenant context is required",
            instance,
            request_id,
        )
    })?;
    let permissions = service
        .effective_permissions(tenant, auth.principal_id)
        .map_err(|error| app_error(error, instance, request_id))?;
    Ok((auth.principal_id, tenant, permissions))
}

fn require_capability(
    permissions: &[String],
    capability: &str,
    instance: &str,
    request_id: &str,
) -> Result<(), Response> {
    if permissions
        .iter()
        .any(|granted| granted == capability || granted == "*")
    {
        Ok(())
    } else {
        Err(problem_response(
            StatusCode::FORBIDDEN,
            "forbidden",
            &format!("caller lacks capability {capability}"),
            instance,
            request_id,
        ))
    }
}

fn target_for(
    service: &AuthService,
    caller: PrincipalId,
    caller_permissions: &[String],
    tenant: TenantId,
    body: &Value,
    instance: &str,
    request_id: &str,
) -> Result<(PrincipalId, Vec<String>), Response> {
    let target = match body.get("principal_id").and_then(Value::as_str) {
        Some(raw) if !raw.trim().is_empty() => parse_principal(raw).map_err(|detail| {
            problem_response(
                StatusCode::BAD_REQUEST,
                "validation_failed",
                &detail,
                instance,
                request_id,
            )
        })?,
        _ => caller,
    };
    if target != caller {
        require_capability(
            caller_permissions,
            "identity.permissions.read",
            instance,
            request_id,
        )?;
    }
    let permissions = if target == caller {
        caller_permissions.to_vec()
    } else {
        service
            .effective_permissions(tenant, target)
            .map_err(|error| app_error(error, instance, request_id))?
    };
    Ok((target, permissions))
}

fn parse_capability(body: &Value, instance: &str, request_id: &str) -> Result<String, Response> {
    let capability = body
        .get("capability")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !valid_capability(capability) {
        return Err(problem_response(
            StatusCode::BAD_REQUEST,
            "validation_failed",
            "capability must match ^[a-z][a-z0-9._:-]{0,127}$ and contain '.'",
            instance,
            request_id,
        ));
    }
    Ok(capability.to_string())
}

fn allows(permissions: &[String], capability: &str) -> bool {
    permissions
        .iter()
        .any(|granted| granted == capability || granted == "*")
}

async fn check(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let instance = "/authz/check";
    let rid = request_id(&headers);
    let result = (|| -> Result<Response, Response> {
        let (caller, tenant, caller_permissions) = caller_context(&service, &headers, instance, &rid)?;
        require_capability(&caller_permissions, "identity.authz.read", instance, &rid)?;
        let capability = parse_capability(&body, instance, &rid)?;
        let (_target, permissions) =
            target_for(&service, caller, &caller_permissions, tenant, &body, instance, &rid)?;
        let revision = service.authorization_revision();
        Ok(json_revision(
            json!({"allowed": allows(&permissions, &capability), "revision": revision}),
            revision,
            &rid,
        ))
    })();
    result.unwrap_or_else(|response| response)
}

async fn batch(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let instance = "/authz/batch";
    let rid = request_id(&headers);
    let result = (|| -> Result<Response, Response> {
        let (caller, tenant, caller_permissions) = caller_context(&service, &headers, instance, &rid)?;
        require_capability(&caller_permissions, "identity.authz.read", instance, &rid)?;
        let checks = body
            .get("checks")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                problem_response(
                    StatusCode::BAD_REQUEST,
                    "validation_failed",
                    "checks must be an array",
                    instance,
                    &rid,
                )
            })?;
        if checks.is_empty() || checks.len() > 100 {
            return Err(problem_response(
                StatusCode::BAD_REQUEST,
                "validation_failed",
                "checks must contain 1..=100 items",
                instance,
                &rid,
            ));
        }
        let revision = service.authorization_revision();
        let mut results = Vec::with_capacity(checks.len());
        for (index, item) in checks.iter().enumerate() {
            let capability = parse_capability(item, instance, &rid)?;
            let (_target, permissions) =
                target_for(&service, caller, &caller_permissions, tenant, item, instance, &rid)?;
            results.push(json!({
                "index": index,
                "allowed": allows(&permissions, &capability),
                "revision": revision,
            }));
        }
        Ok(json_revision(
            json!({"revision": revision, "results": results}),
            revision,
            &rid,
        ))
    })();
    result.unwrap_or_else(|response| response)
}

async fn explain(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let instance = "/authz/explain";
    let rid = request_id(&headers);
    let result = (|| -> Result<Response, Response> {
        let (caller, tenant, caller_permissions) = caller_context(&service, &headers, instance, &rid)?;
        require_capability(&caller_permissions, "identity.authz.read", instance, &rid)?;
        let capability = parse_capability(&body, instance, &rid)?;
        let (target, permissions) =
            target_for(&service, caller, &caller_permissions, tenant, &body, instance, &rid)?;
        let roles = if target == caller {
            service
                .effective_roles_for_principal(tenant, target)
                .map_err(|error| app_error(error, instance, &rid))?
        } else {
            service
                .effective_roles_for_principal(tenant, target)
                .map_err(|error| app_error(error, instance, &rid))?
        };
        let matched_roles: Vec<Value> = roles
            .iter()
            .filter(|role| role.permissions.iter().any(|p| p == &capability || p == "*"))
            .map(|role| json!({"role_key": role.role_key, "display_name": role.display_name}))
            .collect();
        let allowed = allows(&permissions, &capability);
        let revision = service.authorization_revision();
        Ok(json_revision(
            json!({
                "allowed": allowed,
                "revision": revision,
                "via": if allowed { "policy.capability" } else { "none" },
                "matched_roles": matched_roles,
                "direct_grants": [],
                "role_grants": [],
                "conditions": [],
                "relations": [],
                "deny_reason": if allowed { Value::Null } else { json!("capability not granted") },
                "snapshot_age_secs": 0,
                "stale": false,
            }),
            revision,
            &rid,
        ))
    })();
    result.unwrap_or_else(|response| response)
}

async fn effective(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let instance = "/authz/effective";
    let rid = request_id(&headers);
    let result = (|| -> Result<Response, Response> {
        let (caller, tenant, caller_permissions) = caller_context(&service, &headers, instance, &rid)?;
        require_capability(&caller_permissions, "identity.authz.read", instance, &rid)?;
        let body = json!({"principal_id": query.get("principal_id")});
        let (target, permissions) =
            target_for(&service, caller, &caller_permissions, tenant, &body, instance, &rid)?;
        let revision = service.authorization_revision();
        let capabilities: Vec<Value> = permissions
            .iter()
            .map(|capability| json!({"capability": capability, "scope_paths": ["*"], "expires_at": Value::Null}))
            .collect();
        Ok(json_revision(
            json!({
                "principal_id": target.to_string(),
                "tenant_id": tenant.to_string(),
                "revision": revision,
                "capabilities": capabilities,
            }),
            revision,
            &rid,
        ))
    })();
    result.unwrap_or_else(|response| response)
}

const RESERVED_CAPABILITIES: &[&str] = &[
    "auth.admin",
    "core.operations.cancel",
    "core.operations.read",
    "identity.authz.read",
    "identity.capabilities.grant",
    "identity.permissions.read",
    "identity.roles.assign",
    "identity.roles.manage",
    "identity.roles.read",
    "identity.sessions.revoke",
];

async fn permissions(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    let instance = "/authz/permissions";
    let rid = request_id(&headers);
    let result = (|| -> Result<Response, Response> {
        let (_caller, tenant, caller_permissions) = caller_context(&service, &headers, instance, &rid)?;
        require_capability(&caller_permissions, "identity.authz.read", instance, &rid)?;
        let mut catalog: BTreeSet<String> =
            RESERVED_CAPABILITIES.iter().map(|s| (*s).to_string()).collect();
        for role in service
            .list_roles(tenant)
            .map_err(|error| app_error(error, instance, &rid))?
        {
            catalog.extend(role.permissions);
        }
        let revision = service.authorization_revision();
        let capabilities: Vec<Value> = catalog
            .into_iter()
            .map(|name| json!({"name": name}))
            .collect();
        Ok(json_revision(
            json!({"revision": revision, "capabilities": capabilities}),
            revision,
            &rid,
        ))
    })();
    result.unwrap_or_else(|response| response)
}

async fn identity_roles(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    let instance = "/identity/roles";
    let rid = request_id(&headers);
    let result = (|| -> Result<Response, Response> {
        let (_caller, tenant, caller_permissions) =
            caller_context(&service, &headers, instance, &rid)?;
        require_capability(&caller_permissions, "identity.roles.manage", instance, &rid)?;
        let roles = service
            .list_roles(tenant)
            .map_err(|error| app_error(error, instance, &rid))?;
        let revision = service.authorization_revision();
        let data: Vec<Value> = roles
            .into_iter()
            .map(|role| json!({"id": role.id, "role_key": role.role_key, "display_name": role.display_name, "permissions": role.permissions, "active": role.active}))
            .collect();
        Ok(json_revision(
            json!({
                "data": data,
                "meta": {
                    "request_id": rid,
                    "next_cursor": Value::Null,
                    "has_more": false,
                },
                "links": {
                    "self": instance,
                    "next": Value::Null,
                }
            }),
            revision,
            &rid,
        ))
    })();
    result.unwrap_or_else(|response| response)
}
