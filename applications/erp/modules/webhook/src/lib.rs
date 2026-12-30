#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, post, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static WEBHOOKS: CrudSpec = CrudSpec {
    path: "/api/v1/webhook/settings",
    table: "webhooks",
    permission_base: "webhooks",
    resource_type: "webhook.subscription",
    fields: &[
        f("method", Text { max: 10 }),
        f("action", Int),
        f("url", Text { max: 2048 }),
        f("is_active", OptBool),
    ],
    filterable: &["method", "action", "is_active"],
    sortable: &["url", "method", "created_at", "id"],
    searchable: &["url", "method"],
    default_sort: "created_at",
    auto_code: None,
};

async fn list_modules(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/webhook/modules";
    require(&state, &actor, "manage-webhooks")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT * FROM webhook_modules \
                     WHERE \"type\" = 'company' ORDER BY module, submodule) t",
                )
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn toggle(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/webhook/settings";
    let snap = require(&state, &actor, "edit-webhooks")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let _ = snap;
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE webhooks SET is_active = NOT is_active, updated_at = now() \
                     WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if updated.is_none() {
                    return Err(AppError::not_found("webhook"));
                }
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM webhooks WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "webhook.subscription.toggled",
                    "webhook.subscription",
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn webhook_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/webhook/settings/store";
    require(&state, &actor, "create-webhooks").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let method = body.get("method").and_then(Value::as_str).unwrap_or("").trim().to_uppercase();
    if method != "GET" && method != "POST" {
        return Err(problem_response(&AppError::validation("method must be GET or POST"), Some(err_uri)));
    }
    let action = body.get("action").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .ok_or_else(|| problem_response(&AppError::validation("action is required"), Some(err_uri)))?;
    let url = body.get("url").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if url.is_empty() {
        return Err(problem_response(&AppError::validation("url is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Value = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM webhook_modules WHERE id = $1")
                .bind(action).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() {
                return Err(AppError::validation("action does not exist"));
            }
            let row: Value = sqlx::query_scalar(
                "INSERT INTO webhooks (method, action, url, is_active, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1, $2, $3, true, $4, $5, now(), now()) RETURNING row_to_json(webhooks)",
            )
            .bind(&method).bind(action).bind(&url).bind(actor.user.id).bind(actor.company_id)
            .fetch_one(&mut **tx).await.map_err(pg)?;
            let id = row.get("id").and_then(Value::as_i64).unwrap_or_default();
            emit(tx, &actor, "webhook.subscription.created", "webhook.subscription", &id.to_string(), &json!({"id": id})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn webhook_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/webhook/settings/update/{id}";
    require(&state, &actor, "edit-webhooks").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let method = body.get("method").and_then(Value::as_str).map(|s| s.trim().to_uppercase());
    if let Some(method) = &method {
        if method != "GET" && method != "POST" {
            return Err(problem_response(&AppError::validation("method must be GET or POST"), Some(err_uri)));
        }
    }
    let action = body.get("action").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
    let url = body.get("url").and_then(Value::as_str).map(str::to_string);
    let is_active = body.get("is_active").and_then(Value::as_bool);
    let actor = actor.clone();
    let row: Option<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar(
                "UPDATE webhooks SET method = COALESCE($1, method), action = COALESCE($2, action), \
                 url = COALESCE($3, url), is_active = COALESCE($4, is_active), updated_at = now() \
                 WHERE id = $5 AND created_by = $6 RETURNING row_to_json(webhooks)",
            )
            .bind(method).bind(action).bind(url).bind(is_active).bind(id).bind(actor.company_id)
            .fetch_optional(&mut **tx).await.map_err(pg)?;
            if row.is_some() {
                emit(tx, &actor, "webhook.subscription.updated", "webhook.subscription", &id.to_string(), &json!({"id": id})).await?;
            }
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("webhook"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn webhook_destroy(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/webhook/settings/destroy/{id}";
    require(&state, &actor, "delete-webhooks").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let deleted: Option<i64> = sqlx::query_scalar(
                "DELETE FROM webhooks WHERE id = $1 AND created_by = $2 RETURNING id",
            )
            .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if deleted.is_some() {
                emit(tx, &actor, "webhook.subscription.deleted", "webhook.subscription", &id.to_string(), &json!({"id": id})).await?;
            }
            Ok(deleted)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("webhook"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"success": true})))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&WEBHOOKS))
        .route("/api/v1/webhook/modules", axum::routing::get(list_modules))
        .route("/api/v1/webhook/settings/toggle/{id}", post(toggle))
        .route("/api/v1/webhook/settings/store", post(webhook_store))
        .route("/api/v1/webhook/settings/update/{id}", put(webhook_update))
        .route("/api/v1/webhook/settings/destroy/{id}", delete(webhook_destroy))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
