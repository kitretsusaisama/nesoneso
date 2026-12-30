#![allow(clippy::result_large_err)]

mod invoices;
mod proposals;
mod returns;
mod transfers;

use std::collections::HashMap;

use axum::extract::{Extension, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage};
use serde_json::{json, Value};
use sqlx::{Postgres, QueryBuilder, Transaction};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, snapshot};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

pub(crate) fn err_response(err: &AppError, uri: &str) -> Response {
    problem_response(err, Some(uri))
}

pub(crate) fn require_cap(state: &ErpState, actor: &AuthenticatedActor, capability: &str, uri: &str) -> Result<(), Response> {
    require(state, actor, capability).map(|_| ()).map_err(|e| err_response(&e, uri))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Any,
    Own,
}

pub(crate) fn scope_for(
    state: &ErpState,
    actor: &AuthenticatedActor,
    manage: &str,
    any: &str,
    own: &str,
    uri: &str,
) -> Result<Scope, Response> {
    let snap = snapshot(&state.policy, actor).map_err(|e| err_response(&e, uri))?;
    if !(snap.has_capability(manage) || snap.has_capability(any) || snap.has_capability(own)) {
        return Err(err_response(&AppError::denied(format!("missing capability {manage}")), uri));
    }
    if snap.has_capability(any) || !snap.has_capability(own) {
        Ok(Scope::Any)
    } else {
        Ok(Scope::Own)
    }
}

pub(crate) fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.unwrap_or("").split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(k.replace("%20", " "), v.replace("%20", " "));
    }
    map
}

#[derive(Clone, Copy)]
pub(crate) struct ListSpec {
    pub table: &'static str,
    pub owner_cols: &'static [&'static str],
    pub filters: &'static [&'static str],
    pub search_cols: &'static [&'static str],
    pub sortable: &'static [&'static str],
    pub default_sort: &'static str,
    pub date_col: Option<&'static str>,
    pub overdue: bool,
}

fn push_where(
    qb: &mut QueryBuilder<'_, Postgres>,
    spec: &ListSpec,
    params: &HashMap<String, String>,
    actor: &AuthenticatedActor,
    scope: Scope,
) {
    qb.push(" WHERE 1 = 1");
    match scope {
        Scope::Any => {
            qb.push(" AND created_by = ");
            qb.push_bind(actor.company_id);
        }
        Scope::Own => {
            qb.push(" AND (");
            for (i, col) in spec.owner_cols.iter().enumerate() {
                if i > 0 {
                    qb.push(" OR ");
                }
                qb.push(*col);
                qb.push(" = ");
                qb.push_bind(actor.user.id);
            }
            qb.push(")");
        }
    }
    for col in spec.filters {
        if let Some(v) = params.get(*col).filter(|v| !v.is_empty()) {
            if let Ok(n) = v.parse::<i64>() {
                qb.push(" AND ").push(*col).push(" = ").push_bind(n);
            }
        }
    }
    if let Some(status) = params.get("status").filter(|v| !v.is_empty()) {
        if spec.overdue && status == "overdue" {
            qb.push(" AND due_date < CURRENT_DATE AND status IN ('posted','partial') AND balance_amount > 0");
        } else {
            qb.push(" AND status = ").push_bind(status.clone());
        }
    }
    if let Some(search) = params.get("search").filter(|v| !v.is_empty() && !spec.search_cols.is_empty()) {
        qb.push(" AND (");
        for (i, col) in spec.search_cols.iter().enumerate() {
            if i > 0 {
                qb.push(" OR ");
            }
            qb.push(*col).push(" ILIKE ").push_bind(format!("%{search}%"));
        }
        qb.push(")");
    }
    if let Some(col) = spec.date_col {
        if let Some(range) = params.get("date_range") {
            if let Some((start, end)) = range.split_once(" - ") {
                qb.push(" AND ").push(col).push(" BETWEEN ").push_bind(start.trim().to_string())
                    .push("::date AND ").push_bind(end.trim().to_string()).push("::date");
            }
        }
    }
}

pub(crate) async fn list_docs(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
    spec: &ListSpec,
    scope: Scope,
) -> Result<Value, AppError> {
    let params = parse_query(raw);
    let page: i64 = params.get("page").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
    let per_page: i64 = params.get("per_page").and_then(|v| v.parse().ok()).unwrap_or(10).clamp(1, 100);
    let offset = (page - 1) * per_page;
    let sort = params
        .get("sort")
        .filter(|s| spec.sortable.contains(&s.as_str()))
        .cloned()
        .unwrap_or_else(|| spec.default_sort.to_string());
    let direction = if params.get("direction").map(|d| d.eq_ignore_ascii_case("asc")).unwrap_or(false) {
        "ASC"
    } else {
        "DESC"
    };
    let table = spec.table;
    let spec = *spec;
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let params_c = params.clone();
                let actor_c = actor.clone();
                let mut cq = QueryBuilder::new("SELECT count(*) FROM ");
                cq.push(table);
                push_where(&mut cq, &spec, &params_c, &actor_c, scope);
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;

                let params_r = params.clone();
                let actor_r = actor.clone();
                let mut qb = QueryBuilder::new("SELECT to_jsonb(t) FROM ");
                qb.push(table).push(" t");
                push_where(&mut qb, &spec, &params_r, &actor_r, scope);
                qb.push(" ORDER BY ").push(sort).push(" ").push(direction).push(" NULLS LAST, id DESC LIMIT ");
                qb.push_bind(per_page).push(" OFFSET ").push_bind(offset);
                let rows: Vec<Value> = qb.build_query_scalar().fetch_all(&mut **tx).await.map_err(pg)?;
                Ok((rows, total))
            })
        })
        .await?;
    Ok(json!(Envelope::ok(rows).with_meta(HttpPage::new(Vec::<Value>::new(), page as u64, per_page as u64, Some(total as u64)).meta())))
}

pub(crate) async fn next_number(
    tx: &mut Transaction<'_, Postgres>,
    table: &'static str,
    col: &'static str,
    prefix: &str,
) -> Result<String, AppError> {
    let ym: String = sqlx::query_scalar("SELECT to_char(CURRENT_DATE, 'YYYY-MM')")
        .fetch_one(&mut **tx)
        .await
        .map_err(pg)?;
    let head = format!("{prefix}-{ym}-");
    let like = format!("{head}%");
    let sql = format!(
        "SELECT COALESCE(MAX(substring({col} from '[0-9]+$')::int), 0) FROM {table} WHERE {col} LIKE $1"
    );
    let max: i32 = sqlx::query_scalar(&sql)
        .bind(&like)
        .fetch_one(&mut **tx)
        .await
        .map_err(pg)?;
    Ok(format!("{head}{:03}", max + 1))
}

pub(crate) async fn fetch_doc(
    tx: &mut Transaction<'_, Postgres>,
    table: &'static str,
    id: i64,
    actor: &AuthenticatedActor,
    scope: Scope,
    owner_cols: &'static [&'static str],
) -> Result<Option<Value>, AppError> {
    let sql = format!("SELECT to_jsonb(t) FROM {table} t WHERE id = $1 AND created_by = $2");
    let row: Option<Value> = sqlx::query_scalar(&sql)
        .bind(id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
    let Some(row) = row else {
        return Ok(None);
    };
    if scope == Scope::Own {
        let owned = owner_cols.iter().any(|col| row.get(*col).and_then(Value::as_i64) == Some(actor.user.id));
        if !owned {
            return Ok(None);
        }
    }
    Ok(Some(row))
}

pub(crate) async fn require_doc(
    tx: &mut Transaction<'_, Postgres>,
    table: &'static str,
    id: i64,
    actor: &AuthenticatedActor,
    scope: Scope,
    owner_cols: &'static [&'static str],
    uri: &str,
) -> Result<Value, Response> {
    match fetch_doc(tx, table, id, actor, scope, owner_cols).await {
        Ok(Some(row)) => Ok(row),
        Ok(None) => Err(err_response(&AppError::not_found("record"), uri)),
        Err(e) => Err(err_response(&e, uri)),
    }
}

pub(crate) async fn attach_children(
    tx: &mut Transaction<'_, Postgres>,
    mut doc: Value,
    parent_col: &str,
    item_table: &str,
    tax_table: &str,
) -> Result<Value, AppError> {
    let sql = format!(
        "SELECT to_jsonb(i) || jsonb_build_object( \
            'taxes', COALESCE((SELECT jsonb_agg(to_jsonb(x) ORDER BY x.id) FROM {tax_table} x WHERE x.item_id = i.id), '[]'::jsonb), \
            'product', (SELECT to_jsonb(p) FROM product_service_items p WHERE p.id = i.product_id) \
         ) FROM {item_table} i WHERE i.{parent_col} = $1 ORDER BY i.id"
    );
    let items: Vec<Value> = sqlx::query_scalar(&sql).bind(doc.get("id").and_then(Value::as_i64)).fetch_all(&mut **tx).await.map_err(pg)?;
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("items".to_string(), Value::Array(items));
    }
    Ok(doc)
}

pub(crate) fn validate_items(items: &[ItemInput]) -> Result<(), AppError> {
    if items.is_empty() {
        return Err(AppError::validation("items must contain at least one item"));
    }
    for (i, item) in items.iter().enumerate() {
        if item.product_id <= 0 || item.quantity <= 0 || item.unit_price < 0.0 {
            return Err(AppError::validation(format!("item {i} has invalid product_id, quantity, or unit_price")));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub(crate) struct TaxInput {
    pub tax_name: String,
    #[serde(default)]
    pub tax_rate: Option<f64>,
    #[serde(default)]
    pub rate: Option<f64>,
}

impl TaxInput {
    pub(crate) fn rate(&self) -> f64 {
        self.tax_rate.or(self.rate).unwrap_or(0.0)
    }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub(crate) struct ItemInput {
    pub product_id: i64,
    pub quantity: i64,
    pub unit_price: f64,
    #[serde(default)]
    pub discount_percentage: f64,
    #[serde(default)]
    pub tax_percentage: f64,
    #[serde(default)]
    pub taxes: Vec<TaxInput>,
    #[serde(default)]
    pub original_invoice_item_id: Option<i64>,
    #[serde(default)]
    pub return_quantity: Option<i64>,
    #[serde(default)]
    pub reason: Option<String>,
}

pub(crate) struct Totals {
    pub subtotal: f64,
    pub tax_amount: f64,
    pub discount_amount: f64,
    pub total_amount: f64,
}

impl Totals {
    pub(crate) fn compute(items: &[ItemInput]) -> Self {
        let mut subtotal = 0.0;
        let mut tax_amount = 0.0;
        let mut discount_amount = 0.0;
        for item in items {
            let line = item.quantity as f64 * item.unit_price;
            let disc = line * item.discount_percentage / 100.0;
            let tax = (line - disc) * item.tax_percentage / 100.0;
            subtotal += line;
            discount_amount += disc;
            tax_amount += tax;
        }
        Totals {
            subtotal: round2(subtotal),
            tax_amount: round2(tax_amount),
            discount_amount: round2(discount_amount),
            total_amount: round2(subtotal + tax_amount - discount_amount),
        }
    }
}

pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub(crate) async fn insert_items(
    tx: &mut Transaction<'_, Postgres>,
    parent_col: &str,
    parent_id: i64,
    item_table: &str,
    tax_table: &str,
    items: &[ItemInput],
) -> Result<(), AppError> {
    for item in items {
        let line = item.quantity as f64 * item.unit_price;
        let disc = line * item.discount_percentage / 100.0;
        let tax = (line - disc) * item.tax_percentage / 100.0;
        let total = line - disc + tax;
        let sql = format!(
            "INSERT INTO {item_table} ({parent_col}, product_id, quantity, unit_price, discount_percentage, discount_amount, tax_percentage, tax_amount, total_amount, created_at, updated_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,now(),now()) RETURNING id"
        );
        let item_id: i64 = sqlx::query_scalar(&sql)
            .bind(parent_id)
            .bind(item.product_id)
            .bind(item.quantity)
            .bind(item.unit_price)
            .bind(item.discount_percentage)
            .bind(round2(disc))
            .bind(item.tax_percentage)
            .bind(round2(tax))
            .bind(round2(total))
            .fetch_one(&mut **tx)
            .await
            .map_err(pg)?;
        for t in &item.taxes {
            let sql = format!("INSERT INTO {tax_table} (item_id, tax_name, tax_rate, created_at, updated_at) VALUES ($1,$2,$3,now(),now())");
            sqlx::query(&sql)
                .bind(item_id)
                .bind(&t.tax_name)
                .bind(t.rate())
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
        }
    }
    Ok(())
}

pub(crate) async fn adjust_stock(
    tx: &mut Transaction<'_, Postgres>,
    warehouse_id: Option<i64>,
    product_id: i64,
    delta: f64,
    create_if_missing: bool,
) -> Result<(), AppError> {
    let Some(warehouse_id) = warehouse_id else {
        return Ok(());
    };
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM warehouse_stocks WHERE warehouse_id = $1 AND product_id = $2 ORDER BY id LIMIT 1",
    )
    .bind(warehouse_id)
    .bind(product_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(id) = existing {
        sqlx::query("UPDATE warehouse_stocks SET quantity = GREATEST(0, quantity + $1), updated_at = now() WHERE id = $2")
            .bind(delta)
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
    } else if create_if_missing && delta > 0.0 {
        sqlx::query("INSERT INTO warehouse_stocks (product_id, warehouse_id, quantity, created_at, updated_at) VALUES ($1,$2,$3,now(),now())")
            .bind(product_id)
            .bind(warehouse_id)
            .bind(delta)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
    }
    Ok(())
}

pub(crate) async fn audit_emit(tx: &mut Transaction<'_, Postgres>, actor: &AuthenticatedActor, action: &str, resource: &str, id: i64, meta: Value) -> Result<(), AppError> {
    emit(tx, actor, action, resource, &id.to_string(), &meta).await
}

pub(crate) async fn warehouse_products(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
    uri: &str,
) -> Result<Response, Response> {
    let params = parse_query(raw);
    let warehouse_id: i64 = params
        .get("warehouse_id")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| err_response(&AppError::validation("warehouse_id query parameter is required"), uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let sql = "SELECT jsonb_build_object( \
                    'id', p.id, 'name', p.name, 'sku', p.sku, 'sale_price', p.sale_price, 'purchase_price', p.purchase_price, \
                    'unit', p.unit, 'type', p.type, 'stock_quantity', ws.quantity, \
                    'taxes', COALESCE((SELECT jsonb_agg(jsonb_build_object('id', t.id, 'tax_name', t.tax_name, 'rate', t.rate)) \
                        FROM product_service_taxes t WHERE p.tax_ids IS NOT NULL AND t.id::text IN (SELECT jsonb_array_elements_text(p.tax_ids))), '[]'::jsonb) \
                ) FROM product_service_items p \
                JOIN warehouse_stocks ws ON ws.product_id = p.id AND ws.warehouse_id = $2 AND ws.quantity > 0 \
                WHERE p.is_active = true AND p.created_by = $1 ORDER BY p.name";
                let rows: Vec<Value> = sqlx::query_scalar(sql)
                    .bind(actor.company_id)
                    .bind(warehouse_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

pub(crate) async fn services_list(state: &ErpState, actor: &AuthenticatedActor, uri: &str) -> Result<Response, Response> {
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let sql = "SELECT jsonb_build_object( \
                    'id', p.id, 'name', p.name, 'sku', p.sku, 'sale_price', p.sale_price, 'unit', p.unit, 'type', p.type, \
                    'taxes', COALESCE((SELECT jsonb_agg(jsonb_build_object('id', t.id, 'tax_name', t.tax_name, 'rate', t.rate)) \
                        FROM product_service_taxes t WHERE p.tax_ids IS NOT NULL AND t.id::text IN (SELECT jsonb_array_elements_text(p.tax_ids))), '[]'::jsonb) \
                ) FROM product_service_items p WHERE p.is_active = true AND p.created_by = $1 AND p.type = 'service' ORDER BY p.name";
                let rows: Vec<Value> = sqlx::query_scalar(sql)
                    .bind(actor.company_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn show_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    table: &'static str,
    owner_cols: &'static [&'static str],
    uri: &str,
    children: Option<(&'static str, &'static str, &'static str)>,
    perm_prefix: &str,
    manage_any: &str,
    manage_own: &str,
) -> Result<Response, Response> {
    let scope = scope_for(state, actor, &format!("manage-{perm_prefix}"), manage_any, manage_own, uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(doc) = fetch_doc(tx, table, id, &actor, scope, owner_cols).await? else {
                    return Ok(None);
                };
                match children {
                    Some((parent_col, item_table, tax_table)) => Ok(Some(attach_children(tx, doc, parent_col, item_table, tax_table).await?)),
                    None => Ok(Some(doc)),
                }
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    match row {
        Some(doc) => Ok(Json(json!(Envelope::ok(doc))).into_response()),
        None => Err(err_response(&AppError::not_found("record"), uri)),
    }
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(transfers::routes())
        .merge(invoices::routes())
        .merge(returns::routes())
        .merge(proposals::routes())
        .route("/api/v1/sales-invoices/warehouse/products", get(sales_invoice_warehouse_products))
        .route("/api/v1/sales-invoices/services/list", get(sales_invoice_services))
        .route("/api/v1/sales-proposals/warehouse/products", get(proposal_warehouse_products))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    Router::new().merge(protected).with_state(state)
}

async fn sales_invoice_warehouse_products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-invoices/warehouse/products";
    require_cap(&state, &actor, "create-sales-invoices", uri).or_else(|_| require_cap(&state, &actor, "edit-sales-invoices", uri))?;
    warehouse_products(&state, &actor, raw.as_deref(), uri).await
}

async fn sales_invoice_services(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-invoices/services/list";
    require_cap(&state, &actor, "create-sales-invoices", uri).or_else(|_| require_cap(&state, &actor, "edit-sales-invoices", uri))?;
    services_list(&state, &actor, uri).await
}

async fn proposal_warehouse_products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals/warehouse/products";
    require_cap(&state, &actor, "create-sales-proposals", uri).or_else(|_| require_cap(&state, &actor, "edit-sales-proposals", uri))?;
    warehouse_products(&state, &actor, raw.as_deref(), uri).await
}
