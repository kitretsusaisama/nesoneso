#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Postgres, QueryBuilder};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, routes as crud_routes, snapshot, CrudSpec, Field, FieldKind};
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


fn alloc_uri() -> &'static str {
    "/api/v1/budget-planner/budget-allocations"
}

fn alloc_scope(state: &ErpState, actor: &AuthenticatedActor) -> Result<bool, AppError> {
    let snap = snapshot(&state.policy, actor)?;
    if !(snap.has_capability("manage-budget-allocations")
        || snap.has_capability("manage-any-budget-allocations")
        || snap.has_capability("manage-own-budget-allocations"))
    {
        return Err(AppError::denied("missing capability manage-budget-allocations"));
    }
    Ok(!snap.has_capability("manage-any-budget-allocations")
        && snap.has_capability("manage-own-budget-allocations"))
}

fn parse_alloc_query(raw: Option<&str>) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for pair in raw.unwrap_or("").split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(k.to_string(), v.replace("%20", " "));
    }
    map
}

async fn sync_budget_total(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    budget_id: i64,
    company_id: i64,
) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE budgets SET total_budget_amount = COALESCE((SELECT SUM(allocated_amount) FROM budget_allocations WHERE budget_id = $1 AND created_by = $2), 0), \
         status = CASE WHEN status = 'draft' AND EXISTS (SELECT 1 FROM budget_allocations WHERE budget_id = $1 AND created_by = $2) THEN 'approved' ELSE status END, \
         updated_at = now() WHERE id = $1 AND created_by = $2",
    )
    .bind(budget_id)
    .bind(company_id)
    .execute(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(())
}

async fn list_allocations(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let uri = alloc_uri();
    let own = alloc_scope(&state, &actor).map_err(|e| problem_response(&e, Some(uri)))?;
    let params = parse_alloc_query(raw.as_deref());
    let page: i64 = params.get("page").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
    let per_page: i64 = params.get("per_page").and_then(|v| v.parse().ok()).unwrap_or(10).clamp(1, 200);
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM budget_allocations WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if own {
                    cq.push(" AND creator_id = ").push_bind(actor.user.id);
                }
                for key in ["budget_id", "account_id"] {
                    if let Some(v) = params.get(key).and_then(|v| v.parse::<i64>().ok()) {
                        cq.push(" AND ").push(key).push(" = ").push_bind(v);
                    }
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new("SELECT to_jsonb(a) FROM budget_allocations a WHERE a.created_by = ");
                qb.push_bind(actor.company_id);
                if own {
                    qb.push(" AND a.creator_id = ").push_bind(actor.user.id);
                }
                for key in ["budget_id", "account_id"] {
                    if let Some(v) = params.get(key).and_then(|v| v.parse::<i64>().ok()) {
                        qb.push(" AND a.").push(key).push(" = ").push_bind(v);
                    }
                }
                qb.push(" ORDER BY a.created_at DESC, a.id DESC LIMIT ").push_bind(per_page).push(" OFFSET ").push_bind((page - 1) * per_page);
                let rows: Vec<Value> = qb.build_query_scalar().fetch_all(&mut **tx).await.map_err(pg)?;
                Ok((rows, total))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(uri)))?;
    let p = HttpPage::new(rows, page as u64, per_page as u64, Some(total as u64));
    let meta = p.meta();
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn show_allocation(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = alloc_uri();
    let _ = alloc_scope(&state, &actor).map_err(|e| problem_response(&e, Some(uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT to_jsonb(a) FROM budget_allocations a WHERE a.id = $1 AND a.created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("budget allocation"), Some(uri))),
    }
}

#[derive(Deserialize)]
struct AllocationInput {
    budget_id: i64,
    account_id: i64,
    allocated_amount: f64,
}

async fn create_allocation(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<AllocationInput>,
) -> Result<Response, Response> {
    let uri = alloc_uri();
    require(&state, &actor, "create-budget-allocations").map_err(|e| problem_response(&e, Some(uri)))?;
    if input.allocated_amount < 0.0 {
        return Err(problem_response(&AppError::validation("allocated_amount must be zero or greater"), Some(uri)));
    }
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let budget_exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM budgets WHERE id = $1 AND created_by = $2)")
                    .bind(input.budget_id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                if !budget_exists {
                    return Err(AppError::not_found("budget"));
                }
                let row: Value = sqlx::query_scalar(
                    "INSERT INTO budget_allocations (budget_id, account_id, allocated_amount, spent_amount, remaining_amount, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,0,$3,$4,$5,now(),now()) RETURNING to_jsonb(budget_allocations)",
                )
                .bind(input.budget_id)
                .bind(input.account_id)
                .bind(input.allocated_amount)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                sync_budget_total(tx, input.budget_id, actor.company_id).await?;
                let id = row.get("id").and_then(Value::as_i64).unwrap_or_default();
                emit(tx, &actor, "budget-planner.allocation.created", "budget-planner.allocation", &id.to_string(), &json!({"budget_id": input.budget_id, "allocated_amount": input.allocated_amount})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_allocation(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<AllocationInput>,
) -> Result<Response, Response> {
    let uri = alloc_uri();
    require(&state, &actor, "edit-budget-allocations").map_err(|e| problem_response(&e, Some(uri)))?;
    if input.allocated_amount < 0.0 {
        return Err(problem_response(&AppError::validation("allocated_amount must be zero or greater"), Some(uri)));
    }
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing: Option<(i64, f64)> = sqlx::query_as(
                    "SELECT budget_id, spent_amount::float8 FROM budget_allocations WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((old_budget_id, spent)) = existing else {
                    return Err(AppError::not_found("budget allocation"));
                };
                let remaining = input.allocated_amount - spent;
                let row: Value = sqlx::query_scalar(
                    "UPDATE budget_allocations SET budget_id = $1, account_id = $2, allocated_amount = $3, remaining_amount = $4, updated_at = now() \
                     WHERE id = $5 AND created_by = $6 RETURNING to_jsonb(budget_allocations)",
                )
                .bind(input.budget_id)
                .bind(input.account_id)
                .bind(input.allocated_amount)
                .bind(remaining)
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                sync_budget_total(tx, input.budget_id, actor.company_id).await?;
                if old_budget_id != input.budget_id {
                    sync_budget_total(tx, old_budget_id, actor.company_id).await?;
                }
                emit(tx, &actor, "budget-planner.allocation.updated", "budget-planner.allocation", &id.to_string(), &json!({"budget_id": input.budget_id, "allocated_amount": input.allocated_amount})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_allocation(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = alloc_uri();
    require(&state, &actor, "delete-budget-allocations").map_err(|e| problem_response(&e, Some(uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let budget_id: Option<i64> = sqlx::query_scalar(
                    "SELECT budget_id FROM budget_allocations WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(budget_id) = budget_id else {
                    return Err(AppError::not_found("budget allocation"));
                };
                sqlx::query("DELETE FROM budget_allocations WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                sync_budget_total(tx, budget_id, actor.company_id).await?;
                emit(tx, &actor, "budget-planner.allocation.deleted", "budget-planner.allocation", &id.to_string(), &json!({"budget_id": budget_id})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&PERIODS))
        .merge(crud_routes(&BUDGETS))
        .merge(crud_routes(&MONITORINGS))
        .route("/api/v1/budget-planner/budget-allocations", get(list_allocations).post(create_allocation))
        .route(
            "/api/v1/budget-planner/budget-allocations/{id}",
            get(show_allocation).put(update_allocation).delete(delete_allocation),
        )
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
