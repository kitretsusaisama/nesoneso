//! Core account, OTP, verification, password, MFA, passkey and magic-link HTTP
//! endpoints.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use eghil_foundation::AppError;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    created, err, login_body, ok, query_pair, request_meta, require_tenant, resolve_auth,
    with_cookie, ApiResult,
};
use crate::error::invalid_token;
use crate::service::{AuthService, KIND_OTP};

pub fn router() -> Router<AuthService> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/register", post(register))
        .route("/auth/register/lazy", post(lazy_register))
        .route("/auth/otp/request", post(otp_request))
        .route("/auth/otp/verify", post(otp_verify))
        .route("/auth/login/otp", post(login_otp))
        .route("/auth/profile/complete", post(profile_complete))
        .route("/auth/verify/email/send", post(verify_email_send))
        .route("/auth/verify/email", get(verify_email_confirm))
        .route("/auth/verify/phone/send", post(verify_phone_send))
        .route("/auth/verify/phone/confirm", post(verify_phone_confirm))
        .route("/auth/email-verification/request", post(verify_email_send))
        .route(
            "/auth/email-verification/confirm",
            post(verify_email_confirm_post),
        )
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/confirm", post(confirm_password))
        .route("/auth/password-reset/request", post(password_reset_request))
        .route(
            "/auth/password-reset/complete",
            post(password_reset_complete),
        )
        .route("/auth/password/change", post(password_change))
        .route("/auth/magic-link/request", post(magic_link_request))
        .route("/auth/magic-link/consume", post(magic_link_consume))
        .route("/auth/magic-link/consume", get(magic_link_consume_get))
        .route("/auth/mfa/totp/setup", post(totp_setup))
        .route("/auth/mfa/totp/confirm", post(totp_confirm))
        .route("/auth/mfa/totp/disable", post(totp_disable))
        .route("/auth/mfa/status", get(mfa_status))
        .route("/auth/mfa/verify", post(mfa_verify))
        .route(
            "/auth/passkeys/register/begin",
            post(passkey_register_begin),
        )
        .route(
            "/auth/passkeys/register/finish",
            post(passkey_register_finish),
        )
        .route("/auth/passkeys", get(passkey_list))
        .route("/auth/passkeys/{id}", delete(passkey_delete))
        .route("/auth/passkeys/login/begin", post(passkey_login_begin))
        .route("/auth/passkeys/login/finish", post(passkey_login_finish))
        .route(
            "/auth/webauthn/register/begin",
            post(passkey_register_begin),
        )
        .route(
            "/auth/webauthn/register/finish",
            post(passkey_register_finish),
        )
        .route("/auth/webauthn/login/begin", post(passkey_login_begin))
        .route("/auth/webauthn/login/finish", post(passkey_login_finish))
        .route("/auth/flow/start", post(flow_start))
        .route("/auth/flow/{id}", get(flow_get))
        .route("/auth/flow/{id}/resume", post(flow_resume))
        .route("/auth/flow/{id}/submit", post(flow_resume))
        .route("/auth/health", get(health))
        .route("/health", get(health))
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "message": "SSO Platform API is healthy",
        "service": "eghil-auth",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

#[derive(Debug, Deserialize)]
struct LoginBody {
    #[serde(default)]
    identifier: Option<String>,
    #[serde(default)]
    email: Option<String>,
    password: String,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    remember: bool,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    ip_address: Option<String>,
    #[serde(default)]
    geolocation: Option<String>,
}

async fn login(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> ApiResult {
    let identifier = body
        .identifier
        .or(body.email)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| err(AppError::validation("identifier is required")))?;
    let throttle_key = format!(
        "auth:login:{}",
        crate::mfa::sha256_hex(&identifier.to_ascii_lowercase())
    );
    if !service
        .take_throttle(&throttle_key, 60, 1.0)
        .await
        .map_err(err)?
    {
        return Err(err(crate::error::rate_limited()));
    }
    let tenant = body.tenant.or(body.tenant_id);
    let meta = request_meta(
        &headers,
        body.device_id.as_deref(),
        body.ip_address.as_deref(),
        body.geolocation.as_deref(),
    );
    let outcome = service
        .login(
            &identifier,
            &body.password,
            tenant.as_deref(),
            body.mode.as_deref(),
            body.remember,
            &meta,
        )
        .map_err(err)?;
    let (value, cookie) = login_body(outcome);
    Ok(with_cookie(ok(value), cookie))
}

#[derive(Debug, Deserialize)]
struct RegisterBody {
    #[serde(default)]
    identifier_type: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    primary_identifier: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    profile: Value,
    #[serde(default)]
    require_verification: Option<bool>,
    #[serde(default)]
    #[allow(dead_code)]
    mode: Option<String>,
}

async fn register(
    State(service): State<AuthService>,
    _headers: HeaderMap,
    Json(body): Json<RegisterBody>,
) -> ApiResult {
    let identifier_type = body.identifier_type.as_deref().unwrap_or_else(|| {
        if body.email.is_some() && body.phone.is_some() {
            "both"
        } else if body.phone.is_some() {
            "phone"
        } else {
            "email"
        }
    });
    let (email, phone) = match identifier_type {
        "email" => {
            if body.email.as_deref().is_none_or(|v| v.trim().is_empty()) {
                return Err(err(AppError::validation(
                    "email is required when identifier_type is email",
                )));
            }
            (body.email.as_deref(), None)
        }
        "phone" => {
            if body.phone.as_deref().is_none_or(|v| v.trim().is_empty()) {
                return Err(err(AppError::validation(
                    "phone is required when identifier_type is phone",
                )));
            }
            (None, body.phone.as_deref())
        }
        "both" => {
            if body.email.as_deref().is_none_or(|v| v.trim().is_empty())
                || body.phone.as_deref().is_none_or(|v| v.trim().is_empty())
            {
                return Err(err(AppError::validation(
                    "email and phone are both required",
                )));
            }
            match body.primary_identifier.as_deref() {
                Some("email") | Some("phone") => {}
                _ => return Err(err(AppError::validation(
                    "primary_identifier must be email or phone when both identifiers are supplied",
                ))),
            }
            (body.email.as_deref(), body.phone.as_deref())
        }
        _ => {
            return Err(err(AppError::validation(
                "identifier_type must be email, phone, or both",
            )))
        }
    };
    if body.require_verification == Some(false) {
        // Still issue verification material for security; the caller may ignore it.
    }
    let throttle_key = format!(
        "auth:register:{}",
        crate::mfa::sha256_hex(
            email
                .or(phone)
                .unwrap_or("unknown")
                .to_ascii_lowercase()
                .as_str()
        )
    );
    if !service
        .take_throttle(&throttle_key, 30, 0.5)
        .await
        .map_err(err)?
    {
        return Err(err(crate::error::rate_limited()));
    }
    let tenant = body.tenant.or(body.tenant_id);
    let profile = if body.profile.is_null() {
        json!({})
    } else {
        body.profile
    };
    let outcome = service
        .register(
            email,
            phone,
            body.password.as_deref(),
            tenant.as_deref(),
            profile,
        )
        .map_err(err)?;
    let user_value = serde_json::to_value(&outcome.user).unwrap_or(Value::Null);
    let mut value = json!({
        "user_id": outcome.user.id,
        "status": "active",
        "email": outcome.user.email,
        "phone": outcome.user.phone,
        "identifier_type": identifier_type,
        "verification_required": outcome.verification_required,
        "verification_sent_to": outcome.verification_sent_to,
        "created_at": outcome.user.created_at,
        "user": user_value,
    });
    if let Some(token) = outcome.verification_token {
        value["verification_token"] = json!(token);
    }
    Ok(with_cookie(created(value), None))
}

#[derive(Debug, Deserialize)]
struct LazyRegisterBody {
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
    identifier: String,
    #[serde(default)]
    identifier_type: Option<String>,
}

async fn lazy_register(
    State(service): State<AuthService>,
    Json(body): Json<LazyRegisterBody>,
) -> ApiResult {
    let (detected, _) = service.detect_identifier(&body.identifier).map_err(err)?;
    if let Some(expected) = &body.identifier_type {
        let expected = if expected == "email" {
            "email"
        } else if expected == "phone" {
            "phone"
        } else {
            return Err(err(AppError::validation(
                "identifier_type must be email or phone",
            )));
        };
        if expected != detected {
            return Err(err(AppError::validation(
                "identifier_type does not match identifier",
            )));
        }
    }
    let tenant = body.tenant.or(body.tenant_id);
    let (user, is_new) = service
        .lazy_register(&body.identifier, tenant.as_deref())
        .map_err(err)?;
    Ok(ok(json!({
        "user_id": user.id,
        "is_new": is_new,
        "status": user.status,
        "user": user,
    })))
}

#[derive(Debug, Deserialize)]
struct OtpRequestBody {
    identifier: String,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default = "default_otp_purpose")]
    purpose: String,
    #[serde(default)]
    delivery_method: Option<String>,
}

fn default_otp_purpose() -> String {
    "login".into()
}

async fn otp_request(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<OtpRequestBody>,
) -> ApiResult {
    let throttle_key = format!(
        "auth:otp:{}",
        crate::mfa::sha256_hex(&format!(
            "{}|{}",
            body.tenant
                .as_deref()
                .or(body.tenant_id.as_deref())
                .unwrap_or(""),
            body.identifier.to_ascii_lowercase()
        ))
    );
    if !service
        .take_throttle(&throttle_key, 20, 0.2)
        .await
        .map_err(err)?
    {
        return Err(err(crate::error::rate_limited()));
    }
    let tenant = body.tenant.or(body.tenant_id);
    let outcome = service
        .request_otp(
            &body.identifier,
            tenant.as_deref(),
            &body.purpose,
            body.delivery_method.as_deref(),
        )
        .map_err(err)?;
    let _ = headers;
    Ok(ok(serde_json::to_value(outcome).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct OtpVerifyBody {
    session_id: Uuid,
    otp: String,
}

async fn otp_verify(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<OtpVerifyBody>,
) -> ApiResult {
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .verify_otp(body.session_id, &body.otp, &meta, false)
        .map_err(err)?;
    let mut value = json!({
        "verified": outcome.verified,
        "message": outcome.message,
        "user_id": outcome.user_id,
        "is_new_user": outcome.is_new_user,
        "is_profile_complete": outcome.is_profile_complete,
    });
    let cookie = if let Some(tokens) = outcome.tokens {
        value["access_token"] = json!(tokens.access_token);
        value["token"] = json!(tokens.access_token);
        value["refresh_token"] = json!(tokens.refresh_token);
        value["token_type"] = json!(tokens.token_type);
        value["expires_in"] = json!(tokens.expires_in);
        tokens.session_cookie
    } else {
        None
    };
    let response = if outcome.verified {
        ok(value)
    } else {
        (StatusCode::UNAUTHORIZED, Json(value)).into_response()
    };
    Ok(with_cookie(response, cookie))
}

#[derive(Debug, Deserialize)]
struct LoginOtpBody {
    identifier: String,
    otp: String,
    session_id: Uuid,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
}

async fn login_otp(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<LoginOtpBody>,
) -> ApiResult {
    let (_, normalized) = service.detect_identifier(&body.identifier).map_err(err)?;
    let record = service
        .store()
        .get(KIND_OTP, &body.session_id.to_string())
        .map_err(err)?
        .ok_or_else(|| err(invalid_token()))?;
    if record.data.get("identifier").and_then(Value::as_str) != Some(normalized.as_str()) {
        return Err(err(AppError::validation("Identifier mismatch")));
    }
    if let Some(tenant_raw) = body.tenant.or(body.tenant_id) {
        let expected = service.resolve_tenant(Some(&tenant_raw)).map_err(err)?;
        let actual: Option<eghil_foundation::TenantId> = record
            .data
            .get("tenant_id")
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok());
        if actual.is_some_and(|actual| actual != expected) {
            return Err(err(invalid_token()));
        }
    }
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .verify_otp(body.session_id, &body.otp, &meta, true)
        .map_err(err)?;
    if !outcome.verified {
        return Err(err(crate::error::invalid_credentials()));
    }
    let tokens = outcome.tokens.ok_or_else(|| err(invalid_token()))?;
    let mut value = json!({
        "token": tokens.access_token,
        "access_token": tokens.access_token,
        "refresh_token": tokens.refresh_token,
        "token_type": tokens.token_type,
        "expires_in": tokens.expires_in,
        "user_id": outcome.user_id,
        "is_new_user": outcome.is_new_user,
        "is_profile_complete": outcome.is_profile_complete,
    });
    if let Some(pat) = &tokens.personal_access_token {
        value["personal_access_token"] = json!(pat);
    }
    let cookie = tokens.session_cookie;
    Ok(with_cookie(ok(value), cookie))
}

#[derive(Debug, Deserialize)]
struct ProfileCompleteBody {
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    profile: Value,
}

async fn profile_complete(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<ProfileCompleteBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let profile = if body.profile.is_null() {
        json!({})
    } else {
        body.profile
    };
    let user = service
        .complete_profile(
            context.principal_id,
            context.tenant_id,
            body.password.as_deref(),
            profile,
        )
        .map_err(err)?;
    Ok(ok(json!({
        "success": true,
        "message": "Profile completed successfully",
        "user_id": user.id,
        "user": user,
    })))
}

#[derive(Debug, Deserialize)]
struct EmailSendBody {
    email: String,
}

async fn verify_email_send(
    State(service): State<AuthService>,
    Json(body): Json<EmailSendBody>,
) -> ApiResult {
    let email = service.validate_email(&body.email).map_err(err)?;
    let mut token = None;
    if let Some(principal) = service.principals().by_email(&email).map_err(err)? {
        token = service
            .resend_email_verification(principal.id)
            .map_err(err)?;
    }
    let mut value = json!({ "sent": true });
    if let Some(token) = token {
        value["token"] = json!(token);
    }
    Ok(ok(value))
}

async fn verify_email_confirm(
    State(service): State<AuthService>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let token = query_pair(&query, "token")
        .ok_or_else(|| err(AppError::validation("token is required")))?;
    let principal_id = service.verify_contact_token(&token).map_err(err)?;
    Ok(ok(
        json!({ "verified": true, "principal_id": principal_id }),
    ))
}

#[derive(Debug, Deserialize)]
struct EmailConfirmBody {
    token: String,
}

async fn verify_email_confirm_post(
    State(service): State<AuthService>,
    Json(body): Json<EmailConfirmBody>,
) -> ApiResult {
    let principal_id = service.verify_contact_token(&body.token).map_err(err)?;
    Ok(ok(
        json!({ "verified": true, "principal_id": principal_id }),
    ))
}

#[derive(Debug, Deserialize)]
struct PhoneSendBody {
    phone: String,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
}

async fn verify_phone_send(
    State(service): State<AuthService>,
    Json(body): Json<PhoneSendBody>,
) -> ApiResult {
    let tenant = body.tenant.or(body.tenant_id);
    let outcome = service
        .request_otp(
            &body.phone,
            tenant.as_deref(),
            "phone_verification",
            Some("sms"),
        )
        .map_err(err)?;
    Ok(ok(serde_json::to_value(outcome).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct PhoneConfirmBody {
    #[serde(default)]
    session_id: Option<Uuid>,
    #[serde(default)]
    otp: Option<String>,
    #[serde(default)]
    token: Option<String>,
}

async fn verify_phone_confirm(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<PhoneConfirmBody>,
) -> ApiResult {
    if let Some(token) = body.token {
        let principal_id = service.verify_contact_token(&token).map_err(err)?;
        return Ok(ok(
            json!({ "verified": true, "principal_id": principal_id }),
        ));
    }
    let session_id = body
        .session_id
        .ok_or_else(|| err(AppError::validation("session_id is required")))?;
    let otp = body
        .otp
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| err(AppError::validation("otp is required")))?;
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .verify_otp(session_id, &otp, &meta, false)
        .map_err(err)?;
    let response = if outcome.verified {
        ok(json!({
            "verified": true,
            "message": outcome.message,
            "user_id": outcome.user_id,
            "phone_verified": true,
        }))
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "verified": false, "message": outcome.message })),
        )
            .into_response()
    };
    Ok(response)
}

#[derive(Debug, Deserialize)]
struct RefreshBody {
    refresh_token: String,
}

async fn refresh(State(service): State<AuthService>, Json(body): Json<RefreshBody>) -> ApiResult {
    let refreshed = service.refresh(&body.refresh_token).map_err(err)?;
    Ok(ok(serde_json::to_value(refreshed).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize, Default)]
struct LogoutBody {
    #[serde(default)]
    refresh_token: Option<String>,
}

async fn logout(State(service): State<AuthService>, headers: HeaderMap, body: Bytes) -> ApiResult {
    let parsed: LogoutBody = if body.is_empty() {
        LogoutBody::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| err(AppError::validation("logout body is not valid JSON")))?
    };
    let access = eghil_http::bearer_token(&headers).map(str::to_string);
    let jar = eghil_http::CookieJar::from_headers(&headers);
    let session_cookie = jar.get(eghil_http::SESSION_COOKIE).map(str::to_string);
    service
        .logout(
            access.as_deref(),
            parsed.refresh_token.as_deref(),
            session_cookie.as_deref(),
        )
        .map_err(err)?;
    let cleared = service.clear_session_cookie().map_err(err)?;
    Ok(with_cookie(ok(json!({ "logged_out": true })), cleared))
}

async fn me(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let user = service
        .get_user_or_view(context.principal_id, context.tenant_id)
        .map_err(err)?;
    let mut value = serde_json::to_value(&user).unwrap_or(Value::Null);
    if let Some(tenant) = context.tenant_id {
        let roles = service
            .roles_for_principal(tenant, context.principal_id)
            .map_err(err)?;
        value["roles"] = serde_json::to_value(roles).unwrap_or(Value::Null);
    }
    Ok(ok(value))
}

#[derive(Debug, Deserialize)]
struct ConfirmBody {
    password: String,
}

async fn confirm_password(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<ConfirmBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let ok_confirmed = service
        .verify_password_for_confirm(context.principal_id, &body.password)
        .map_err(err)?;
    if !ok_confirmed {
        return Err(err(crate::error::invalid_credentials()));
    }
    Ok(ok(json!({ "confirmed": true })))
}

#[derive(Debug, Deserialize)]
struct ResetRequestBody {
    email: String,
}

async fn password_reset_request(
    State(service): State<AuthService>,
    Json(body): Json<ResetRequestBody>,
) -> ApiResult {
    let outcome = service.request_password_reset(&body.email).map_err(err)?;
    Ok(ok(serde_json::to_value(outcome).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct ResetCompleteBody {
    token: String,
    #[serde(alias = "new_password")]
    password: String,
}

async fn password_reset_complete(
    State(service): State<AuthService>,
    Json(body): Json<ResetCompleteBody>,
) -> ApiResult {
    let principal_id = service
        .complete_password_reset(&body.token, &body.password)
        .map_err(err)?;
    Ok(ok(json!({ "reset": true, "principal_id": principal_id })))
}

#[derive(Debug, Deserialize)]
struct PasswordChangeBody {
    current_password: String,
    new_password: String,
}

async fn password_change(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<PasswordChangeBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    service
        .change_password(
            context.principal_id,
            &body.current_password,
            &body.new_password,
        )
        .map_err(err)?;
    let cleared = service.clear_session_cookie().map_err(err)?;
    Ok(with_cookie(ok(json!({ "changed": true })), cleared))
}

#[derive(Debug, Deserialize)]
struct MagicLinkRequestBody {
    identifier: String,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
}

async fn magic_link_request(
    State(service): State<AuthService>,
    Json(body): Json<MagicLinkRequestBody>,
) -> ApiResult {
    let tenant = body.tenant.or(body.tenant_id);
    let outcome = service
        .request_magic_link(&body.identifier, tenant.as_deref())
        .map_err(err)?;
    Ok(ok(serde_json::to_value(outcome).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct MagicLinkConsumeBody {
    token: String,
}

async fn magic_link_consume(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<MagicLinkConsumeBody>,
) -> ApiResult {
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .consume_magic_link(&body.token, &meta)
        .map_err(err)?;
    let tokens = outcome.tokens.ok_or_else(|| err(invalid_token()))?;
    let cookie = tokens.session_cookie.clone();
    let value = json!({
        "verified": true,
        "user_id": outcome.user_id,
        "is_new_user": outcome.is_new_user,
        "is_profile_complete": outcome.is_profile_complete,
        "access_token": tokens.access_token,
        "token": tokens.access_token,
        "refresh_token": tokens.refresh_token,
        "token_type": tokens.token_type,
        "expires_in": tokens.expires_in,
    });
    Ok(with_cookie(ok(value), cookie))
}

async fn magic_link_consume_get(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let token = query_pair(&query, "token")
        .ok_or_else(|| err(AppError::validation("token is required")))?;
    let meta = request_meta(&headers, None, None, None);
    let outcome = service.consume_magic_link(&token, &meta).map_err(err)?;
    let tokens = outcome.tokens.ok_or_else(|| err(invalid_token()))?;
    let cookie = tokens.session_cookie.clone();
    let value = json!({
        "verified": true,
        "user_id": outcome.user_id,
        "is_new_user": outcome.is_new_user,
        "is_profile_complete": outcome.is_profile_complete,
        "access_token": tokens.access_token,
        "token": tokens.access_token,
        "refresh_token": tokens.refresh_token,
        "token_type": tokens.token_type,
        "expires_in": tokens.expires_in,
    });
    Ok(with_cookie(ok(value), cookie))
}

async fn totp_setup(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let setup = service
        .totp_setup(context.principal_id, tenant)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(setup).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct TotpConfirmBody {
    code: String,
}

async fn totp_confirm(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<TotpConfirmBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let confirmed = service
        .totp_confirm(context.principal_id, &body.code)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(confirmed).unwrap_or(Value::Null)))
}

async fn totp_disable(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<TotpConfirmBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    service
        .totp_disable(context.principal_id, &body.code)
        .map_err(err)?;
    Ok(ok(json!({ "disabled": true })))
}

async fn mfa_status(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let totp = service.totp_status(context.principal_id).map_err(err)?;
    let passkeys = service.passkeys(context.principal_id).map_err(err)?.len();
    Ok(ok(
        json!({ "totp_enabled": totp, "passkey_count": passkeys }),
    ))
}

#[derive(Debug, Deserialize)]
struct MfaVerifyBody {
    ticket: String,
    code: String,
    #[serde(default)]
    method: Option<String>,
}

async fn mfa_verify(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<MfaVerifyBody>,
) -> ApiResult {
    let meta = request_meta(&headers, None, None, None);
    let method = body.method.as_deref().unwrap_or("totp");
    let outcome = match method {
        "totp" => service.complete_mfa_totp(&body.ticket, &body.code, &meta),
        "recovery" | "backup_code" => {
            service.complete_mfa_recovery(&body.ticket, &body.code, &meta)
        }
        "otp" | "email" => service.complete_mfa_otp(&body.ticket, &body.code, &meta),
        _ => Err(AppError::validation(
            "method must be totp, recovery, or otp",
        )),
    }
    .map_err(err)?;
    let (value, cookie) = login_body(outcome);
    Ok(with_cookie(ok(value), cookie))
}

async fn passkey_register_begin(
    State(service): State<AuthService>,
    headers: HeaderMap,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let options = service
        .passkey_register_begin(context.principal_id, tenant)
        .map_err(err)?;
    Ok(ok(serde_json::to_value(options).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct PasskeyRegisterFinishBody {
    challenge: String,
    credential_id: String,
    client_data_json: String,
    attestation_object: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    transports: Vec<String>,
}

async fn passkey_register_finish(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<PasskeyRegisterFinishBody>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let tenant = require_tenant(&context)?;
    let view = service
        .passkey_register_finish(
            context.principal_id,
            tenant,
            &body.challenge,
            &body.credential_id,
            &body.client_data_json,
            &body.attestation_object,
            body.name.as_deref(),
            body.transports,
        )
        .map_err(err)?;
    Ok(created(json!({ "passkey": view })))
}

async fn passkey_list(State(service): State<AuthService>, headers: HeaderMap) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    let passkeys = service.passkeys(context.principal_id).map_err(err)?;
    Ok(ok(json!({ "passkeys": passkeys })))
}

async fn passkey_delete(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult {
    let context = resolve_auth(&service, &headers)?;
    service
        .passkey_delete(context.principal_id, &id)
        .map_err(err)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct PasskeyLoginBeginBody {
    #[serde(default)]
    identifier: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
}

async fn passkey_login_begin(State(service): State<AuthService>, body: Bytes) -> ApiResult {
    let body: PasskeyLoginBeginBody = if body.is_empty() {
        PasskeyLoginBeginBody {
            identifier: None,
            tenant: None,
            tenant_id: None,
        }
    } else {
        serde_json::from_slice(&body).map_err(|_| err(AppError::validation("invalid JSON body")))?
    };
    let tenant = body.tenant.or(body.tenant_id);
    let options = service
        .passkey_login_begin(body.identifier.as_deref(), tenant.as_deref())
        .map_err(err)?;
    Ok(ok(serde_json::to_value(options).unwrap_or(Value::Null)))
}

#[derive(Debug, Deserialize)]
struct PasskeyLoginFinishBody {
    challenge: String,
    credential_id: String,
    authenticator_data: String,
    client_data_json: String,
    signature: String,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    tenant_id: Option<String>,
}

async fn passkey_login_finish(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<PasskeyLoginFinishBody>,
) -> ApiResult {
    let tenant = body.tenant.or(body.tenant_id);
    let meta = request_meta(&headers, None, None, None);
    let outcome = service
        .passkey_login_finish(
            tenant.as_deref(),
            &body.challenge,
            &body.credential_id,
            &body.authenticator_data,
            &body.client_data_json,
            &body.signature,
            &meta,
        )
        .map_err(err)?;
    let (value, cookie) = login_body(outcome);
    Ok(with_cookie(ok(value), cookie))
}

// Re-export helpers occasionally used by unit tests.
#[allow(dead_code)]
pub(crate) fn parse_header_uuid(headers: &HeaderMap, name: &str) -> Option<Uuid> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

#[derive(Debug, Deserialize)]
struct FlowStartBody {
    flow_type: String,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    tenant: Option<String>,
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    redirect_uri: Option<String>,
}

async fn flow_start(
    State(service): State<AuthService>,
    Json(body): Json<FlowStartBody>,
) -> ApiResult {
    let tenant_raw = body.tenant.or(body.tenant_id);
    let tenant = service.resolve_tenant(tenant_raw.as_deref()).map_err(err)?;
    let value = service
        .auth_flow_start(
            tenant,
            &body.flow_type,
            body.client_id.as_deref(),
            body.redirect_uri.as_deref(),
        )
        .map_err(err)?;
    Ok(ok(value))
}

async fn flow_get(State(service): State<AuthService>, Path(id): Path<String>) -> ApiResult {
    let value = service.auth_flow_get(&id).map_err(err)?;
    Ok(ok(value))
}

#[derive(Debug, Deserialize)]
struct FlowResumeBody {
    action: String,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    payload: Value,
}

async fn flow_resume(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<FlowResumeBody>,
) -> ApiResult {
    let meta = request_meta(&headers, None, None, None);
    let payload = if !body.data.is_null() {
        body.data
    } else if !body.payload.is_null() {
        body.payload
    } else {
        json!({})
    };
    let value = service
        .auth_flow_resume(&id, &body.action, &payload, &meta)
        .map_err(err)?;
    Ok(ok(value))
}
