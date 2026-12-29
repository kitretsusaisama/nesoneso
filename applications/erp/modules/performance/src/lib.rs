#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::json;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static INDICATOR_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/performance/indicator-categories",
    table: "performance_indicator_categories",
    permission_base: "performance-indicator-categories",
    resource_type: "performance.indicator-category",
    fields: &[
        f("name", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["status"],
    sortable: &["name", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static INDICATORS: CrudSpec = CrudSpec {
    path: "/api/v1/performance/indicators",
    table: "performance_indicators",
    permission_base: "performance-indicators",
    resource_type: "performance.indicator",
    fields: &[
        f("category_id", OptInt),
        f("name", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("measurement_unit", OptText { max: 100 }),
        f("target_value", OptText { max: 50 }),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["category_id", "status"],
    sortable: &["name", "created_at", "id"],
    searchable: &["name", "description"],
    default_sort: "created_at",
    auto_code: None,
};

static GOAL_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/performance/goal-types",
    table: "performance_goal_types",
    permission_base: "goal-types",
    resource_type: "performance.goal-type",
    fields: &[
        f("name", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["status"],
    sortable: &["name", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static EMPLOYEE_GOALS: CrudSpec = CrudSpec {
    path: "/api/v1/performance/employee-goals",
    table: "performance_employee_goals",
    permission_base: "employee-goals",
    resource_type: "performance.employee-goal",
    fields: &[
        f("employee_id", OptInt),
        f("goal_type_id", OptInt),
        f("title", Text { max: 255 }),
        f("description", Text { max: 100000 }),
        f("start_date", Date),
        f("end_date", Date),
        f("target", Text { max: 50 }),
        f("progress", OptFloat),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["employee_id", "goal_type_id", "status"],
    sortable: &["title", "start_date", "end_date", "created_at", "id"],
    searchable: &["title", "description"],
    default_sort: "created_at",
    auto_code: None,
};

static REVIEW_CYCLES: CrudSpec = CrudSpec {
    path: "/api/v1/performance/review-cycles",
    table: "performance_review_cycles",
    permission_base: "review-cycles",
    resource_type: "performance.review-cycle",
    fields: &[
        f("name", Text { max: 255 }),
        f("frequency", Text { max: 20 }),
        f("description", OptText { max: 100000 }),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["frequency", "status"],
    sortable: &["name", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static EMPLOYEE_REVIEWS: CrudSpec = CrudSpec {
    path: "/api/v1/performance/employee-reviews",
    table: "performance_employee_reviews",
    permission_base: "employee-reviews",
    resource_type: "performance.employee-review",
    fields: &[
        f("user_id", OptInt),
        f("reviewer_id", OptInt),
        f("review_cycle_id", OptInt),
        f("review_date", Date),
        f("status", OptText { max: 20 }),
        f("pros", OptText { max: 100000 }),
        f("cons", OptText { max: 100000 }),
        f("rating", OptText { max: 10 }),
        f("completion_date", OptDate),
    ],
    filterable: &["user_id", "reviewer_id", "review_cycle_id", "status"],
    sortable: &["review_date", "created_at", "id"],
    searchable: &["pros", "cons"],
    default_sort: "created_at",
    auto_code: None,
};

async fn conduct_review(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<serde_json::Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/performance/employee-reviews";
    require(&state, &actor, "conduct-employee-reviews")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pros = body.get("pros").and_then(|v| v.as_str()).map(str::to_string);
    let cons = body.get("cons").and_then(|v| v.as_str()).map(str::to_string);
    let rating = body.get("rating").and_then(|v| v.as_str()).map(str::to_string);
    let status = body
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("completed")
        .to_string();
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE performance_employee_reviews SET status = $1, pros = COALESCE($2, pros), \
                     cons = COALESCE($3, cons), rating = COALESCE($4, rating), \
                     completion_date = CASE WHEN $1 = 'completed' THEN CURRENT_DATE ELSE completion_date END, \
                     updated_at = now() WHERE id = $5 AND created_by = $6 RETURNING id",
                )
                .bind(&status)
                .bind(&pros)
                .bind(&cons)
                .bind(&rating)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if updated.is_none() {
                    return Err(AppError::not_found("employee review"));
                }
                let row: serde_json::Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM performance_employee_reviews \
                     WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "performance.employee-review.conducted",
                    "performance.employee-review",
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

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&INDICATOR_CATEGORIES))
        .merge(crud_routes(&INDICATORS))
        .merge(crud_routes(&GOAL_TYPES))
        .merge(crud_routes(&EMPLOYEE_GOALS))
        .merge(crud_routes(&REVIEW_CYCLES))
        .merge(crud_routes(&EMPLOYEE_REVIEWS))
        .route(
            "/api/v1/performance/employee-reviews/{id}/conduct",
            post(conduct_review),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
