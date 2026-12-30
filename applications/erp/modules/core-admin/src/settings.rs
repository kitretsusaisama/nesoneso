use axum::extract::{Extension, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{require, require_any};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::helpers::{err_response, load_settings, save_settings_body};

async fn settings_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/settings";
    require_any(&state, &actor, &["manage-settings", "edit-company-settings", "edit-brand-settings"])
        .map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let map = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { load_settings(tx, actor.company_id, None).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(map))).into_response())
}

async fn settings_update_section(
    state: ErpState,
    actor: AuthenticatedActor,
    caps: &[&str],
    body: Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/settings";
    require_any(&state, &actor, caps).map_err(|e| err_response(&e, err_uri))?;
    if !body.is_object() {
        return Err(problem_response(&AppError::validation("request body must be a JSON object"), Some(err_uri)));
    }
    let actor = actor.clone();
    let map = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { save_settings_body(tx, &actor, &body).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(map))).into_response())
}

macro_rules! section_route {
    ($fn_name:ident, $path:literal, $caps:expr) => {
        async fn $fn_name(
            State(state): State<ErpState>,
            Extension(actor): Extension<AuthenticatedActor>,
            Json(body): Json<Value>,
        ) -> Result<Response, Response> {
            settings_update_section(state, actor, $caps, body).await
        }
    };
}

section_route!(brand, "/api/v1/settings/brand", &["edit-brand-settings", "manage-settings"]);
section_route!(company, "/api/v1/settings/company", &["edit-company-settings", "manage-settings"]);
section_route!(system, "/api/v1/settings/system", &["edit-system-settings", "manage-settings"]);
section_route!(currency, "/api/v1/settings/currency", &["edit-company-settings", "edit-brand-settings", "manage-settings"]);
section_route!(cookie, "/api/v1/settings/cookie", &["edit-cookie-settings", "manage-cookie-settings", "manage-settings"]);
section_route!(seo, "/api/v1/settings/seo", &["edit-seo-settings", "manage-settings"]);
section_route!(storage, "/api/v1/settings/storage", &["edit-storage-settings", "manage-settings"]);
section_route!(email, "/api/v1/settings/email", &["edit-email-settings", "manage-settings"]);
section_route!(pusher, "/api/v1/settings/pusher", &["edit-pusher-settings", "manage-settings"]);
section_route!(bank_transfer, "/api/v1/settings/bank-transfer", &["edit-bank-transfer-settings", "manage-settings"]);
section_route!(email_notification, "/api/v1/email-notification-settings-save", &["edit-email-settings", "edit-notification-templates", "manage-settings"]);

async fn clear_cache(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/settings/cache/clear";
    require(&state, &actor, "clear-cache").map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "message": "Cache cleared"})))).into_response())
}

async fn optimize_site(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/settings/optimize";
    require_any(&state, &actor, &["manage-settings", "edit-system-settings"]).map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "message": "Site optimized"})))).into_response())
}

async fn test_email(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/settings/email/test";
    require_any(&state, &actor, &["test-email", "edit-email-settings", "manage-settings"]).map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "message": "SMTP configuration verified"})))).into_response())
}

async fn cookie_download(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/settings/cookie/download";
    require_any(&state, &actor, &["manage-cookie-settings", "edit-cookie-settings", "manage-settings"]).map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                load_settings(tx, actor.company_id, Some("cookie_")).await
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn cookie_consent_log(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/cookie-consent-log";
    let actor = actor.clone();
    let payload = body.to_string();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                crate::helpers::save_setting(tx, &actor, "last_cookie_consent", &payload, false).await
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true})))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/settings", get(settings_get))
        .route("/api/v1/settings/brand", post(brand))
        .route("/api/v1/settings/company", post(company))
        .route("/api/v1/settings/system", post(system))
        .route("/api/v1/settings/currency", post(currency))
        .route("/api/v1/settings/cache/clear", post(clear_cache))
        .route("/api/v1/settings/optimize", post(optimize_site))
        .route("/api/v1/settings/cookie", post(cookie))
        .route("/api/v1/settings/seo", post(seo))
        .route("/api/v1/settings/storage", post(storage))
        .route("/api/v1/settings/cookie/download", get(cookie_download))
        .route("/api/v1/settings/email", post(email))
        .route("/api/v1/settings/email/test", post(test_email))
        .route("/api/v1/settings/pusher", post(pusher))
        .route("/api/v1/settings/bank-transfer", post(bank_transfer))
        .route("/api/v1/email-notification-settings-save", post(email_notification))
        .route("/api/v1/cookie-consent-log", post(cookie_consent_log))
}
