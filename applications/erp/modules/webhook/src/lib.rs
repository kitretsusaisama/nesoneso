#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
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

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&WEBHOOKS))
        .route("/api/v1/webhook/modules", axum::routing::get(list_modules))
        .route("/api/v1/webhook/settings/toggle/{id}", post(toggle))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
