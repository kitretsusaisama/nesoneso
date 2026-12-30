//! HTTP surface for the native auth subsystem. All routes are plain Axum
//! handlers carrying an `AuthService` state; a host mounts the router at `/`,
//! or nests it under `/v1` for the versioned source-compatible API.

mod admin;
mod auth;
mod authz;
mod enterprise;
mod oidc;
mod scim;

use std::collections::HashMap;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use eghil_foundation::{AppError, PrincipalId, TenantId};
use eghil_http::{CookieJar, SESSION_COOKIE};
use serde_json::{json, Value};

use crate::error::error_json;
use crate::jwt::JwtClaims;
use crate::service::{AuthService, LoginOutcome, RequestMeta};

pub(crate) type ApiError = (StatusCode, Json<Value>);
pub(crate) type ApiResult = Result<Response, ApiError>;

pub fn router(service: AuthService) -> Router {
    let throttle_state = service.clone();
    Router::new()
        .merge(auth::router())
        .merge(oidc::router())
        .merge(scim::router())
        .merge(admin::router())
        .merge(authz::router())
        .merge(enterprise::router())
        .merge(crate::console::router())
        .layer(middleware::from_fn(platform_headers))
        .layer(middleware::from_fn_with_state(
            throttle_state,
            api_rate_limit,
        ))
        .with_state(service)
}

/// Request ID + defensive security headers applied to the entire native auth
/// surface (mirrors the source middleware stack without hiding host headers).
async fn platform_headers(request: Request, next: Next) -> Response {
    let incoming_id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .filter(|value| {
            !value.is_empty() && value.len() <= 128 && value.bytes().all(|b| b.is_ascii_graphic())
        })
        .map(str::to_string);
    let request_id = incoming_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut request = request;
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        request
            .headers_mut()
            .insert(HeaderName::from_static("x-request-id"), value);
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        HeaderName::from_static("x-request-id"),
        HeaderValue::from_str(&request_id).unwrap_or_else(|_| HeaderValue::from_static("invalid")),
    );
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "strict-origin-when-cross-origin"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), payment=()",
        ),
    ] {
        headers
            .entry(HeaderName::from_static(name))
            .or_insert(HeaderValue::from_static(value));
    }
    response
}

/// Global token-bucket admission gate when the host configured a throttle
/// store. Harnesses without a throttle store pass through (per-route limits
/// still apply on sensitive auth endpoints).
async fn api_rate_limit(
    State(service): State<AuthService>,
    request: Request,
    next: Next,
) -> Response {
    if !service.throttle_present() {
        return next.run(request).await;
    }
    let path = request.uri().path();
    let method = request.method().as_str();
    let skip = method == "OPTIONS"
        || path.ends_with("/health")
        || path == "/health"
        || path.contains("/.well-known/")
        || path.ends_with("/auth/certs")
        || path.starts_with("/api-docs")
        || path.starts_with("/swagger-ui")
        || path.contains("/admin/login")
        || path.contains("/admin/register");
    if skip {
        return next.run(request).await;
    }
    let ip = request
        .headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 128)
        .or_else(|| {
            request
                .headers()
                .get("x-real-ip")
                .and_then(|value| value.to_str().ok())
                .filter(|value| value.len() <= 128)
        })
        .unwrap_or("anonymous");
    let key = format!("auth:http:{ip}:{method}:{path}");
    match service.take_throttle(&key, 300, 5.0).await {
        Ok(true) => next.run(request).await,
        Ok(false) => error_json(&crate::error::rate_limited()).into_response(),
        Err(error) => error_json(&error).into_response(),
    }
}

pub(crate) fn err(error: AppError) -> ApiError {
    error_json(&error)
}

pub(crate) fn ok(value: Value) -> Response {
    Json(value).into_response()
}

pub(crate) fn created(value: Value) -> Response {
    (StatusCode::CREATED, Json(value)).into_response()
}

pub(crate) fn with_cookie(mut response: Response, cookie: Option<String>) -> Response {
    if let Some(cookie) = cookie {
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    response
}

pub(crate) fn request_meta(
    headers: &HeaderMap,
    device: Option<&str>,
    ip: Option<&str>,
    geolocation: Option<&str>,
) -> RequestMeta {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(512).collect::<String>())
    };
    RequestMeta {
        ip: ip
            .map(str::to_string)
            .or_else(|| {
                header("x-forwarded-for")
                    .and_then(|v| v.split(',').next().map(|s| s.trim().to_string()))
            })
            .or_else(|| header("x-real-ip")),
        user_agent: header("user-agent"),
        device: device.map(str::to_string).or_else(|| header("x-device-id")),
        geolocation: geolocation.map(str::to_string),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct AuthContext {
    pub principal_id: PrincipalId,
    pub tenant_id: Option<TenantId>,
    #[allow(dead_code)]
    pub claims: Option<JwtClaims>,
}

pub(crate) fn resolve_auth(
    service: &AuthService,
    headers: &HeaderMap,
) -> Result<AuthContext, ApiError> {
    if let Some(token) = eghil_http::bearer_token(headers) {
        let claims = service.verify_bearer_or_pat(token).map_err(err)?;
        let principal_id = uuid::Uuid::parse_str(&claims.sub)
            .map(PrincipalId::from_uuid)
            .map_err(|_| err(AppError::unauthenticated()))?;
        let tenant_id = claims
            .tenant
            .as_deref()
            .and_then(|value| uuid::Uuid::parse_str(value).ok())
            .map(TenantId::from_uuid);
        return Ok(AuthContext {
            principal_id,
            tenant_id,
            claims: Some(claims),
        });
    }
    let jar = CookieJar::from_headers(headers);
    if let Some(raw) = jar.get(SESSION_COOKIE) {
        if let Some(session) = service.resolve_session_cookie(raw).map_err(err)? {
            return Ok(AuthContext {
                principal_id: session.principal,
                tenant_id: session.tenant,
                claims: None,
            });
        }
    }
    Err(err(AppError::unauthenticated()))
}

pub(crate) fn require_tenant(context: &AuthContext) -> Result<TenantId, ApiError> {
    context
        .tenant_id
        .ok_or_else(|| err(AppError::denied("tenant context is required")))
}

pub(crate) fn require_admin(
    service: &AuthService,
    headers: &HeaderMap,
) -> Result<(PrincipalId, TenantId), ApiError> {
    let context = resolve_auth(service, headers)?;
    let tenant = require_tenant(&context)?;
    if !service.is_admin(tenant, context.principal_id) {
        return Err(err(AppError::denied("administrator role is required")));
    }
    Ok((context.principal_id, tenant))
}

pub(crate) fn login_body(outcome: LoginOutcome) -> (Value, Option<String>) {
    let mut body = json!({
        "user": outcome.user,
        "principal_id": outcome.user.id,
        "tenant_id": outcome.user.tenant_id,
        "requires_mfa": outcome.requires_mfa,
        "mfa_ticket": outcome.mfa_ticket,
        "mfa_methods": outcome.mfa_methods,
    });
    let mut cookie = None;
    if let Some(tokens) = outcome.tokens {
        body["access_token"] = json!(tokens.access_token);
        body["token"] = json!(tokens.access_token);
        body["refresh_token"] = json!(tokens.refresh_token);
        body["token_type"] = json!(tokens.token_type);
        body["expires_in"] = json!(tokens.expires_in);
        body["scope"] = json!(tokens.scope);
        if let Some(pat) = &tokens.personal_access_token {
            body["personal_access_token"] = json!(pat);
        }
        cookie = tokens.session_cookie.clone();
    }
    (body, cookie)
}

pub(crate) fn parse_form(bytes: &[u8]) -> Result<HashMap<String, String>, AppError> {
    if bytes.len() > 1024 * 1024 {
        return Err(AppError::validation("form body exceeds limit"));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| AppError::validation("form body is not valid UTF-8"))?;
    let mut out = HashMap::new();
    for pair in text.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(key)?;
        let value = percent_decode(value)?;
        if key.is_empty() || key.len() > 256 || value.len() > 8192 {
            return Err(AppError::validation("form field exceeds limits"));
        }
        if out.insert(key, value).is_some() {
            return Err(AppError::validation("duplicate form field"));
        }
    }
    Ok(out)
}

pub(crate) fn percent_decode(input: &str) -> Result<String, AppError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(AppError::validation("malformed percent encoding"));
                }
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .map_err(|_| AppError::validation("malformed percent encoding"))?;
                let byte = u8::from_str_radix(hex, 16)
                    .map_err(|_| AppError::validation("malformed percent encoding"))?;
                out.push(byte);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| AppError::validation("form value is not valid UTF-8"))
}

pub(crate) fn parse_uuid(raw: &str, what: &str) -> Result<uuid::Uuid, ApiError> {
    uuid::Uuid::parse_str(raw.trim())
        .map_err(|_| err(AppError::validation(format!("{what} must be a uuid"))))
}

pub(crate) fn parse_principal(raw: &str) -> Result<PrincipalId, ApiError> {
    Ok(PrincipalId::from_uuid(parse_uuid(raw, "principal id")?))
}

pub(crate) fn query_pair(query: &HashMap<String, String>, key: &str) -> Option<String> {
    query.get(key).cloned().filter(|value| !value.is_empty())
}
