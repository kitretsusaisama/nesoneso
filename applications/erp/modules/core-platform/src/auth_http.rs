use axum::extract::{Request, State};
use axum::http::{header, HeaderMap};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{
    actor_from_bearer, authenticate, issue_api_token, load_access_snapshot, revoke_token,
    AuthenticatedActor,
};
use crate::error::problem_response;
use crate::state::ErpState;

#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub email: String,
    pub password: String,
}

pub fn public_routes() -> Router<ErpState> {
    Router::new().route("/api/v1/auth/login", post(login))
}

pub fn protected_routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(me))
}

pub fn auth_router(state: ErpState) -> axum::Router {
    let protected = protected_routes().route_layer(axum::middleware::from_fn_with_state(
        state.clone(),
        require_auth,
    ));
    Router::new()
        .merge(public_routes())
        .merge(protected)
        .with_state(state)
}

fn bearer_token(req: &Request) -> Option<&str> {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

pub async fn require_auth(State(state): State<ErpState>, mut req: Request, next: Next) -> Response {
    let Some(token) = bearer_token(&req).map(str::to_string) else {
        return problem_response(
            &AppError::unauthorized("authentication required"),
            Some(req.uri().path()),
        );
    };
    let actor = match actor_from_bearer(state.pool.raw(), &token).await {
        Ok(actor) => actor,
        Err(err) => return problem_response(&err, Some(req.uri().path())),
    };
    if let Err(err) = load_access_snapshot(state.pool.raw(), &actor, &state.policy).await {
        return problem_response(&err, Some(req.uri().path()));
    }
    req.extensions_mut().insert(actor);
    next.run(req).await
}

async fn login(
    State(state): State<ErpState>,
    Json(input): Json<LoginInput>,
) -> Result<Json<Value>, Response> {
    if input.email.trim().is_empty() || input.password.is_empty() {
        return Err(problem_response(
            &AppError::validation("email and password are required"),
            Some("/api/v1/auth/login"),
        ));
    }
    let actor = authenticate(state.pool.raw(), &input.email, &input.password)
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/auth/login")))?;
    let issued = issue_api_token(state.pool.raw(), &actor)
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/auth/login")))?;
    Ok(Json(json!({
        "ok": true,
        "data": {
            "token": issued.plaintext,
            "token_type": "Bearer",
            "expires_at": issued.expires_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
            "tenant_id": actor.tenant_id.to_string(),
            "user": actor.user
        }
    })))
}

async fn logout(
    State(state): State<ErpState>,
    Extension(_actor): Extension<AuthenticatedActor>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if let Some(token) = token {
        revoke_token(state.pool.raw(), token)
            .await
            .map_err(|err| problem_response(&err, Some("/api/v1/auth/logout")))?;
    }
    Ok(Json(json!(Envelope::ok(json!({"logged_out": true})))))
}

async fn me(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Json<Value>, Response> {
    let snapshot = load_access_snapshot(state.pool.raw(), &actor, &state.policy)
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/auth/me")))?;
    Ok(Json(json!(Envelope::ok(json!({
        "user": actor.user,
        "tenant_id": actor.tenant_id.to_string(),
        "company_id": actor.company_id,
        "capabilities": snapshot.capabilities
    })))))
}
