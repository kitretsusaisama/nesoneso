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

static PERIODS: CrudSpec = CrudSpec {
    path: "/api/v1/budget-planner/budget-periods",
    table: "budget_periods",
    permission_base: "budget-periods",
    resource_type: "budget-planner.period",
    fields: &[
        f("period_name", Text { max: 255 }),
        f("financial_year", Text { max: 50 }),
        f("start_date", OptDate),
        f("end_date", OptDate),
        f("status", OptText { max: 20 }),
        f("approved_by", OptInt),
    ],
    filterable: &["financial_year", "status"],
    sortable: &["period_name", "financial_year", "start_date", "end_date", "created_at", "id"],
    searchable: &["period_name", "financial_year"],
    default_sort: "created_at",
    auto_code: None,
};

static BUDGETS: CrudSpec = CrudSpec {
    path: "/api/v1/budget-planner/budgets",
    table: "budgets",
    permission_base: "budgets",
    resource_type: "budget-planner.budget",
    fields: &[
        f("budget_name", Text { max: 255 }),
        f("budget_type", Text { max: 50 }),
        f("period_id", Int),
        f("total_budget_amount", Float),
        f("status", OptText { max: 20 }),
        f("approved_by", OptInt),
    ],
    filterable: &["period_id", "budget_type", "status"],
    sortable: &["budget_name", "total_budget_amount", "created_at", "id"],
    searchable: &["budget_name"],
    default_sort: "created_at",
    auto_code: None,
};

static ALLOCATIONS: CrudSpec = CrudSpec {
    path: "/api/v1/budget-planner/budget-allocations",
    table: "budget_allocations",
    permission_base: "budget-allocations",
    resource_type: "budget-planner.allocation",
    fields: &[
        f("budget_id", Int),
        f("account_id", Int),
        f("allocated_amount", Float),
        f("spent_amount", OptFloat),
        f("remaining_amount", OptFloat),
    ],
    filterable: &["budget_id", "account_id"],
    sortable: &["allocated_amount", "created_at", "id"],
    searchable: &["account_id"],
    default_sort: "created_at",
    auto_code: None,
};

static MONITORINGS: CrudSpec = CrudSpec {
    path: "/api/v1/budget-planner/budget-monitoring",
    table: "budget_monitorings",
    permission_base: "budget-monitoring",
    resource_type: "budget-planner.monitoring",
    fields: &[
        f("budget_id", Int),
        f("monitoring_date", Date),
        f("total_allocated", OptFloat),
        f("total_spent", OptFloat),
        f("total_remaining", OptFloat),
        f("variance_amount", OptFloat),
        f("variance_percentage", OptFloat),
    ],
    filterable: &["budget_id"],
    sortable: &["monitoring_date", "created_at", "id"],
    searchable: &["monitoring_date"],
    default_sort: "created_at",
    auto_code: None,
};

#[allow(clippy::too_many_arguments)]
async fn transition(
    state: ErpState,
    actor: AuthenticatedActor,
    table: &'static str,
    id: i64,
    cap: String,
    status: &'static str,
    set_approver: bool,
    resource_type: &'static str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/budget-planner";
    require(&state, &actor, &cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let sql = if set_approver {
                    format!(
                        "UPDATE {table} SET status = $1, approved_by = $2, updated_at = now() \
                         WHERE id = $3 AND created_by = $4 RETURNING id"
                    )
                } else {
                    format!(
                        "UPDATE {table} SET status = $1, updated_at = now() \
                         WHERE id = $3 AND created_by = $4 RETURNING id"
                    )
                };
                let updated: Option<i64> = sqlx::query_scalar(&sql)
                    .bind(status)
                    .bind(actor.user.id)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                if updated.is_none() {
                    return Err(AppError::not_found("budget record"));
                }
                let row: Value = sqlx::query_scalar(&format!(
                    "SELECT row_to_json(t) FROM (SELECT * FROM {table} WHERE id = $1 AND created_by = $2) t"
                ))
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    &format!("{resource_type}.{status}"),
                    resource_type,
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

macro_rules! period_action {
    ($fn_name:ident, $cap:literal, $status:literal, $approver:expr, $path:literal) => {
        async fn $fn_name(
            State(state): State<ErpState>,
            Extension(actor): Extension<AuthenticatedActor>,
            Path(id): Path<i64>,
        ) -> Result<Response, Response> {
            transition(state, actor, "budget_periods", id, $cap.to_string(), $status, $approver, "budget-planner.period").await
        }
    };
}

macro_rules! budget_action {
    ($fn_name:ident, $cap:literal, $status:literal, $approver:expr) => {
        async fn $fn_name(
            State(state): State<ErpState>,
            Extension(actor): Extension<AuthenticatedActor>,
            Path(id): Path<i64>,
        ) -> Result<Response, Response> {
            transition(state, actor, "budgets", id, $cap.to_string(), $status, $approver, "budget-planner.budget").await
        }
    };
}

period_action!(approve_period, "approve-budget-periods", "approved", true, "x");
period_action!(active_period, "active-budget-periods", "active", false, "x");
period_action!(close_period, "close-budget-periods", "closed", false, "x");
budget_action!(approve_budget, "approve-budgets", "approved", true);
budget_action!(active_budget, "active-budgets", "active", false);
budget_action!(close_budget, "close-budgets", "closed", false);

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&PERIODS))
        .merge(crud_routes(&BUDGETS))
        .merge(crud_routes(&ALLOCATIONS))
        .merge(crud_routes(&MONITORINGS))
        .route(
            "/api/v1/budget-planner/budget-periods/{id}/approve",
            post(approve_period),
        )
        .route(
            "/api/v1/budget-planner/budget-periods/{id}/active",
            post(active_period),
        )
        .route(
            "/api/v1/budget-planner/budget-periods/{id}/close",
            post(close_period),
        )
        .route(
            "/api/v1/budget-planner/budgets/{id}/approve",
            post(approve_budget),
        )
        .route(
            "/api/v1/budget-planner/budgets/{id}/active",
            post(active_budget),
        )
        .route(
            "/api/v1/budget-planner/budgets/{id}/close",
            post(close_budget),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
