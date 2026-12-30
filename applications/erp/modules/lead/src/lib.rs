#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, require_any, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static PIPELINES: CrudSpec = CrudSpec {
    path: "/api/v1/crm/pipelines",
    table: "pipelines",
    permission_base: "pipelines",
    resource_type: "crm.pipeline",
    fields: &[
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["name", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static LEAD_STAGES: CrudSpec = CrudSpec {
    path: "/api/v1/crm/lead-stages",
    table: "lead_stages",
    permission_base: "lead-stages",
    resource_type: "crm.lead_stage",
    fields: &[
        f("name", Text { max: 100000 }),
        f("order", OptInt),
        f("pipeline_id", OptInt),
    ],
    filterable: &["order", "pipeline_id"],
    sortable: &["name", "order", "pipeline_id", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static DEAL_STAGES: CrudSpec = CrudSpec {
    path: "/api/v1/crm/deal-stages",
    table: "deal_stages",
    permission_base: "deal-stages",
    resource_type: "crm.deal_stage",
    fields: &[
        f("name", Text { max: 100000 }),
        f("order", OptInt),
        f("pipeline_id", OptInt),
    ],
    filterable: &["order", "pipeline_id"],
    sortable: &["name", "order", "pipeline_id", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static LABELS: CrudSpec = CrudSpec {
    path: "/api/v1/crm/labels",
    table: "labels",
    permission_base: "labels",
    resource_type: "crm.label",
    fields: &[
        f("color", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
        f("pipeline_id", OptInt),
    ],
    filterable: &["pipeline_id"],
    sortable: &["color", "name", "pipeline_id", "created_at", "id"],
    searchable: &["color", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static SOURCES: CrudSpec = CrudSpec {
    path: "/api/v1/crm/sources",
    table: "sources",
    permission_base: "sources",
    resource_type: "crm.source",
    fields: &[
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["name", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static LEADS: CrudSpec = CrudSpec {
    path: "/api/v1/crm/leads",
    table: "leads",
    permission_base: "leads",
    resource_type: "crm.lead",
    fields: &[
        f("date", OptDate),
        f("email", Text { max: 100000 }),
        f("is_active", OptBool),
        f("is_converted", OptInt),
        f("labels", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
        f("notes", OptText { max: 100000 }),
        f("order", OptInt),
        f("phone", OptText { max: 100000 }),
        f("pipeline_id", OptInt),
        f("products", OptText { max: 100000 }),
        f("sources", OptText { max: 100000 }),
        f("stage_id", OptInt),
        f("subject", Text { max: 100000 }),
        f("user_id", OptInt),
    ],
    filterable: &["date", "is_active", "is_converted", "order", "pipeline_id", "stage_id", "user_id"],
    sortable: &["date", "email", "is_active", "is_converted", "labels", "name", "order", "phone", "pipeline_id", "products", "sources", "stage_id", "subject", "user_id", "created_at", "id"],
    searchable: &["email", "labels", "name", "notes", "phone", "products", "sources", "subject"],
    default_sort: "created_at",
    auto_code: None,
};

static LEAD_TASKS: CrudSpec = CrudSpec {
    path: "/api/v1/crm/tasks",
    table: "lead_tasks",
    permission_base: "lead-tasks",
    resource_type: "crm.lead_task",
    fields: &[
        f("date", Date),
        f("lead_id", Int),
        f("name", Text { max: 100000 }),
        f("priority", Text { max: 100000 }),
        f("status", Text { max: 100000 }),
    ],
    filterable: &["date", "lead_id", "priority", "status"],
    sortable: &["date", "lead_id", "name", "priority", "status", "created_at", "id"],
    searchable: &["name", "priority", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static LEAD_DISCUSSIONS: CrudSpec = CrudSpec {
    path: "/api/v1/crm/lead-discussions",
    table: "lead_discussions",
    permission_base: "leads",
    resource_type: "crm.lead_discussion",
    fields: &[
        f("comment", Text { max: 100000 }),
        f("lead_id", Int),
    ],
    filterable: &["lead_id"],
    sortable: &["lead_id", "created_at", "id"],
    searchable: &["comment"],
    default_sort: "created_at",
    auto_code: None,
};

static DEALS: CrudSpec = CrudSpec {
    path: "/api/v1/crm/deals",
    table: "deals",
    permission_base: "deals",
    resource_type: "crm.deal",
    fields: &[
        f("is_active", OptBool),
        f("labels", OptJson),
        f("name", Text { max: 100000 }),
        f("notes", OptText { max: 100000 }),
        f("order", OptInt),
        f("phone", OptText { max: 100000 }),
        f("pipeline_id", Int),
        f("price", OptFloat),
        f("products", OptJson),
        f("sources", OptJson),
        f("stage_id", Int),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["is_active", "order", "pipeline_id", "price", "stage_id", "status"],
    sortable: &["is_active", "name", "order", "phone", "pipeline_id", "price", "stage_id", "status", "created_at", "id"],
    searchable: &["name", "notes", "phone", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static DEAL_TASKS: CrudSpec = CrudSpec {
    path: "/api/v1/deal/tasks",
    table: "deal_tasks",
    permission_base: "deal-tasks",
    resource_type: "crm.deal_task",
    fields: &[
        f("date", Date),
        f("deal_id", Int),
        f("name", Text { max: 100000 }),
        f("priority", Text { max: 100000 }),
        f("status", Text { max: 100000 }),
    ],
    filterable: &["date", "deal_id", "priority", "status"],
    sortable: &["date", "deal_id", "name", "priority", "status", "created_at", "id"],
    searchable: &["name", "priority", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static DEAL_DISCUSSIONS: CrudSpec = CrudSpec {
    path: "/api/v1/crm/deal-discussions",
    table: "deal_discussions",
    permission_base: "deals",
    resource_type: "crm.deal_discussion",
    fields: &[
        f("comment", Text { max: 100000 }),
        f("deal_id", Int),
    ],
    filterable: &["deal_id"],
    sortable: &["deal_id", "created_at", "id"],
    searchable: &["comment"],
    default_sort: "created_at",
    auto_code: None,
};

async fn crm_dashboard(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/dashboard/crm";
    require(&state, &actor, "manage-crm-dashboard").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let leads: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leads WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let deals: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deals WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let pipelines: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pipelines WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let won: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deals WHERE created_by = $1 AND status = 'won'").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let pipeline_value: f64 = sqlx::query_scalar("SELECT COALESCE(SUM(price),0)::float8 FROM deals WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            Ok(json!({"leads": leads, "deals": deals, "pipelines": pipelines, "won_deals": won, "pipeline_value": pipeline_value}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn reorder_stages(
    state: ErpState,
    actor: AuthenticatedActor,
    table: &'static str,
    permission: &'static str,
    body: &Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pipeline_id = body.get("pipeline_id").and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation("pipeline_id is required"), Some(err_uri)))?;
    let ids: Vec<i64> = body.get("stage_ids").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .ok_or_else(|| problem_response(&AppError::validation("stage_ids is required"), Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            for (i, id) in ids.iter().enumerate() {
                sqlx::query(&format!("UPDATE {table} SET \"order\" = $1, updated_at = now() WHERE id = $2 AND pipeline_id = $3 AND created_by = $4"))
                    .bind((i + 1) as i32).bind(id).bind(pipeline_id).bind(actor.company_id)
                    .execute(&mut **tx).await.map_err(pg)?;
            }
            Ok(json!({"stage_ids": ids, "pipeline_id": pipeline_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|data| Json(json!(Envelope::ok(data))).into_response())
}

async fn lead_stage_order(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    reorder_stages(state, actor, "lead_stages", "edit-lead-stages", &body).await
}
async fn deal_stage_order(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    reorder_stages(state, actor, "deal_stages", "edit-deal-stages", &body).await
}

async fn update_lead_labels(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads";
    require(&state, &actor, "edit-leads").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let labels = match body.get("labels") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE leads SET labels = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(leads)")
                .bind(&labels).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("lead"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_deal_labels(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals";
    require(&state, &actor, "edit-deals").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let labels = body.get("labels").cloned().unwrap_or_else(|| json!([]));
    let labels = if labels.is_array() { labels } else { json!(labels.as_str().map(|s| s.split(',').collect::<Vec<_>>()).unwrap_or_default()) };
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE deals SET labels = $1::jsonb, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(deals)")
                .bind(labels.to_string()).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("deal"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn assign_join(
    state: ErpState, actor: AuthenticatedActor, parent_table: &'static str, parent_id: i64,
    join_table: &'static str, join_col: &'static str, cap: &'static str, ids: &[i64],
) -> Result<Value, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    if ids.is_empty() {
        return Err(problem_response(&AppError::validation("at least one id is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let ids = ids.to_vec();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar(&format!("SELECT id FROM {parent_table} WHERE id = $1 AND created_by = $2"))
                .bind(parent_id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() { return Err(AppError::not_found("crm record")); }
            for id in &ids {
                sqlx::query(&format!("INSERT INTO {join_table} ({join_col}, user_id) SELECT $1, $2 WHERE NOT EXISTS (SELECT 1 FROM {join_table} WHERE {join_col} = $1 AND user_id = $2)"))
                    .bind(parent_id).bind(id).execute(&mut **tx).await.map_err(pg)?;
            }
            Ok(json!({"id": parent_id, "user_ids": ids}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
}

async fn assign_lead_users(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let ids: Vec<i64> = body.get("user_ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let data = assign_join(state, actor, "leads", id, "user_leads", "lead_id", "create-lead-users", &ids).await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}
async fn assign_deal_users(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let ids: Vec<i64> = body.get("user_ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let data = assign_join(state, actor, "deals", id, "user_deals", "deal_id", "create-deal-users", &ids).await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}
async fn assign_deal_clients(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, "create-deal-clients").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let ids: Vec<i64> = body.get("client_ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    if ids.is_empty() { return Err(problem_response(&AppError::validation("client_ids is required"), Some(err_uri))); }
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            for cid in &ids {
                sqlx::query("INSERT INTO client_deals (deal_id, client_id) SELECT $1, $2 WHERE NOT EXISTS (SELECT 1 FROM client_deals WHERE deal_id = $1 AND client_id = $2)")
                    .bind(id).bind(cid).execute(&mut **tx).await.map_err(pg)?;
            }
            Ok(json!({"deal_id": id, "client_ids": ids}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}

async fn remove_join(state: ErpState, actor: AuthenticatedActor, parent_id: i64, item_id: i64, join_table: &'static str, parent_col: &'static str, cap: &'static str) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query(&format!("DELETE FROM {join_table} WHERE {parent_col} = $1 AND user_id = $2"))
                .bind(parent_id).bind(item_id).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"id": parent_id, "removed": item_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}
async fn remove_lead_user(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((pid, uid)): Path<(i64, i64)>) -> Result<Response, Response> {
    remove_join(state, actor, pid, uid, "user_leads", "lead_id", "delete-lead-users").await
}
async fn remove_deal_user(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((pid, uid)): Path<(i64, i64)>) -> Result<Response, Response> {
    remove_join(state, actor, pid, uid, "user_deals", "deal_id", "delete-deal-users").await
}
async fn remove_deal_client(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((pid, cid)): Path<(i64, i64)>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, "delete-deal-clients").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query("DELETE FROM client_deals WHERE deal_id = $1 AND client_id = $2")
                .bind(pid).bind(cid).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"deal_id": pid, "client_id": cid}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}


async fn lead_assign_products(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    assign_list_field(state, actor, "leads", id, "products", "create-lead-products", &body, "product_ids").await
}
async fn lead_assign_sources(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    assign_list_field(state, actor, "leads", id, "sources", "create-lead-sources", &body, "source_ids").await
}
async fn lead_remove_product(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((id, item)): Path<(i64, i64)>) -> Result<Response, Response> {
    remove_list_field(state, actor, "leads", id, "products", "delete-lead-products", item).await
}
async fn lead_remove_source(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((id, item)): Path<(i64, i64)>) -> Result<Response, Response> {
    remove_list_field(state, actor, "leads", id, "sources", "delete-lead-sources", item).await
}
async fn deal_assign_products(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    assign_list_field(state, actor, "deals", id, "products", "create-deal-products", &body, "product_ids").await
}
async fn deal_assign_sources(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    assign_list_field(state, actor, "deals", id, "sources", "create-deal-sources", &body, "source_ids").await
}
async fn deal_remove_product(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((id, item)): Path<(i64, i64)>) -> Result<Response, Response> {
    remove_list_field(state, actor, "deals", id, "products", "delete-deal-products", item).await
}
async fn deal_remove_source(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((id, item)): Path<(i64, i64)>) -> Result<Response, Response> {
    remove_list_field(state, actor, "deals", id, "sources", "delete-deal-sources", item).await
}

async fn assign_list_field(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, id: i64, col: &'static str,
    cap: &'static str, body: &Value, key: &str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let ids: Vec<i64> = body.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let actor = actor.clone();
    let is_lead = table == "leads";
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let existing: Option<Value> = if is_lead {
                sqlx::query_scalar(&format!("SELECT to_jsonb(COALESCE({col}, '')) FROM {table} WHERE id = $1 AND created_by = $2"))
                    .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?
            } else {
                sqlx::query_scalar(&format!("SELECT {col} FROM {table} WHERE id = $1 AND created_by = $2"))
                    .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?
            };
            let Some(existing) = existing else { return Err(AppError::not_found("crm record")); };
            let mut merged: Vec<i64> = match &existing {
                Value::String(s) => s.split(',').filter_map(|x| x.trim().parse().ok()).collect(),
                Value::Array(a) => a.iter().filter_map(Value::as_i64).collect(),
                _ => Vec::new(),
            };
            for i in ids { if !merged.contains(&i) { merged.push(i); } }
            let row: Value = if is_lead {
                let text = merged.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                sqlx::query_scalar(&format!("UPDATE {table} SET {col} = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json({table})"))
                    .bind(text).bind(id).bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?
            } else {
                sqlx::query_scalar(&format!("UPDATE {table} SET {col} = $1::jsonb, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json({table})"))
                    .bind(json!(merged).to_string()).bind(id).bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?
            };
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn remove_list_field(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, id: i64, col: &'static str,
    cap: &'static str, item: i64,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let is_lead = table == "leads";
            let row: Option<Value> = if is_lead {
                sqlx::query_scalar(&format!("UPDATE {table} SET {col} = NULLIF(array_to_string(array_remove(string_to_array({col}, ','), $1), ','), ''), updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json({table})"))
                    .bind(item.to_string()).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?
            } else {
                sqlx::query_scalar(&format!("UPDATE {table} SET {col} = to_jsonb(array_remove(ARRAY(SELECT jsonb_array_elements_text(COALESCE({col}, '[]'::jsonb))), $1::text)), updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json({table})"))
                    .bind(item.to_string()).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?
            };
            row.ok_or_else(|| AppError::not_found("crm record"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn deal_change_status(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals";
    require(&state, &actor, "edit-deals").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = body.get("deal_status").and_then(Value::as_str).or_else(|| body.get("status").and_then(Value::as_str))
        .ok_or_else(|| problem_response(&AppError::validation("deal_status is required"), Some(err_uri)))?.to_string();
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE deals SET status = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(deals)")
                .bind(&status).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(row) = row else { return Err(AppError::not_found("deal")); };
            emit(tx, &actor, "crm.deal.status_changed", "crm.deal", &id.to_string(), &json!({"status": status})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn convert_lead_to_deal(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads";
    require(&state, &actor, "edit-leads").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let lead: Option<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM leads WHERE id = $1 AND created_by = $2) t")
                .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(lead) = lead else { return Err(AppError::not_found("lead")); };
            let pipeline_id = body.get("pipeline_id").and_then(Value::as_i64)
                .or_else(|| lead.get("pipeline_id").and_then(Value::as_i64))
                .or(sqlx::query_scalar("SELECT id FROM pipelines WHERE created_by = $1 ORDER BY id LIMIT 1").bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?)
                .ok_or_else(|| AppError::validation("pipeline_id is required"))?;
            let stage_id = body.get("stage_id").and_then(Value::as_i64)
                .or_else(|| lead.get("stage_id").and_then(Value::as_i64))
                .or(sqlx::query_scalar("SELECT id FROM deal_stages WHERE created_by = $1 ORDER BY id LIMIT 1").bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?)
                .ok_or_else(|| AppError::validation("stage_id is required"))?;
            let name = body.get("name").and_then(Value::as_str).or_else(|| lead.get("name").and_then(Value::as_str)).unwrap_or("Deal");
            let price = body.get("price").and_then(Value::as_f64).unwrap_or(0.0);
            let status = body.get("status").and_then(Value::as_str).unwrap_or("open");
            let deal_id: i64 = sqlx::query_scalar(
                "INSERT INTO deals (name, phone, pipeline_id, stage_id, status, price, is_active, labels, products, sources, notes, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6::float8::numeric, true, '[]'::jsonb, '[]'::jsonb, '[]'::jsonb, $7, $8, $9, now(), now()) RETURNING id",
            )
            .bind(name).bind(lead.get("phone").and_then(Value::as_str)).bind(pipeline_id).bind(stage_id).bind(status).bind(price)
            .bind(lead.get("notes").and_then(Value::as_str)).bind(actor.user.id).bind(actor.company_id)
            .fetch_one(&mut **tx).await.map_err(pg)?;
            let client_id = if let Some(cid) = body.get("client_id").and_then(Value::as_i64) { Some(cid) } else if let Some(email) = body.get("client_email").and_then(Value::as_str) {
                let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1 AND created_by = $2 LIMIT 1").bind(email).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
                if let Some(cid) = existing { Some(cid) } else {
                    let cname = body.get("client_name").and_then(Value::as_str).unwrap_or(name);
                    let hash = bcrypt_hash(body.get("client_password").and_then(Value::as_str).unwrap_or("password"));
                    Some(sqlx::query_scalar("INSERT INTO users (name, email, password, \"type\", created_by, creator_id, created_at, updated_at) VALUES ($1, $2, $3, 'client', $4, $5, now(), now()) RETURNING id")
                        .bind(cname).bind(email).bind(hash).bind(actor.company_id).bind(actor.user.id).fetch_one(&mut **tx).await.map_err(pg)?)
                }
            } else { None };
            if let Some(cid) = client_id {
                sqlx::query("INSERT INTO client_deals (deal_id, client_id) SELECT $1, $2 WHERE NOT EXISTS (SELECT 1 FROM client_deals WHERE deal_id = $1 AND client_id = $2)")
                    .bind(deal_id).bind(cid).execute(&mut **tx).await.map_err(pg)?;
            }
            sqlx::query("UPDATE leads SET is_converted = 1, updated_at = now() WHERE id = $1 AND created_by = $2").bind(id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
            let deal: Value = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM deals WHERE id = $1) t").bind(deal_id).fetch_one(&mut **tx).await.map_err(pg)?;
            emit(tx, &actor, "crm.lead.converted", "crm.lead", &id.to_string(), &json!({"deal_id": deal_id})).await?;
            Ok(json!({"lead_id": id, "deal": deal}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

fn bcrypt_hash(password: &str) -> String {
    // WorkDo-compatible bcrypt hash for created client accounts.
    bcrypt::hash(password, 4).unwrap_or_else(|_| password.to_string())
}

async fn save_default_pipeline(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    let pipeline_id = body.get("pipeline_id").and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("pipeline_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query("UPDATE users SET default_pipeline = $1, updated_at = now() WHERE id = $2 AND created_by = $3")
                .bind(pipeline_id).bind(actor.user.id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"success": true, "pipeline_id": pipeline_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}

async fn reports_index(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/reports";
    require_any(&state, &actor, &["view-reports", "manage-leads"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "reports": [
            {"key": "leads", "path": "/api/v1/crm/reports/leads"},
            {"key": "deals", "path": "/api/v1/crm/reports/deals"}
        ]
    })))).into_response())
}

async fn reports_leads(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/reports/leads";
    require_any(&state, &actor, &["view-reports", "manage-leads"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leads WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let converted: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leads WHERE created_by = $1 AND is_converted = 1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let by_stage: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT s.name AS stage, COUNT(l.id)::bigint AS leads FROM lead_stages s LEFT JOIN leads l ON l.stage_id = s.id AND l.created_by = $1 WHERE s.created_by = $1 GROUP BY s.id, s.name ORDER BY s.\"order\", s.id) t").bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
            let by_source: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT COALESCE(NULLIF(TRIM(src), ''), 'Unknown') AS source, COUNT(*)::bigint AS leads FROM leads LEFT JOIN LATERAL unnest(string_to_array(COALESCE(sources, ''), ',')) AS src ON true WHERE created_by = $1 GROUP BY 1 ORDER BY 2 DESC) t").bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
            Ok(json!({"total_leads": total, "converted_leads": converted, "by_stage": by_stage, "by_source": by_source}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn reports_deals(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/reports/deals";
    require_any(&state, &actor, &["view-reports", "manage-deals"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deals WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let value: f64 = sqlx::query_scalar("SELECT COALESCE(SUM(price),0)::float8 FROM deals WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let by_stage: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT s.name AS stage, COUNT(d.id)::bigint AS deals, COALESCE(SUM(d.price),0)::float8 AS value FROM deal_stages s LEFT JOIN deals d ON d.stage_id = s.id AND d.created_by = $1 WHERE s.created_by = $1 GROUP BY s.id, s.name ORDER BY s.\"order\", s.id) t").bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
            let by_status: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT status, COUNT(*)::bigint AS deals, COALESCE(SUM(price),0)::float8 AS value FROM deals WHERE created_by = $1 GROUP BY status ORDER BY status) t").bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
            Ok(json!({"total_deals": total, "total_value": value, "by_stage": by_stage, "by_status": by_status}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}


#[allow(clippy::too_many_arguments)]
async fn child_list(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, parent_id: Option<i64>, permission: &'static str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(&format!(
                "SELECT row_to_json(c) AS row FROM {table} c JOIN {parent_table} p ON p.id = c.{parent_col} \
                 WHERE p.created_by = $1 AND ($2::bigint IS NULL OR c.{parent_col} = $2) ORDER BY c.id DESC"
            ))
            .bind(actor.company_id).bind(parent_id).fetch_all(&mut **tx).await.map_err(pg)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn child_create(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, columns: &'static str, permission: &'static str, body: Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let parent_id = body.get(parent_col).and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation(format!("{parent_col} is required")), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar(&format!("SELECT id FROM {parent_table} WHERE id = $1 AND created_by = $2"))
                .bind(parent_id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() { return Err(AppError::not_found("crm record")); }
            let payload = body.to_string();
            let row: Value = sqlx::query_scalar(&format!(
                "INSERT INTO {table} ({columns}, created_at, updated_at) \
                 SELECT {columns}, now(), now() FROM jsonb_populate_record(NULL::{table}, $1::jsonb) \
                 RETURNING row_to_json({table})"
            ))
            .bind(payload).fetch_one(&mut **tx).await.map_err(pg)?;
            let id = row.get("id").and_then(Value::as_i64).unwrap_or(0);
            emit(tx, &actor, &format!("{table}.created"), table, &id.to_string(), &json!({"id": id})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn child_update(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, columns: &'static str, permission: &'static str, id: i64, body: Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let set_clause = columns.split(',').map(|c| { let c=c.trim(); format!("{c} = COALESCE(r.{c}, t.{c})") }).collect::<Vec<_>>().join(", ");
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let payload = body.to_string();
            let sql = format!(
                "UPDATE {table} t SET {set_clause}, updated_at = now() \
                 FROM jsonb_populate_record(NULL::{table}, $1::jsonb) r \
                 WHERE t.id = $2 AND EXISTS (SELECT 1 FROM {parent_table} p WHERE p.id = t.{parent_col} AND p.created_by = $3) \
                 RETURNING row_to_json(t)"
            );
            let row: Option<Value> = sqlx::query_scalar(&sql).bind(payload).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("crm record"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn child_delete(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, permission: &'static str, id: i64,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let deleted: Option<i64> = sqlx::query_scalar(&format!(
                "DELETE FROM {table} t WHERE t.id = $1 AND EXISTS \
                 (SELECT 1 FROM {parent_table} p WHERE p.id = t.{parent_col} AND p.created_by = $2) RETURNING t.id"
            ))
            .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if deleted.is_none() { return Err(AppError::not_found("crm record")); }
            Ok(json!({"deleted": true, "id": id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}

const LEAD_CALL_COLS: &str = "lead_id, user_id, subject, call_type, duration, description, call_result";
const DEAL_CALL_COLS: &str = "deal_id, user_id, subject, call_type, duration, description, call_result";
const LEAD_EMAIL_COLS: &str = "lead_id, subject, \"to\", description";
const DEAL_EMAIL_COLS: &str = "deal_id, subject, \"to\", description";
const LEAD_FILE_COLS: &str = "lead_id, file_name, file_path";
const DEAL_FILE_COLS: &str = "deal_id, file_name, file_path";

macro_rules! child_routes {
    ($fn_list:ident, $fn_create:ident, $fn_update:ident, $fn_delete:ident, $table:literal, $parent_table:literal, $parent_col:literal, $cols:expr, $perm_create:literal, $perm_update:literal, $perm_delete:literal, $perm_list:literal) => {
        async fn $fn_list(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Result<Response, Response> {
            let pid = q.get($parent_col).and_then(|v| v.parse::<i64>().ok());
            child_list(state, actor, $table, $parent_table, $parent_col, pid, $perm_list).await
        }
        async fn $fn_create(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
            child_create(state, actor, $table, $parent_table, $parent_col, $cols, $perm_create, body).await
        }
        async fn $fn_update(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
            child_update(state, actor, $table, $parent_table, $parent_col, $cols, $perm_update, id, body).await
        }
        async fn $fn_delete(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
            child_delete(state, actor, $table, $parent_table, $parent_col, $perm_delete, id).await
        }
    };
}

child_routes!(lead_calls_list, lead_calls_create, lead_calls_update, lead_calls_delete, "lead_calls", "leads", "lead_id", LEAD_CALL_COLS, "create-lead-calls", "edit-lead-calls", "delete-lead-calls", "manage-leads");
child_routes!(deal_calls_list, deal_calls_create, deal_calls_update, deal_calls_delete, "deal_calls", "deals", "deal_id", DEAL_CALL_COLS, "create-deal-calls", "edit-deal-calls", "delete-deal-calls", "manage-deals");
child_routes!(lead_emails_list, lead_emails_create, lead_emails_update, lead_emails_delete, "lead_emails", "leads", "lead_id", LEAD_EMAIL_COLS, "create-leads", "edit-leads", "delete-leads", "manage-leads");
child_routes!(deal_emails_list, deal_emails_create, deal_emails_update, deal_emails_delete, "deal_emails", "deals", "deal_id", DEAL_EMAIL_COLS, "create-deals", "edit-deals", "delete-deals", "manage-deals");
child_routes!(lead_files_list, lead_files_create, lead_files_update, lead_files_delete, "lead_files", "leads", "lead_id", LEAD_FILE_COLS, "create-lead-files", "edit-leads", "delete-lead-files", "manage-leads");
child_routes!(deal_files_list, deal_files_create, deal_files_update, deal_files_delete, "deal_files", "deals", "deal_id", DEAL_FILE_COLS, "create-deal-files", "edit-deals", "delete-deal-files", "manage-deals");

async fn lead_existing_clients(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads/existing-clients";
    require_any(&state, &actor, &["manage-leads", "create-leads", "manage-deals", "create-deals"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email, COALESCE(avatar, '') AS avatar \
                     FROM users WHERE created_by = $1 AND \"type\" = 'client' ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_available_users(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads";
    require_any(&state, &actor, &["manage-leads", "create-lead-users"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Option<Vec<Value>> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM leads WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT u.id, u.name, COALESCE(u.avatar, '') AS avatar \
                     FROM users u WHERE u.created_by = $1 \
                     AND NOT EXISTS (SELECT 1 FROM user_leads ul WHERE ul.lead_id = $2 AND ul.user_id = u.id) \
                     ORDER BY u.id) t",
                )
                .bind(actor.company_id)
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(rows))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(rows) = rows else {
        return Err(problem_response(&AppError::not_found("lead"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_available_products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads";
    require_any(&state, &actor, &["manage-leads", "create-lead-products"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Option<Vec<Value>> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM leads WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT p.id, p.name FROM product_service_items p \
                     WHERE p.created_by = $1 AND NOT (p.id::text = ANY(string_to_array(\
                       COALESCE((SELECT l.products FROM leads l WHERE l.id = $2 AND l.created_by = $1), ''), ','))) \
                     ORDER BY p.id) t",
                )
                .bind(actor.company_id)
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(rows))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(rows) = rows else {
        return Err(problem_response(&AppError::not_found("lead"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_available_sources(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads";
    require_any(&state, &actor, &["manage-leads", "create-lead-sources"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Option<Vec<Value>> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM leads WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT s.id, s.name FROM sources s \
                     WHERE s.created_by = $1 AND NOT (s.id::text = ANY(string_to_array(\
                       COALESCE((SELECT l.sources FROM leads l WHERE l.id = $2 AND l.created_by = $1), ''), ','))) \
                     ORDER BY s.id) t",
                )
                .bind(actor.company_id)
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(rows))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(rows) = rows else {
        return Err(problem_response(&AppError::not_found("lead"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_order(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads/order";
    require(&state, &actor, "edit-leads").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let lead_id = body.get("lead_id").and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation("lead_id is required"), Some(err_uri)))?;
    let stage_id = body.get("stage_id").and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation("stage_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let stage_ok: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM lead_stages WHERE id = $1 AND created_by = $2",
                )
                .bind(stage_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if stage_ok.is_none() {
                    return Err(AppError::not_found("lead stage"));
                }
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE leads SET stage_id = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING row_to_json(leads)",
                )
                .bind(stage_id)
                .bind(lead_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else {
                    return Err(AppError::not_found("lead"));
                };
                emit(tx, &actor, "crm.lead.moved", "crm.lead", &lead_id.to_string(), &json!({"stage_id": stage_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn deal_available_products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals";
    require_any(&state, &actor, &["manage-deals", "create-deal-products"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Option<Vec<Value>> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM deals WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT p.id, p.name FROM product_service_items p \
                     WHERE p.created_by = $1 AND NOT (p.id IN (\
                       SELECT (jsonb_array_elements_text(COALESCE(\
                         (SELECT d.products FROM deals d WHERE d.id = $2 AND d.created_by = $1), '[]'::jsonb)))::bigint)) \
                     ORDER BY p.id) t",
                )
                .bind(actor.company_id)
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(rows))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(rows) = rows else {
        return Err(problem_response(&AppError::not_found("deal"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn deal_available_sources(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals";
    require_any(&state, &actor, &["manage-deals", "create-deal-sources"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Option<Vec<Value>> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM deals WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT s.id, s.name FROM sources s \
                     WHERE s.created_by = $1 AND NOT (s.id IN (\
                       SELECT (jsonb_array_elements_text(COALESCE(\
                         (SELECT d.sources FROM deals d WHERE d.id = $2 AND d.created_by = $1), '[]'::jsonb)))::bigint)) \
                     ORDER BY s.id) t",
                )
                .bind(actor.company_id)
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(rows))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(rows) = rows else {
        return Err(problem_response(&AppError::not_found("deal"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn deal_available_users(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals";
    require_any(&state, &actor, &["manage-deals", "create-deal-users"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Option<Vec<Value>> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM deals WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT u.id, u.name, COALESCE(u.avatar, '') AS avatar \
                     FROM users u WHERE u.created_by = $1 \
                     AND NOT EXISTS (SELECT 1 FROM user_deals ud WHERE ud.deal_id = $2 AND ud.user_id = u.id) \
                     ORDER BY u.id) t",
                )
                .bind(actor.company_id)
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(rows))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(rows) = rows else {
        return Err(problem_response(&AppError::not_found("deal"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn deal_order(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals/order";
    require(&state, &actor, "edit-deals").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let deal_id = body.get("deal_id").and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation("deal_id is required"), Some(err_uri)))?;
    let stage_id = body.get("stage_id").and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation("stage_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let stage_ok: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM deal_stages WHERE id = $1 AND created_by = $2",
                )
                .bind(stage_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if stage_ok.is_none() {
                    return Err(AppError::not_found("deal stage"));
                }
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE deals SET stage_id = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING row_to_json(deals)",
                )
                .bind(stage_id)
                .bind(deal_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else {
                    return Err(AppError::not_found("deal"));
                };
                emit(tx, &actor, "crm.deal.moved", "crm.deal", &deal_id.to_string(), &json!({"stage_id": stage_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

fn lead_mobile_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(id) = v.as_i64() {
                return Some(id);
            }
            if let Some(s) = v.as_str().and_then(|s| s.trim().parse::<i64>().ok()) {
                return Some(s);
            }
        }
    }
    None
}

async fn lead_mobile_pipelines(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/pipelines";
    require_any(&state, &actor, &["manage-pipelines", "create-pipelines", "manage-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM pipelines WHERE created_by = $1 ORDER BY id DESC) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_mobile_pipeline_save(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/pipeline-create-update";
    require_any(
        &state,
        &actor,
        &["manage-pipelines", "create-pipelines", "edit-pipelines"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let id = lead_mobile_id(&body, &["id", "pipeline_id"]);
    let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err(problem_response(&AppError::validation("name is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                if let Some(id) = id {
                    let row: Option<Value> = sqlx::query_scalar(
                        "UPDATE pipelines SET name = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(pipelines)",
                    )
                    .bind(&name)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    row.ok_or_else(|| AppError::not_found("pipeline"))
                } else {
                    sqlx::query_scalar(
                        "INSERT INTO pipelines (name, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3, now(), now()) RETURNING row_to_json(pipelines)",
                    )
                    .bind(&name)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn lead_mobile_stages(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/lead-stages";
    require_any(&state, &actor, &["manage-lead-stages", "create-lead-stages", "manage-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pipeline_id = lead_mobile_id(&body, &["pipeline_id"]);
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM lead_stages WHERE created_by = $1 \
                     AND ($2::bigint IS NULL OR pipeline_id = $2) ORDER BY \"order\", id) t",
                )
                .bind(actor.company_id)
                .bind(pipeline_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_mobile_stage_save(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/lead-stage-create-update";
    require_any(
        &state,
        &actor,
        &["manage-lead-stages", "create-lead-stages", "edit-lead-stages"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let id = lead_mobile_id(&body, &["id", "stage_id", "lead_stage_id"]);
    let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err(problem_response(&AppError::validation("name is required"), Some(err_uri)));
    }
    let pipeline_id = lead_mobile_id(&body, &["pipeline_id"]);
    let order = body.get("order").and_then(Value::as_i64);
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                if let Some(id) = id {
                    let row: Option<Value> = sqlx::query_scalar(
                        "UPDATE lead_stages SET name = $1, pipeline_id = COALESCE($2, pipeline_id), \
                         \"order\" = COALESCE($3, \"order\"), updated_at = now() \
                         WHERE id = $4 AND created_by = $5 RETURNING row_to_json(lead_stages)",
                    )
                    .bind(&name)
                    .bind(pipeline_id)
                    .bind(order)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    row.ok_or_else(|| AppError::not_found("lead stage"))
                } else {
                    sqlx::query_scalar(
                        "INSERT INTO lead_stages (name, pipeline_id, \"order\", creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, COALESCE($3, 0), $4, $5, now(), now()) RETURNING row_to_json(lead_stages)",
                    )
                    .bind(&name)
                    .bind(pipeline_id)
                    .bind(order)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn lead_mobile_board(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/leadboard";
    require_any(&state, &actor, &["manage-leads", "create-leads", "edit-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pipeline_id = lead_mobile_id(&body, &["pipeline_id"]);
    let stage_id = lead_mobile_id(&body, &["stage_id"]);
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT l.*, p.name AS pipeline_name, s.name AS stage_name \
                     FROM leads l LEFT JOIN pipelines p ON p.id = l.pipeline_id \
                     LEFT JOIN lead_stages s ON s.id = l.stage_id \
                     WHERE l.created_by = $1 AND ($2::bigint IS NULL OR l.pipeline_id = $2) \
                     AND ($3::bigint IS NULL OR l.stage_id = $3) ORDER BY l.id DESC) t",
                )
                .bind(actor.company_id)
                .bind(pipeline_id)
                .bind(stage_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_mobile_save(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/lead-create-update";
    require_any(&state, &actor, &["create-leads", "edit-leads", "manage-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let id = lead_mobile_id(&body, &["id", "lead_id"]);
    let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let email = body.get("email").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let subject = body.get("subject").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if name.is_empty() || email.is_empty() || subject.is_empty() {
        return Err(problem_response(
            &AppError::validation("name, email, and subject are required"),
            Some(err_uri),
        ));
    }
    let phone = body.get("phone").and_then(Value::as_str).map(str::to_string);
    let pipeline_id = lead_mobile_id(&body, &["pipeline_id"]);
    let stage_id = lead_mobile_id(&body, &["stage_id"]);
    let user_id = lead_mobile_id(&body, &["user_id"]);
    let notes = body.get("notes").and_then(Value::as_str).map(str::to_string);
    let date = body.get("date").and_then(Value::as_str).unwrap_or("").to_string();
    let is_active = body.get("is_active").and_then(Value::as_bool).unwrap_or(true);
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                if let Some(id) = id {
                    let row: Option<Value> = sqlx::query_scalar(
                        "UPDATE leads SET name = $1, email = $2, subject = $3, phone = COALESCE($4, phone), \
                         pipeline_id = COALESCE($5, pipeline_id), stage_id = COALESCE($6, stage_id), \
                         user_id = COALESCE($7, user_id), notes = COALESCE($8, notes), \
                         date = COALESCE(NULLIF($9::text, '')::date, date), is_active = $10, updated_at = now() \
                         WHERE id = $11 AND created_by = $12 RETURNING row_to_json(leads)",
                    )
                    .bind(&name)
                    .bind(&email)
                    .bind(&subject)
                    .bind(phone)
                    .bind(pipeline_id)
                    .bind(stage_id)
                    .bind(user_id)
                    .bind(notes)
                    .bind(&date)
                    .bind(is_active)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    row.ok_or_else(|| AppError::not_found("lead"))
                } else {
                    sqlx::query_scalar(
                        "INSERT INTO leads (name, email, subject, phone, pipeline_id, stage_id, user_id, notes, date, \
                         is_active, is_converted, \"order\", creator_id, created_by, created_at, updated_at) \
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,NULLIF($9::text,'')::date,$10,0,0,$11,$12,now(),now()) \
                         RETURNING row_to_json(leads)",
                    )
                    .bind(&name)
                    .bind(&email)
                    .bind(&subject)
                    .bind(phone)
                    .bind(pipeline_id)
                    .bind(stage_id)
                    .bind(user_id)
                    .bind(notes)
                    .bind(&date)
                    .bind(is_active)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn lead_mobile_details(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/lead-details";
    require_any(&state, &actor, &["manage-leads", "view-leads", "create-leads", "edit-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let id = lead_mobile_id(&body, &["id", "lead_id"])
        .ok_or_else(|| problem_response(&AppError::validation("lead_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let lead: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT l.*, p.name AS pipeline_name, s.name AS stage_name \
                     FROM leads l LEFT JOIN pipelines p ON p.id = l.pipeline_id \
                     LEFT JOIN lead_stages s ON s.id = l.stage_id \
                     WHERE l.id = $1 AND l.created_by = $2 LIMIT 1) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(mut lead) = lead else { return Ok(None); };
                let tasks: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM lead_tasks WHERE lead_id = $1 ORDER BY id DESC) t",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let emails: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM lead_emails WHERE lead_id = $1 ORDER BY id DESC) t",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let discussions: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM lead_discussions WHERE lead_id = $1 ORDER BY id DESC) t",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(obj) = lead.as_object_mut() {
                    obj.insert("tasks".into(), Value::Array(tasks));
                    obj.insert("emails".into(), Value::Array(emails));
                    obj.insert("discussions".into(), Value::Array(discussions));
                }
                Ok(Some(lead))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("lead"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn lead_mobile_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/lead-delete";
    require_any(&state, &actor, &["delete-leads", "manage-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let id = lead_mobile_id(&body, &["id", "lead_id"])
        .ok_or_else(|| problem_response(&AppError::validation("lead_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("DELETE FROM leads WHERE id = $1 AND created_by = $2 RETURNING id")
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("lead"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"success": true, "message": "Lead deleted successfully"})))).into_response())
}

async fn lead_mobile_stage_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    lead_order(State(state), Extension(actor), Json(body)).await
}

async fn lead_mobile_users(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/get-users";
    require_any(&state, &actor, &["manage-leads", "create-leads", "manage-users"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email, \"type\", COALESCE(avatar, '') AS avatar \
                     FROM users WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn lead_mobile_request_data(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/lead/get-request-data";
    require_any(&state, &actor, &["manage-leads", "create-leads", "edit-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let pipelines: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name FROM pipelines WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let stages: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, pipeline_id, \"order\" FROM lead_stages WHERE created_by = $1 ORDER BY \"order\", id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let sources: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name FROM sources WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let products: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name FROM product_service_items WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let users: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email FROM users WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(json!({
                    "pipelines": pipelines,
                    "stages": stages,
                    "sources": sources,
                    "products": products,
                    "users": users,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

fn with_parent_field(body: &Value, col: &str, id: i64) -> Json<Value> {
    let mut obj = body.as_object().cloned().unwrap_or_default();
    obj.insert(col.to_string(), json!(id));
    Json(Value::Object(obj))
}

async fn lead_nested_email_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    lead_emails_create(State(state), Extension(actor), with_parent_field(&body, "lead_id", id)).await
}

async fn deal_nested_email_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    deal_emails_create(State(state), Extension(actor), with_parent_field(&body, "deal_id", id)).await
}

async fn lead_nested_file_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    lead_files_create(State(state), Extension(actor), with_parent_field(&body, "lead_id", id)).await
}

async fn deal_nested_file_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    deal_files_create(State(state), Extension(actor), with_parent_field(&body, "deal_id", id)).await
}

async fn lead_nested_file_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((_lead_id, file_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    lead_files_delete(State(state), Extension(actor), Path(file_id)).await
}

async fn deal_nested_file_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((_deal_id, file_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    deal_files_delete(State(state), Extension(actor), Path(file_id)).await
}

async fn lead_nested_discussion_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/leads/{id}/discussions";
    require_any(&state, &actor, &["edit-leads", "create-leads", "manage-leads"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let comment = body.get("comment").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if comment.is_empty() {
        return Err(problem_response(&AppError::validation("comment is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM leads WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                sqlx::query_scalar(
                    "INSERT INTO lead_discussions (lead_id, comment, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,now(),now()) RETURNING row_to_json(lead_discussions)",
                )
                .bind(id)
                .bind(&comment)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("lead"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn deal_nested_discussion_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/deals/{id}/discussions";
    require_any(&state, &actor, &["edit-deals", "create-deals", "manage-deals"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let comment = body.get("comment").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if comment.is_empty() {
        return Err(problem_response(&AppError::validation("comment is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM deals WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                sqlx::query_scalar(
                    "INSERT INTO deal_discussions (deal_id, comment, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,now(),now()) RETURNING row_to_json(deal_discussions)",
                )
                .bind(id)
                .bind(&comment)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("deal"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn crm_stage_show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm/stages/{id}";
    require_any(&state, &actor, &["manage-lead-stages", "manage-deal-stages", "manage-leads", "manage-deals"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let lead_stage: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT *, 'lead'::text AS stage_kind FROM lead_stages WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if lead_stage.is_some() {
                    return Ok(lead_stage);
                }
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT *, 'deal'::text AS stage_kind FROM deal_stages WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("crm stage"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&PIPELINES))
        .merge(crud_routes(&LEAD_STAGES))
        .merge(crud_routes(&DEAL_STAGES))
        .merge(crud_routes(&LABELS))
        .merge(crud_routes(&SOURCES))
        .merge(crud_routes(&LEADS))
        .merge(crud_routes(&LEAD_TASKS))
        .merge(crud_routes(&LEAD_DISCUSSIONS))
        .merge(crud_routes(&DEALS))
        .merge(crud_routes(&DEAL_TASKS))
        .merge(crud_routes(&DEAL_DISCUSSIONS))
        .route("/api/v1/crm/calls", get(lead_calls_list).post(lead_calls_create))
        .route("/api/v1/crm/calls/{id}", axum::routing::put(lead_calls_update).delete(lead_calls_delete))
        .route("/api/v1/deal/calls", get(deal_calls_list).post(deal_calls_create))
        .route("/api/v1/deal/calls/{id}", axum::routing::put(deal_calls_update).delete(deal_calls_delete))
        .route("/api/v1/crm/lead-emails", get(lead_emails_list).post(lead_emails_create))
        .route("/api/v1/crm/lead-emails/{id}", axum::routing::put(lead_emails_update).delete(lead_emails_delete))
        .route("/api/v1/crm/deal-emails", get(deal_emails_list).post(deal_emails_create))
        .route("/api/v1/crm/deal-emails/{id}", axum::routing::put(deal_emails_update).delete(deal_emails_delete))
        .route("/api/v1/crm/lead-files", get(lead_files_list).post(lead_files_create))
        .route("/api/v1/crm/lead-files/{id}", axum::routing::put(lead_files_update).delete(lead_files_delete))
        .route("/api/v1/crm/deal-files", get(deal_files_list).post(deal_files_create))
        .route("/api/v1/crm/deal-files/{id}", axum::routing::put(deal_files_update).delete(deal_files_delete))
        .route("/api/v1/dashboard/crm", get(crm_dashboard))
        .route("/api/v1/crm/lead-stages/update-order", post(lead_stage_order))
        .route("/api/v1/crm/deal-stages/update-order", post(deal_stage_order))
        .route("/api/v1/crm/leads/{id}/labels", patch(update_lead_labels))
        .route("/api/v1/crm/deals/{id}/labels", patch(update_deal_labels))
        .route("/api/v1/crm/leads/{id}/assign-users", post(assign_lead_users))
        .route("/api/v1/crm/leads/{id}/users/{user_id}", delete(remove_lead_user))
        .route("/api/v1/crm/leads/{id}/assign-products", post(lead_assign_products))
        .route("/api/v1/crm/leads/{id}/products/{product}", delete(lead_remove_product))
        .route("/api/v1/crm/leads/{id}/assign-sources", post(lead_assign_sources))
        .route("/api/v1/crm/leads/{id}/sources/{source}", delete(lead_remove_source))
        .route("/api/v1/crm/leads/{id}/convert-to-deal", post(convert_lead_to_deal))
        .route("/api/v1/crm/deals/{id}/change-status", post(deal_change_status))
        .route("/api/v1/crm/deals/{id}/assign-users", post(assign_deal_users))
        .route("/api/v1/crm/deals/{id}/users/{user_id}", delete(remove_deal_user))
        .route("/api/v1/crm/deals/{id}/assign-clients", post(assign_deal_clients))
        .route("/api/v1/crm/deals/{id}/clients/{client_id}", delete(remove_deal_client))
        .route("/api/v1/crm/deals/{id}/assign-products", post(deal_assign_products))
        .route("/api/v1/crm/deals/{id}/products/{product}", delete(deal_remove_product))
        .route("/api/v1/crm/deals/{id}/assign-sources", post(deal_assign_sources))
        .route("/api/v1/crm/deals/{id}/sources/{source}", delete(deal_remove_source))
        .route("/api/v1/crm/leads/save-default-pipeline", post(save_default_pipeline))
        .route("/api/v1/crm/leads/existing-clients", get(lead_existing_clients))
        .route("/api/v1/crm/leads/{id}/available-users", get(lead_available_users))
        .route("/api/v1/crm/leads/{id}/available-products", get(lead_available_products))
        .route("/api/v1/crm/leads/{id}/available-sources", get(lead_available_sources))
        .route("/api/v1/crm/leads/order", post(lead_order))
        .route("/api/v1/crm/deals/{id}/available-users", get(deal_available_users))
        .route("/api/v1/crm/deals/{id}/available-products", get(deal_available_products))
        .route("/api/v1/crm/deals/{id}/available-sources", get(deal_available_sources))
        .route("/api/v1/crm/deals/order", post(deal_order))
        .route("/api/v1/lead/home", get(crm_dashboard).post(crm_dashboard))
        .route("/api/v1/lead/pipelines", get(lead_mobile_pipelines))
        .route("/api/v1/lead/pipeline-create-update", post(lead_mobile_pipeline_save))
        .route("/api/v1/lead/lead-stages", post(lead_mobile_stages))
        .route("/api/v1/lead/lead-stage-create-update", post(lead_mobile_stage_save))
        .route("/api/v1/lead/leadboard", post(lead_mobile_board))
        .route("/api/v1/lead/lead-create-update", post(lead_mobile_save))
        .route("/api/v1/lead/lead-details", post(lead_mobile_details))
        .route("/api/v1/lead/lead-delete", post(lead_mobile_delete))
        .route("/api/v1/lead/lead-stage-update", post(lead_mobile_stage_update))
        .route("/api/v1/lead/get-users", get(lead_mobile_users))
        .route("/api/v1/lead/get-request-data", get(lead_mobile_request_data))
        .route("/api/v1/crm/leads/{id}/emails", post(lead_nested_email_create))
        .route("/api/v1/crm/leads/{id}/discussions", post(lead_nested_discussion_create))
        .route("/api/v1/crm/leads/{id}/files", post(lead_nested_file_create))
        .route("/api/v1/crm/leads/{id}/files/{file_id}", delete(lead_nested_file_delete))
        .route("/api/v1/crm/deals/{id}/emails", post(deal_nested_email_create))
        .route("/api/v1/crm/deals/{id}/discussions", post(deal_nested_discussion_create))
        .route("/api/v1/crm/deals/{id}/files", post(deal_nested_file_create))
        .route("/api/v1/crm/deals/{id}/files/{file_id}", delete(deal_nested_file_delete))
        .route("/api/v1/crm/stages/{id}", get(crm_stage_show))
        .route("/api/v1/crm/deals/save-default-pipeline", post(save_default_pipeline))
        .route("/api/v1/crm/reports", get(reports_index))
        .route("/api/v1/crm/reports/leads", get(reports_leads))
        .route("/api/v1/crm/reports/deals", get(reports_deals))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    protected.with_state(state)
}
