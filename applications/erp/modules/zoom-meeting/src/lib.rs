#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch};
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

static MEETINGS: CrudSpec = CrudSpec {
    path: "/api/v1/zoom-meetings",
    table: "zoom_meetings",
    permission_base: "zoom-meetings",
    resource_type: "zoom-meeting.meeting",
    fields: &[
        f("title", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("start_time", OptTimestamp),
        f("duration", OptInt),
        f("host_id", OptInt),
        f("status", OptText { max: 20 }),
        f("join_url", OptText { max: 1000 }),
        f("start_url", OptText { max: 1000 }),
        f("meeting_id", OptText { max: 255 }),
        f("meeting_password", OptText { max: 255 }),
        f("participants", OptJson),
        f("host_video", OptBool),
        f("participant_video", OptBool),
        f("recording", OptBool),
        f("waiting_room", OptBool),
    ],
    filterable: &["host_id", "status"],
    sortable: &["title", "start_time", "created_at", "id"],
    searchable: &["title", "description", "meeting_id"],
    default_sort: "created_at",
    auto_code: None,
};

async fn update_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/zoom-meetings";
    require(&state, &actor, "update-zoom-meeting-status")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = body
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if status.is_empty() {
        return Err(problem_response(
            &AppError::validation("status is required"),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE zoom_meetings SET status = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING id",
                )
                .bind(&status)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if updated.is_none() {
                    return Err(AppError::not_found("zoom meeting"));
                }
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM zoom_meetings WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "zoom-meeting.meeting.status.updated",
                    "zoom-meeting.meeting",
                    &id.to_string(),
                    &json!({"id": id, "status": status}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn get_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/zoom-meeting/settings";
    require(&state, &actor, "manage-zoom-meeting-settings")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT key, value FROM settings \
                     WHERE created_by = $1 AND key LIKE 'zoom%' ORDER BY key) t",
                )
                .bind(actor.company_id)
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

async fn store_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/zoom-meeting/settings";
    require(&state, &actor, "edit-zoom-meeting-settings")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let settings = body
        .get("settings")
        .and_then(Value::as_object)
        .cloned()
        .or_else(|| body.as_object().cloned())
        .ok_or_else(|| {
            problem_response(
                &AppError::validation("settings object is required"),
                Some(err_uri),
            )
        })?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                for (key, value) in settings {
                    let value_text = match value {
                        Value::String(s) => s,
                        other => other.to_string(),
                    };
                    let existing: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM settings WHERE key = $1 AND created_by = $2 LIMIT 1",
                    )
                    .bind(&key)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if let Some(id) = existing {
                        sqlx::query(
                            "UPDATE settings SET value = $1, updated_at = now() WHERE id = $2",
                        )
                        .bind(&value_text)
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    } else {
                        sqlx::query(
                            "INSERT INTO settings (key, value, is_public, created_by, created_at, updated_at) \
                             VALUES ($1, $2, false, $3, now(), now())",
                        )
                        .bind(&key)
                        .bind(&value_text)
                        .bind(actor.company_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    }
                }
                emit(
                    tx,
                    &actor,
                    "zoom-meeting.settings.updated",
                    "zoom-meeting.settings",
                    &actor.company_id.to_string(),
                    &json!({"updated": true}),
                )
                .await?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT key, value FROM settings \
                     WHERE created_by = $1 AND key LIKE 'zoom%' ORDER BY key) t",
                )
                .bind(actor.company_id)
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

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&MEETINGS))
        .route(
            "/api/v1/zoom-meetings/{id}/status",
            patch(update_status),
        )
        .route(
            "/api/v1/zoom-meeting/settings",
            get(get_settings).post(store_settings),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
