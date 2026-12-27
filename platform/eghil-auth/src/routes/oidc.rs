//! OIDC/OAuth 2.1 provider + relying-party, SAML SP and SSO admin endpoints.

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use eghil_foundation::AppError;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    err, login_body, ok, parse_form, percent_decode, request_meta, require_admin, resolve_auth,
    with_cookie, ApiResult,
};
use crate::oidc::{AuthorizeRequest, TokenRequest};
use crate::service::AuthService;

const B64STD: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::STANDARD;

pub fn router() -> Router<AuthService> {
    Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/auth/certs", get(jwks))
        .route("/auth/authorize", get(authorize))
        .route("/auth/token", post(token))
        .route("/auth/userinfo", get(userinfo))
        .route("/auth/userinfo", post(userinfo))
        .route("/auth/revoke", post(revoke))
        .route("/auth/oidc/login", get(oidc_login))
        .route("/auth/oidc/callback", get(oidc_callback))
        .route("/auth/saml/metadata", get(saml_metadata))
        .route("/auth/saml/login", get(saml_login))
        .route("/auth/saml/acs", post(saml_acs))
        .route(
            "/auth/admin/oauth-clients",
            get(list_oauth_clients).post(create_oauth_client),
        )
        .route(
            "/auth/admin/sso/oidc",
            get(list_oidc_connections).post(create_oidc_connection),
        )
        .route("/auth/admin/sso/oidc/{id}", delete(delete_oidc_connection))
        .route("/auth/admin/sso/saml", post(create_saml_connection))
        .route("/auth/admin/sso/saml/{id}", delete(delete_saml_connection))
}

async fn discovery(State(service): State<AuthService>) -> ApiResult {
    Ok(ok(service.oidc_discovery()))
}

async fn jwks(State(service): State<AuthService>) -> ApiResult {
    Ok(ok(service.oidc_jwks()))
}

#[derive(Debug, Deserialize)]
struct AuthorizeQuery {
    client_id: Option<String>,
    redirect_uri: Option<String>,
    response_type: Option<String>,
    scope: Option<String>,
    state: Option<String>,
    nonce: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
}

async fn authorize(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<AuthorizeQuery>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = context
        .tenant_id
        .ok_or_else(|| err(AppError::denied("tenant context is required")))?;
    let request = AuthorizeRequest {
        client_id: query
            .client_id
            .filter(|value| !value.is_empty())
            .ok_or_else(|| err(AppError::validation("client_id is required")))?,
        redirect_uri: query
            .redirect_uri
            .filter(|value| !value.is_empty())
            .ok_or_else(|| err(AppError::validation("redirect_uri is required")))?,
        response_type: query
            .response_type
            .filter(|value| !value.is_empty())
            .ok_or_else(|| err(AppError::validation("response_type is required")))?,
        scope: query
            .scope
            .filter(|value| !value.is_empty())
            .ok_or_else(|| err(AppError::validation("scope is required")))?,
        state: query.state,
        nonce: query.nonce,
        code_challenge: query
            .code_challenge
            .filter(|value| !value.is_empty())
            .ok_or_else(|| err(AppError::validation("code_challenge is required")))?,
        code_challenge_method: query
            .code_challenge_method
            .filter(|value| !value.is_empty())
            .ok_or_else(|| err(AppError::validation("code_challenge_method is required")))?,
    };
    let url = service
        .oidc_authorize(&request, context.principal_id, tenant)
        .map_err(err)?;
    redirect_response(&url)
}

fn redirect_response(url: &str) -> ApiResult {
    if url.len() > 4096 || url.chars().any(char::is_control) {
        return Err(err(AppError::validation("redirect URL is invalid")));
    }
    let value = HeaderValue::from_str(url)
        .map_err(|_| err(AppError::validation("redirect URL is invalid")))?;
    let mut response = StatusCode::FOUND.into_response();
    response.headers_mut().insert(header::LOCATION, value);
    Ok(response)
}

fn parse_basic_client(headers: &HeaderMap) -> Result<Option<(String, Option<String>)>, AppError> {
    let Some(raw) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Basic "))
    else {
        return Ok(None);
    };
    let decoded = B64STD
        .decode(raw.trim())
        .map_err(|_| AppError::unauthenticated())?;
    let text = String::from_utf8(decoded).map_err(|_| AppError::unauthenticated())?;
    let (client_id, secret) = text.split_once(':').ok_or_else(AppError::unauthenticated)?;
    let client_id = percent_decode(client_id)?;
    let secret = percent_decode(secret)?;
    if client_id.is_empty() || client_id.len() > 256 || secret.len() > 512 {
        return Err(AppError::unauthenticated());
    }
    Ok(Some((client_id, Some(secret))))
}

fn parse_token_request(headers: &HeaderMap, body: &Bytes) -> Result<TokenRequest, AppError> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let mut request = if content_type.starts_with("application/json") {
        let value: Value = serde_json::from_slice(body)
            .map_err(|_| AppError::validation("token body is not valid JSON"))?;
        TokenRequest {
            grant_type: value
                .get("grant_type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            code: value
                .get("code")
                .and_then(Value::as_str)
                .map(str::to_string),
            redirect_uri: value
                .get("redirect_uri")
                .and_then(Value::as_str)
                .map(str::to_string),
            code_verifier: value
                .get("code_verifier")
                .and_then(Value::as_str)
                .map(str::to_string),
            refresh_token: value
                .get("refresh_token")
                .and_then(Value::as_str)
                .map(str::to_string),
            client_id: value
                .get("client_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            client_secret: value
                .get("client_secret")
                .and_then(Value::as_str)
                .map(str::to_string),
            scope: value
                .get("scope")
                .and_then(Value::as_str)
                .map(str::to_string),
        }
    } else {
        let form = parse_form(body)?;
        TokenRequest {
            grant_type: form.get("grant_type").cloned().unwrap_or_default(),
            code: form.get("code").cloned(),
            redirect_uri: form.get("redirect_uri").cloned(),
            code_verifier: form.get("code_verifier").cloned(),
            refresh_token: form.get("refresh_token").cloned(),
            client_id: form.get("client_id").cloned().unwrap_or_default(),
            client_secret: form.get("client_secret").cloned(),
            scope: form.get("scope").cloned(),
        }
    };
    if let Some((basic_id, basic_secret)) = parse_basic_client(headers)? {
        if !request.client_id.is_empty() && request.client_id != basic_id {
            return Err(AppError::unauthenticated());
        }
        if request.client_secret.is_some() {
            return Err(AppError::unauthenticated());
        }
        request.client_id = basic_id;
        request.client_secret = basic_secret;
    }
    Ok(request)
}

async fn token(State(service): State<AuthService>, headers: HeaderMap, body: Bytes) -> ApiResult {
    let request = parse_token_request(&headers, &body).map_err(err)?;
    let response = service.oidc_token(&request).map_err(err)?;
    Ok(ok(response))
}

async fn userinfo(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let token =
        eghil_http::bearer_token(&headers).ok_or_else(|| err(AppError::unauthenticated()))?;
    let info = service.oidc_userinfo(token).map_err(err)?;
    Ok(ok(info))
}

async fn revoke(State(service): State<AuthService>, headers: HeaderMap, body: Bytes) -> ApiResult {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let token = if content_type.starts_with("application/json") {
        let value: Value = serde_json::from_slice(&body)
            .map_err(|_| err(AppError::validation("revoke body is not valid JSON")))?;
        value
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_string)
    } else {
        parse_form(&body).map_err(err)?.get("token").cloned()
    }
    .filter(|value| !value.is_empty())
    .ok_or_else(|| err(AppError::validation("token is required")))?;
    service.oidc_revoke(&token).map_err(err)?;
    Ok(ok(json!({})))
}

// -------------------------------------------------------------- OIDC client

#[derive(Debug, Deserialize)]
struct OidcLoginQuery {
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    connection_id: Option<String>,
    #[serde(default)]
    format: Option<String>,
}

async fn oidc_login(
    State(service): State<AuthService>,
    Query(query): Query<OidcLoginQuery>,
) -> ApiResult {
    let tenant_raw = query.tenant.or(query.tenant_id);
    let tenant = service.resolve_tenant(tenant_raw.as_deref()).map_err(err)?;
    let started = service
        .oidc_login_start(tenant, query.connection_id.as_deref())
        .await
        .map_err(err)?;
    if query.format.as_deref() == Some("json") {
        return Ok(ok(started));
    }
    let url = started
        .get("redirect_url")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            err(AppError::internal(
                "OIDC login did not produce a redirect URL",
            ))
        })?;
    redirect_response(url)
}

#[derive(Debug, Deserialize)]
struct OidcCallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

async fn oidc_callback(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<OidcCallbackQuery>,
) -> ApiResult {
    let code = query
        .code
        .filter(|value| !value.is_empty())
        .ok_or_else(|| err(AppError::validation("code is required")))?;
    let state = query
        .state
        .filter(|value| !value.is_empty())
        .ok_or_else(|| err(AppError::validation("state is required")))?;
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .oidc_callback(&code, &state, &meta)
        .await
        .map_err(err)?;
    let (value, cookie) = login_body(outcome);
    Ok(with_cookie(ok(value), cookie))
}

// ---------------------------------------------------------------- SAML

#[derive(Debug, Deserialize)]
struct SamlMetadataQuery {
    #[serde(default)]
    connection_id: Option<String>,
}

async fn saml_metadata(
    State(service): State<AuthService>,
    Query(query): Query<SamlMetadataQuery>,
) -> ApiResult {
    let xml = service
        .saml_metadata(query.connection_id.as_deref())
        .map_err(err)?;
    let mut response = Response::new(axum::body::Body::from(xml));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/samlmetadata+xml; charset=utf-8"),
    );
    Ok(response)
}

#[derive(Debug, Deserialize)]
struct SamlLoginQuery {
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    connection_id: Option<String>,
    #[serde(default)]
    relay_state: Option<String>,
}

async fn saml_login(
    State(service): State<AuthService>,
    Query(query): Query<SamlLoginQuery>,
) -> ApiResult {
    let tenant_raw = query.tenant.or(query.tenant_id);
    let tenant = service.resolve_tenant(tenant_raw.as_deref()).map_err(err)?;
    let started = service
        .saml_login_start(
            tenant,
            query.connection_id.as_deref(),
            query.relay_state.as_deref(),
        )
        .map_err(err)?;
    Ok(ok(started))
}

#[derive(Debug, Deserialize)]
struct SamlAcsBody {
    #[serde(default, alias = "SAMLResponse")]
    saml_response: Option<String>,
    #[serde(default, alias = "RelayState")]
    relay_state: Option<String>,
}

async fn saml_acs(
    State(service): State<AuthService>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let parsed = if content_type.starts_with("application/json") {
        serde_json::from_slice::<SamlAcsBody>(&body)
            .map_err(|_| AppError::validation("SAML ACS body is not valid JSON"))
            .map_err(err)?
    } else {
        let form = parse_form(&body).map_err(err)?;
        SamlAcsBody {
            saml_response: form.get("SAMLResponse").cloned(),
            relay_state: form.get("RelayState").cloned(),
        }
    };
    let response_b64 = parsed
        .saml_response
        .filter(|value| !value.is_empty())
        .ok_or_else(|| err(AppError::validation("SAMLResponse is required")))?;
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .saml_acs(&response_b64, parsed.relay_state.as_deref(), &meta)
        .map_err(err)?;
    let (value, cookie) = login_body(outcome);
    Ok(with_cookie(ok(value), cookie))
}

// ------------------------------------------------------------ SSO admin

#[derive(Debug, Deserialize)]
struct CreateOidcConnectionBody {
    #[serde(default)]
    display_name: String,
    issuer: String,
    #[serde(default)]
    discovery_url: Option<String>,
    client_id: String,
    client_secret: String,
    redirect_uri: String,
    #[serde(default)]
    scopes: Vec<String>,
}

async fn create_oidc_connection(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateOidcConnectionBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let created = service
        .create_oidc_connection(
            tenant,
            &body.display_name,
            &body.issuer,
            body.discovery_url.as_deref(),
            &body.client_id,
            &body.client_secret,
            &body.redirect_uri,
            body.scopes,
        )
        .map_err(err)?;
    Ok(super::created(created))
}

async fn list_oidc_connections(
    State(service): State<AuthService>,
    headers: HeaderMap,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let connections = service.list_oidc_connections(tenant).map_err(err)?;
    Ok(ok(json!({ "connections": connections })))
}

async fn delete_oidc_connection(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service.delete_sso_connection(tenant, &id).map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct CreateSamlConnectionBody {
    #[serde(default)]
    display_name: String,
    idp_entity_id: String,
    sso_url: String,
    #[serde(alias = "cert", alias = "idp_cert", alias = "idp_certificate_pem")]
    idp_certificate: String,
    #[serde(default)]
    allow_idp_initiated: bool,
}

async fn create_saml_connection(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateSamlConnectionBody>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    let created = service
        .create_saml_connection(
            tenant,
            &body.display_name,
            &body.idp_entity_id,
            &body.sso_url,
            &body.idp_certificate,
            body.allow_idp_initiated,
        )
        .map_err(err)?;
    Ok(super::created(created))
}

async fn delete_saml_connection(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let (_, tenant) = require_admin(&service, &headers)?;
    service.delete_sso_connection(tenant, &id).map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct CreateOauthClientBody {
    name: String,
    redirect_uris: Vec<String>,
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(default)]
    public_client: bool,
}

async fn create_oauth_client(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<CreateOauthClientBody>,
) -> ApiResult {
    require_admin(&service, &headers)?;
    let (client, secret) = service
        .register_oauth_client(
            &body.name,
            body.redirect_uris,
            body.scopes,
            body.public_client,
        )
        .map_err(err)?;
    Ok(super::created(
        json!({ "client": client, "client_secret": secret }),
    ))
}

async fn list_oauth_clients(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    require_admin(&service, &headers)?;
    let clients = service.list_oauth_clients().map_err(err)?;
    Ok(ok(json!({ "clients": clients })))
}
