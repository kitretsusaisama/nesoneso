#![allow(clippy::result_large_err)]

use std::collections::HashMap;

use axum::extract::{Extension, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{pg, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static TIMESHEETS: CrudSpec = CrudSpec {
    path: "/api/v1/timesheet",
    table: "timesheets",
    permission_base: "timesheet",
    resource_type: "timesheet.entry",
    fields: &[
        f("user_id", Int),
        f("date", Date),
        f("hours", Int),
        f("minutes", Int),
        f("type", Text { max: 20 }),
        f("project_id", OptInt),
        f("task_id", OptInt),
        f("notes", OptText { max: 100000 }),
    ],
    filterable: &["user_id", "type", "project_id", "task_id", "date"],
    sortable: &["date", "hours", "created_at", "id"],
    searchable: &["type", "notes"],
    default_sort: "date",
    auto_code: None,
};


fn attendance_minutes(total_hours: f64) -> i64 {
    let hours = total_hours.floor() as i64;
    let minutes = ((total_hours - hours as f64) * 60.0 / 15.0).round() as i64 * 15;
    hours * 60 + minutes
}

async fn attendance_hours(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/timesheet/attendance-hours";
    let Some(user_id) = params.get("user_id").and_then(|v| v.parse::<i64>().ok()) else {
        return Err(problem_response(
            &AppError::validation("User ID and date are required"),
            Some(err_uri),
        ));
    };
    let Some(date) = params.get("date").filter(|v| !v.trim().is_empty()).cloned() else {
        return Err(problem_response(
            &AppError::validation("User ID and date are required"),
            Some(err_uri),
        ));
    };
    let exclude_id = params.get("exclude_id").and_then(|v| v.parse::<i64>().ok());
    let actor = actor.clone();
    let data: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total_hour: Option<f64> = sqlx::query_scalar(
                    "SELECT total_hour::float8 FROM attendances WHERE employee_id = $1 AND date = $2::date AND created_by = $3 LIMIT 1",
                )
                .bind(user_id)
                .bind(&date)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let total_minutes = total_hour.map(attendance_minutes).unwrap_or(0);
                let used_minutes: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(COALESCE(hours, 0) * 60 + COALESCE(minutes, 0)), 0)::bigint                      FROM timesheets WHERE user_id = $1 AND date = $2::date AND created_by = $3                      AND ($4::bigint IS NULL OR id <> $4)",
                )
                .bind(user_id)
                .bind(&date)
                .bind(actor.company_id)
                .bind(exclude_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let remaining_minutes = (total_minutes - used_minutes).max(0);
                let total_h = total_minutes / 60;
                let total_m = total_minutes % 60;
                let remaining_h = remaining_minutes / 60;
                let remaining_m = remaining_minutes % 60;
                Ok(json!({
                    "total_hours": total_h,
                    "total_minutes": total_m,
                    "remaining_hours": remaining_h,
                    "remaining_minutes": remaining_m,
                    "used_hours": total_h - remaining_h,
                    "used_minutes": total_m - remaining_m,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&TIMESHEETS))
        .route("/api/v1/timesheet/attendance-hours", get(attendance_hours))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
