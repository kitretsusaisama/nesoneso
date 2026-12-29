#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use eghil_http::Envelope;
use serde_json::json;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{
    emit, pg, require, routes as crud_routes, CrudSpec, Field, FieldKind,
};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/goal/categories",
    table: "goal_categories",
    permission_base: "categories",
    resource_type: "goal.category",
    fields: &[
        f("category_name", Text { max: 100 }),
        f("category_code", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("is_active", Bool),
    ],
    filterable: &["is_active"],
    sortable: &["category_name", "category_code", "created_at", "id"],
    searchable: &["category_name", "category_code"],
    default_sort: "created_at",
    auto_code: None,
};

static GOALS: CrudSpec = CrudSpec {
    path: "/api/v1/goal/goals",
    table: "goals",
    permission_base: "goals",
    resource_type: "goal.goal",
    fields: &[
        f("goal_name", Text { max: 255 }),
        f("goal_description", OptText { max: 100000 }),
        f("category_id", Int),
        f("goal_type", Text { max: 50 }),
        f("target_amount", Float),
        f("current_amount", OptFloat),
        f("start_date", Date),
        f("target_date", Date),
        f("priority", Text { max: 20 }),
        f("status", Text { max: 20 }),
        f("account_id", OptInt),
    ],
    filterable: &["category_id", "goal_type", "priority", "status"],
    sortable: &["goal_name", "target_amount", "start_date", "target_date", "created_at", "id"],
    searchable: &["goal_name", "goal_description"],
    default_sort: "created_at",
    auto_code: None,
};

static MILESTONES: CrudSpec = CrudSpec {
    path: "/api/v1/goal/milestones",
    table: "goal_milestones",
    permission_base: "goal-milestones",
    resource_type: "goal.milestone",
    fields: &[
        f("goal_id", Int),
        f("milestone_name", Text { max: 255 }),
        f("milestone_description", OptText { max: 100000 }),
        f("target_amount", Float),
        f("target_date", Date),
        f("status", Text { max: 20 }),
        f("achieved_amount", OptFloat),
        f("achieved_date", OptDate),
    ],
    filterable: &["goal_id", "status"],
    sortable: &["milestone_name", "target_date", "created_at", "id"],
    searchable: &["milestone_name", "milestone_description"],
    default_sort: "created_at",
    auto_code: None,
};

static CONTRIBUTIONS: CrudSpec = CrudSpec {
    path: "/api/v1/goal/contributions",
    table: "goal_contributions",
    permission_base: "goal-contributions",
    resource_type: "goal.contribution",
    fields: &[
        f("goal_id", Int),
        f("contribution_date", Date),
        f("contribution_amount", Float),
        f("contribution_type", Text { max: 50 }),
        f("reference_type", OptText { max: 50 }),
        f("reference_id", OptInt),
        f("notes", OptText { max: 1000 }),
    ],
    filterable: &["goal_id", "contribution_type"],
    sortable: &["contribution_date", "contribution_amount", "created_at", "id"],
    searchable: &["contribution_type", "notes"],
    default_sort: "created_at",
    auto_code: None,
};

static TRACKING: CrudSpec = CrudSpec {
    path: "/api/v1/goal/tracking",
    table: "goal_tracking",
    permission_base: "goal-tracking",
    resource_type: "goal.tracking",
    fields: &[
        f("goal_id", Int),
        f("tracking_date", Date),
        f("previous_amount", Float),
        f("contribution_amount", Float),
        f("current_amount", Float),
        f("progress_percentage", Float),
        f("days_remaining", Int),
        f("projected_completion_date", OptDate),
        f("on_track_status", Text { max: 20 }),
    ],
    filterable: &["goal_id", "on_track_status"],
    sortable: &["tracking_date", "progress_percentage", "created_at", "id"],
    searchable: &["on_track_status"],
    default_sort: "created_at",
    auto_code: None,
};

async fn active_goal(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/goal/goals";
    require(&state, &actor, "active-goals").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE goals SET status = 'active', updated_at = now() \
                     WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if updated.is_none() {
                    return Err(eghil_framework::AppError::not_found("goal"));
                }
                let row: serde_json::Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM goals WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "goal.goal.activated",
                    "goal.goal",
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
        .merge(crud_routes(&CATEGORIES))
        .merge(crud_routes(&GOALS))
        .merge(crud_routes(&MILESTONES))
        .merge(crud_routes(&CONTRIBUTIONS))
        .merge(crud_routes(&TRACKING))
        .route("/api/v1/goal/goals/{id}/active", post(active_goal))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
