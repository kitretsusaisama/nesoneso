use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde::Deserialize;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::pg;
use erp_core_platform::state::ErpState;

use crate::{
    adjust_stock, attach_children, audit_emit, err_response, fetch_doc, list_docs, next_number, require_cap,
    require_doc, scope_for, ListSpec,
};

struct ReturnKind {
    table: &'static str,
    item_table: &'static str,
    tax_table: &'static str,
    original_table: &'static str,
    original_item_table: &'static str,
    original_tax_table: &'static str,
    party_col: &'static str,
    base: &'static str,
    perm_base: &'static str,
    prefix: &'static str,
    approve_perm: &'static str,
    complete_perm: &'static str,
    is_purchase: bool,
    spec: &'static ListSpec,
}

static PURCHASE_SPEC: ListSpec = ListSpec {
    table: "purchase_returns",
    owner_cols: &["creator_id", "vendor_id"],
    filters: &["vendor_id", "warehouse_id"],
    search_cols: &["return_number"],
    sortable: &["return_number", "return_date", "total_amount", "status", "created_at", "id"],
    default_sort: "created_at",
    date_col: Some("return_date"),
    overdue: false,
};

static SALES_SPEC: ListSpec = ListSpec {
    table: "sales_invoice_returns",
    owner_cols: &["creator_id", "customer_id"],
    filters: &["customer_id", "warehouse_id"],
    search_cols: &["return_number"],
    sortable: &["return_number", "return_date", "total_amount", "status", "created_at", "id"],
    default_sort: "created_at",
    date_col: Some("return_date"),
    overdue: false,
};

static PURCHASE: ReturnKind = ReturnKind {
    table: "purchase_returns",
    item_table: "purchase_return_items",
    tax_table: "purchase_return_item_taxes",
    original_table: "purchase_invoices",
    original_item_table: "purchase_invoice_items",
    original_tax_table: "purchase_invoice_item_taxes",
    party_col: "vendor_id",
    base: "purchase-returns",
    perm_base: "purchase-return-invoices",
    prefix: "PR",
    approve_perm: "approve-purchase-returns-invoices",
    complete_perm: "complete-purchase-returns-invoices",
    is_purchase: true,
    spec: &PURCHASE_SPEC,
};

static SALES: ReturnKind = ReturnKind {
    table: "sales_invoice_returns",
    item_table: "sales_invoice_return_items",
    tax_table: "sales_invoice_return_item_taxes",
    original_table: "sales_invoices",
    original_item_table: "sales_invoice_items",
    original_tax_table: "sales_invoice_item_taxes",
    party_col: "customer_id",
    base: "sales-returns",
    perm_base: "sales-return-invoices",
    prefix: "SR",
    approve_perm: "approve-sales-returns-invoices",
    complete_perm: "complete-sales-returns-invoices",
    is_purchase: false,
    spec: &SALES_SPEC,
};

#[derive(Debug, Clone, Deserialize)]
struct ReturnItemInput {
    original_invoice_item_id: i64,
    product_id: i64,
    return_quantity: i64,
    unit_price: f64,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ReturnInput {
    #[serde(default)]
    return_number: Option<String>,
    return_date: String,
    #[serde(default)]
    vendor_id: Option<i64>,
    #[serde(default)]
    customer_id: Option<i64>,
    #[serde(default)]
    warehouse_id: Option<i64>,
    original_invoice_id: i64,
    #[serde(default = "default_reason")]
    reason: String,
    #[serde(default)]
    notes: Option<String>,
    items: Vec<ReturnItemInput>,
}

fn default_reason() -> String {
    "defective".to_string()
}

fn validate(kind: &ReturnKind, input: &ReturnInput) -> Result<i64, AppError> {
    if !matches!(input.reason.as_str(), "defective" | "wrong_item" | "damaged" | "excess_quantity" | "other") {
        return Err(AppError::validation("reason is invalid"));
    }
    if input.items.is_empty() {
        return Err(AppError::validation("items must contain at least one item"));
    }
    for item in &input.items {
        if item.original_invoice_item_id <= 0 || item.product_id <= 0 || item.return_quantity <= 0 || item.unit_price < 0.0 {
            return Err(AppError::validation("each return item requires original_invoice_item_id, product_id, positive return_quantity, and unit_price"));
        }
    }
    let party = if kind.party_col == "vendor_id" { input.vendor_id } else { input.customer_id };
    party.ok_or_else(|| AppError::validation(format!("{} is required", kind.party_col)))
}

pub(crate) fn routes() -> Router<ErpState> {
    Router::new()
        .merge(kind_routes("/api/v1/purchase-returns", "purchase"))
        .merge(kind_routes("/api/v1/sales-returns", "sales"))
}

macro_rules! return_handlers {
    ($name:ident, $kind:expr) => {
        mod $name {
            use super::*;

            pub async fn list(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                RawQuery(raw): RawQuery,
            ) -> Result<Response, Response> {
                list_impl(&state, &actor, raw.as_deref(), $kind).await
            }

            pub async fn create(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Json(input): Json<ReturnInput>,
            ) -> Result<Response, Response> {
                create_impl(&state, &actor, input, $kind).await
            }

            pub async fn show(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                show_impl(&state, &actor, id, $kind).await
            }

            pub async fn destroy(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                destroy_impl(&state, &actor, id, $kind).await
            }

            pub async fn approve(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                approve_impl(&state, &actor, id, $kind).await
            }

            pub async fn complete(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                complete_impl(&state, &actor, id, $kind).await
            }
        }
    };
}

return_handlers!(purchase_handlers, &PURCHASE);
return_handlers!(sales_handlers, &SALES);

fn kind_routes(base: &'static str, which: &'static str) -> Router<ErpState> {
    if which == "purchase" {
        Router::new()
            .route(base, get(purchase_handlers::list).post(purchase_handlers::create))
            .route("/api/v1/purchase-returns/{id}", get(purchase_handlers::show).delete(purchase_handlers::destroy))
            .route("/api/v1/purchase-returns/{id}/approve", post(purchase_handlers::approve))
            .route("/api/v1/purchase-returns/{id}/complete", post(purchase_handlers::complete))
    } else {
        Router::new()
            .route(base, get(sales_handlers::list).post(sales_handlers::create))
            .route("/api/v1/sales-returns/{id}", get(sales_handlers::show).delete(sales_handlers::destroy))
            .route("/api/v1/sales-returns/{id}/approve", post(sales_handlers::approve))
            .route("/api/v1/sales-returns/{id}/complete", post(sales_handlers::complete))
    }
}

async fn list_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
    kind: &'static ReturnKind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let manage = format!("manage-{}", kind.perm_base);
    let any = format!("manage-any-{}", kind.perm_base);
    let own = format!("manage-own-{}", kind.perm_base);
    let scope = scope_for(state, actor, &manage, &any, &own, &uri)?;
    let body = list_docs(state, actor, raw, kind.spec, scope)
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(body).into_response())
}

async fn show_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    kind: &'static ReturnKind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let view = format!("view-{}", kind.perm_base);
    let any = format!("manage-any-{}", kind.perm_base);
    let own = format!("manage-own-{}", kind.perm_base);
    require_cap(state, actor, &view, &uri).or_else(|_| require_cap(state, actor, &format!("manage-{}", kind.perm_base), &uri))?;
    let scope = scope_for(state, actor, &view, &any, &own, &uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(doc) = fetch_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols).await? else {
                    return Ok(None);
                };
                Ok(Some(attach_children(tx, doc, "return_id", kind.item_table, kind.tax_table).await?))
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    match row {
        Some(doc) => Ok(Json(json!(Envelope::ok(doc))).into_response()),
        None => Err(err_response(&AppError::not_found("record"), &uri)),
    }
}

async fn create_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    input: ReturnInput,
    kind: &'static ReturnKind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let create_perm = format!("create-{}", kind.perm_base);
    require_cap(state, actor, &create_perm, &uri)?;
    let party_id = validate(kind, &input).map_err(|e| err_response(&e, &uri))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let invoice_exists: bool = sqlx::query_scalar(&format!(
                    "SELECT EXISTS (SELECT 1 FROM {} WHERE id = $1 AND created_by = $2)",
                    kind.original_table
                ))
                .bind(input.original_invoice_id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                if !invoice_exists {
                    return Err(AppError::validation("original_invoice_id does not reference an accessible invoice"));
                }
                let number = match input.return_number.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(v) => v.to_string(),
                    None => next_number(tx, kind.table, "return_number", kind.prefix).await?,
                };
                let mut subtotal = 0.0_f64;
                let mut tax_total = 0.0_f64;
                let mut discount_total = 0.0_f64;
                let mut prepared: Vec<(ReturnItemInput, i32, f64, f64, f64, f64, f64)> = Vec::new();
                for item in &input.items {
                    let original: Option<(i32, f64, f64)> = sqlx::query_as(&format!(
                        "SELECT quantity, discount_percentage::float8, tax_percentage::float8 FROM {} WHERE id = $1 AND invoice_id = $2",
                        kind.original_item_table
                    ))
                    .bind(item.original_invoice_item_id)
                    .bind(input.original_invoice_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let Some((orig_qty, disc_pct, tax_pct)) = original else {
                        return Err(AppError::validation("original_invoice_item_id does not belong to the original invoice"));
                    };
                    let already_returned: i64 = sqlx::query_scalar(&format!(
                        "SELECT COALESCE(SUM(ri.return_quantity), 0)::bigint FROM {} ri \
                         JOIN {} r ON r.id = ri.return_id \
                         WHERE ri.original_invoice_item_id = $1 AND r.status <> 'cancelled'",
                        kind.item_table, kind.table
                    ))
                    .bind(item.original_invoice_item_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if already_returned + item.return_quantity > orig_qty as i64 {
                        return Err(AppError::validation("return_quantity exceeds available quantity on the original invoice item"));
                    }
                    let line = item.return_quantity as f64 * item.unit_price;
                    let disc = line * disc_pct / 100.0;
                    let tax = (line - disc) * tax_pct / 100.0;
                    let total = line - disc + tax;
                    subtotal += line;
                    discount_total += disc;
                    tax_total += tax;
                    prepared.push((item.clone(), orig_qty, disc_pct, disc, tax_pct, tax, total));
                }
                let subtotal = crate::round2(subtotal);
                let tax_amount = crate::round2(tax_total);
                let discount_amount = crate::round2(discount_total);
                let total_amount = crate::round2(subtotal + tax_amount - discount_amount);
                let return_id: i64 = sqlx::query_scalar(&format!(
                    "INSERT INTO {} (return_number, return_date, {}, warehouse_id, original_invoice_id, reason, notes, subtotal, tax_amount, discount_amount, total_amount, status, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2::date,$3,$4,$5,$6,$7,$8,$9,$10,$11,'draft',$12,$13,now(),now()) RETURNING id",
                    kind.table, kind.party_col
                ))
                .bind(&number)
                .bind(&input.return_date)
                .bind(party_id)
                .bind(input.warehouse_id)
                .bind(input.original_invoice_id)
                .bind(&input.reason)
                .bind(&input.notes)
                .bind(subtotal)
                .bind(tax_amount)
                .bind(discount_amount)
                .bind(total_amount)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                for (item, orig_qty, disc_pct, disc_amount, tax_pct, tax_amount_item, total_amount_item) in prepared {
                    let item_id: i64 = sqlx::query_scalar(&format!(
                        "INSERT INTO {} (return_id, product_id, original_invoice_item_id, original_quantity, return_quantity, unit_price, discount_percentage, discount_amount, tax_percentage, tax_amount, total_amount, reason, created_at, updated_at) \
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,now(),now()) RETURNING id",
                        kind.item_table
                    ))
                    .bind(return_id)
                    .bind(item.product_id)
                    .bind(item.original_invoice_item_id)
                    .bind(orig_qty)
                    .bind(item.return_quantity)
                    .bind(item.unit_price)
                    .bind(disc_pct)
                    .bind(crate::round2(disc_amount))
                    .bind(tax_pct)
                    .bind(crate::round2(tax_amount_item))
                    .bind(crate::round2(total_amount_item))
                    .bind(item.reason.as_deref())
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let taxes: Vec<(String, f64)> = sqlx::query_as(&format!(
                        "SELECT tax_name, tax_rate::float8 FROM {} WHERE item_id = $1",
                        kind.original_tax_table
                    ))
                    .bind(item.original_invoice_item_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                    for (tax_name, tax_rate) in taxes {
                        sqlx::query(&format!("INSERT INTO {} (item_id, tax_name, tax_rate, created_at, updated_at) VALUES ($1,$2,$3,now(),now())", kind.tax_table))
                            .bind(item_id)
                            .bind(tax_name)
                            .bind(tax_rate)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                    }
                }
                audit_emit(tx, &actor, &format!("{}.created", kind.base), &format!("inventory.{}", kind.base), return_id, json!({
                    "return_number": number, "total_amount": total_amount
                })).await?;
                let doc: Value = sqlx::query_scalar(&format!("SELECT to_jsonb(t) FROM {} t WHERE id = $1", kind.table))
                    .bind(return_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "return_id", kind.item_table, kind.tax_table).await
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn destroy_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    kind: &'static ReturnKind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let uri_c = uri.clone();
    let delete_perm = format!("delete-{}", kind.perm_base);
    let any = format!("manage-any-{}", kind.perm_base);
    let own = format!("manage-own-{}", kind.perm_base);
    require_cap(state, actor, &delete_perm, &uri_c)?;
    let scope = scope_for(state, actor, &delete_perm, &any, &own, &uri_c)?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() != Some("draft") {
                    return Err(AppError::conflict("only draft returns can be deleted"));
                }
                sqlx::query(&format!("DELETE FROM {} WHERE id = $1 AND created_by = $2", kind.table))
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, &format!("{}.deleted", kind.base), &format!("inventory.{}", kind.base), id, json!({})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn approve_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    kind: &'static ReturnKind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}/{{id}}/approve", kind.base);
    let uri_c = uri.clone();
    let any = format!("manage-any-{}", kind.perm_base);
    let own = format!("manage-own-{}", kind.perm_base);
    require_cap(state, actor, kind.approve_perm, &uri_c)?;
    let scope = scope_for(state, actor, kind.approve_perm, &any, &own, &uri_c)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() != Some("draft") {
                    return Err(AppError::conflict("only draft returns can be approved"));
                }
                if kind.is_purchase {
                    let warehouse_id = existing["warehouse_id"].as_i64();
                    let items: Vec<(i64, i32)> = sqlx::query_as(&format!(
                        "SELECT product_id, return_quantity FROM {} WHERE return_id = $1",
                        kind.item_table
                    ))
                    .bind(id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                    for (product_id, qty) in items {
                        adjust_stock(tx, warehouse_id, product_id, -(qty as f64), false).await?;
                    }
                }
                sqlx::query(&format!("UPDATE {} SET status = 'approved', updated_at = now() WHERE id = $1 AND created_by = $2", kind.table))
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, &format!("{}.approved", kind.base), &format!("inventory.{}", kind.base), id, json!({})).await?;
                let doc: Value = sqlx::query_scalar(&format!("SELECT to_jsonb(t) FROM {} t WHERE id = $1", kind.table))
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "return_id", kind.item_table, kind.tax_table).await
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn complete_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    kind: &'static ReturnKind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}/{{id}}/complete", kind.base);
    let uri_c = uri.clone();
    let any = format!("manage-any-{}", kind.perm_base);
    let own = format!("manage-own-{}", kind.perm_base);
    require_cap(state, actor, kind.complete_perm, &uri_c)?;
    let scope = scope_for(state, actor, kind.complete_perm, &any, &own, &uri_c)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() != Some("approved") {
                    return Err(AppError::conflict("only approved returns can be completed"));
                }
                if !kind.is_purchase {
                    let warehouse_id = existing["warehouse_id"].as_i64();
                    let items: Vec<(i64, i32)> = sqlx::query_as(&format!(
                        "SELECT product_id, return_quantity FROM {} WHERE return_id = $1",
                        kind.item_table
                    ))
                    .bind(id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                    for (product_id, qty) in items {
                        adjust_stock(tx, warehouse_id, product_id, qty as f64, true).await?;
                    }
                }
                sqlx::query(&format!("UPDATE {} SET status = 'completed', updated_at = now() WHERE id = $1 AND created_by = $2", kind.table))
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, &format!("{}.completed", kind.base), &format!("inventory.{}", kind.base), id, json!({})).await?;
                let doc: Value = sqlx::query_scalar(&format!("SELECT to_jsonb(t) FROM {} t WHERE id = $1", kind.table))
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "return_id", kind.item_table, kind.tax_table).await
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}
