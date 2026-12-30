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
    adjust_stock, attach_children, audit_emit, err_response, fetch_doc, insert_items, list_docs, next_number, require_cap,
    require_doc, scope_for, validate_items, ItemInput, ListSpec, Totals,
};

struct Kind {
    table: &'static str,
    item_table: &'static str,
    tax_table: &'static str,
    party_col: &'static str,
    base: &'static str,
    prefix: &'static str,
    has_type: bool,
    spec: &'static ListSpec,
}

static PURCHASE_SPEC: ListSpec = ListSpec {
    table: "purchase_invoices",
    owner_cols: &["creator_id", "vendor_id"],
    filters: &["vendor_id", "warehouse_id"],
    search_cols: &["invoice_number"],
    sortable: &[
        "invoice_number", "invoice_date", "due_date", "subtotal", "tax_amount", "total_amount", "balance_amount",
        "status", "created_at", "id",
    ],
    default_sort: "created_at",
    date_col: Some("invoice_date"),
    overdue: true,
};

static SALES_SPEC: ListSpec = ListSpec {
    table: "sales_invoices",
    owner_cols: &["creator_id", "customer_id"],
    filters: &["customer_id", "warehouse_id"],
    search_cols: &["invoice_number"],
    sortable: &[
        "invoice_number", "invoice_date", "due_date", "subtotal", "tax_amount", "total_amount", "balance_amount",
        "status", "created_at", "id",
    ],
    default_sort: "created_at",
    date_col: Some("invoice_date"),
    overdue: true,
};

static PURCHASE: Kind = Kind {
    table: "purchase_invoices",
    item_table: "purchase_invoice_items",
    tax_table: "purchase_invoice_item_taxes",
    party_col: "vendor_id",
    base: "purchase-invoices",
    prefix: "PI",
    has_type: false,
    spec: &PURCHASE_SPEC,
};

static SALES: Kind = Kind {
    table: "sales_invoices",
    item_table: "sales_invoice_items",
    tax_table: "sales_invoice_item_taxes",
    party_col: "customer_id",
    base: "sales-invoices",
    prefix: "SI",
    has_type: true,
    spec: &SALES_SPEC,
};

#[derive(Debug, Deserialize)]
struct InvoiceInput {
    #[serde(default)]
    invoice_number: Option<String>,
    invoice_date: String,
    due_date: String,
    #[serde(default)]
    customer_id: Option<i64>,
    #[serde(default)]
    vendor_id: Option<i64>,
    #[serde(default)]
    warehouse_id: Option<i64>,
    #[serde(default)]
    payment_terms: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default = "default_type")]
    r#type: String,
    items: Vec<ItemInput>,
}

fn default_type() -> String {
    "product".to_string()
}

fn validate(kind: &Kind, input: &InvoiceInput) -> Result<i64, AppError> {
    validate_items(&input.items)?;
    if !matches!(input.r#type.as_str(), "product" | "service") {
        return Err(AppError::validation("type must be product or service"));
    }
    let party = if kind.party_col == "vendor_id" { input.vendor_id } else { input.customer_id };
    party.ok_or_else(|| AppError::validation(format!("{} is required", kind.party_col)))
}

pub(crate) fn routes() -> Router<ErpState> {
    Router::new()
        .merge(kind_routes("/api/v1/purchase-invoices", &PURCHASE))
        .merge(kind_routes("/api/v1/sales-invoices", &SALES))
}

macro_rules! handler_mod {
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
                Json(input): Json<InvoiceInput>,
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

            pub async fn update(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
                Json(input): Json<InvoiceInput>,
            ) -> Result<Response, Response> {
                update_impl(&state, &actor, id, input, $kind).await
            }

            pub async fn destroy(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                destroy_impl(&state, &actor, id, $kind).await
            }

            pub async fn post_invoice(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                post_impl(&state, &actor, id, $kind).await
            }

            pub async fn print_invoice(
                State(state): State<ErpState>,
                Extension(actor): Extension<AuthenticatedActor>,
                Path(id): Path<i64>,
            ) -> Result<Response, Response> {
                print_impl(&state, &actor, id, $kind).await
            }
        }
    };
}

handler_mod!(purchase_handlers, &PURCHASE);
handler_mod!(sales_handlers, &SALES);

fn kind_routes(
    base: &'static str,
    _kind: &'static Kind,
) -> Router<ErpState> {
    if base.ends_with("purchase-invoices") {
        Router::new()
            .route(base, get(purchase_handlers::list).post(purchase_handlers::create))
            .route(
                "/api/v1/purchase-invoices/{id}",
                get(purchase_handlers::show).put(purchase_handlers::update).delete(purchase_handlers::destroy),
            )
            .route("/api/v1/purchase-invoices/{id}/post", post(purchase_handlers::post_invoice))
            .route("/api/v1/purchase-invoices/{id}/print", get(purchase_handlers::print_invoice))
    } else {
        Router::new()
            .route(base, get(sales_handlers::list).post(sales_handlers::create))
            .route(
                "/api/v1/sales-invoices/{id}",
                get(sales_handlers::show).put(sales_handlers::update).delete(sales_handlers::destroy),
            )
            .route("/api/v1/sales-invoices/{id}/post", post(sales_handlers::post_invoice))
            .route("/api/v1/sales-invoices/{id}/print", get(sales_handlers::print_invoice))
    }
}

async fn list_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let manage = format!("manage-{}", kind.base);
    let any = format!("manage-any-{}", kind.base);
    let own = format!("manage-own-{}", kind.base);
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
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let view = format!("view-{}", kind.base);
    let any = format!("manage-any-{}", kind.base);
    let own = format!("manage-own-{}", kind.base);
    require_cap(state, actor, &view, &uri).or_else(|_| require_cap(state, actor, &format!("manage-{}", kind.base), &uri))?;
    let scope = scope_for(state, actor, &view, &any, &own, &uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(doc) = fetch_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols).await? else {
                    return Ok(None);
                };
                Ok(Some(attach_children(tx, doc, "invoice_id", kind.item_table, kind.tax_table).await?))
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
    input: InvoiceInput,
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    require_cap(state, actor, &format!("create-{}", kind.base), &uri)?;
    let party_id = validate(kind, &input).map_err(|e| err_response(&e, &uri))?;
    let totals = Totals::compute(&input.items);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let number = match input.invoice_number.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(v) => v.to_string(),
                    None => next_number(tx, kind.table, "invoice_number", kind.prefix).await?,
                };
                let warehouse_id = if kind.has_type && input.r#type == "service" { None } else { input.warehouse_id };
                let id: i64 = if kind.has_type {
                    sqlx::query_scalar(
                        "INSERT INTO sales_invoices (invoice_number, invoice_date, due_date, customer_id, warehouse_id, type, payment_terms, notes, subtotal, tax_amount, discount_amount, total_amount, paid_amount, balance_amount, status, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1,$2::date,$3::date,$4,$5,$6,$7,$8,$9,$10,$11,$12,0,$12,'draft',$13,$14,now(),now()) RETURNING id",
                    )
                    .bind(&number)
                    .bind(&input.invoice_date)
                    .bind(&input.due_date)
                    .bind(party_id)
                    .bind(warehouse_id)
                    .bind(&input.r#type)
                    .bind(&input.payment_terms)
                    .bind(&input.notes)
                    .bind(totals.subtotal)
                    .bind(totals.tax_amount)
                    .bind(totals.discount_amount)
                    .bind(totals.total_amount)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                } else {
                    sqlx::query_scalar(
                        "INSERT INTO purchase_invoices (invoice_number, invoice_date, due_date, vendor_id, warehouse_id, payment_terms, notes, subtotal, tax_amount, discount_amount, total_amount, paid_amount, debit_note_applied, balance_amount, status, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1,$2::date,$3::date,$4,$5,$6,$7,$8,$9,$10,$11,0,0,$11,'draft',$12,$13,now(),now()) RETURNING id",
                    )
                    .bind(&number)
                    .bind(&input.invoice_date)
                    .bind(&input.due_date)
                    .bind(party_id)
                    .bind(warehouse_id)
                    .bind(&input.payment_terms)
                    .bind(&input.notes)
                    .bind(totals.subtotal)
                    .bind(totals.tax_amount)
                    .bind(totals.discount_amount)
                    .bind(totals.total_amount)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                };
                insert_items(tx, "invoice_id", id, kind.item_table, kind.tax_table, &input.items).await?;
                audit_emit(tx, &actor, &format!("{}.created", kind.base), &format!("inventory.{}", kind.base), id, json!({
                    "invoice_number": number, "total_amount": totals.total_amount
                })).await?;
                let doc: Value = sqlx::query_scalar(&format!("SELECT to_jsonb(t) FROM {} t WHERE id = $1", kind.table))
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "invoice_id", kind.item_table, kind.tax_table).await
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    input: InvoiceInput,
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let uri_c = uri.clone();
    let edit = format!("edit-{}", kind.base);
    let any = format!("manage-any-{}", kind.base);
    let own = format!("manage-own-{}", kind.base);
    require_cap(state, actor, &edit, &uri_c)?;
    let party_id = validate(kind, &input).map_err(|e| err_response(&e, &uri_c))?;
    let scope = scope_for(state, actor, &edit, &any, &own, &uri_c)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() != Some("draft") {
                    return Err(AppError::conflict("only draft invoices can be updated"));
                }
                let totals = Totals::compute(&input.items);
                let warehouse_id = if kind.has_type && input.r#type == "service" { None } else { input.warehouse_id };
                if kind.has_type {
                    sqlx::query(
                        "UPDATE sales_invoices SET invoice_date=$1::date, due_date=$2::date, customer_id=$3, warehouse_id=$4, type=$5, payment_terms=$6, notes=$7, subtotal=$8, tax_amount=$9, discount_amount=$10, total_amount=$11, balance_amount=$11, updated_at=now() WHERE id=$12 AND created_by=$13",
                    )
                    .bind(&input.invoice_date).bind(&input.due_date).bind(party_id).bind(warehouse_id).bind(&input.r#type)
                    .bind(&input.payment_terms).bind(&input.notes).bind(totals.subtotal).bind(totals.tax_amount)
                    .bind(totals.discount_amount).bind(totals.total_amount).bind(id).bind(actor.company_id)
                    .execute(&mut **tx).await.map_err(pg)?;
                } else {
                    sqlx::query(
                        "UPDATE purchase_invoices SET invoice_date=$1::date, due_date=$2::date, vendor_id=$3, warehouse_id=$4, payment_terms=$5, notes=$6, subtotal=$7, tax_amount=$8, discount_amount=$9, total_amount=$10, balance_amount=$10, updated_at=now() WHERE id=$11 AND created_by=$12",
                    )
                    .bind(&input.invoice_date).bind(&input.due_date).bind(party_id).bind(warehouse_id)
                    .bind(&input.payment_terms).bind(&input.notes).bind(totals.subtotal).bind(totals.tax_amount)
                    .bind(totals.discount_amount).bind(totals.total_amount).bind(id).bind(actor.company_id)
                    .execute(&mut **tx).await.map_err(pg)?;
                }
                sqlx::query(&format!("DELETE FROM {} WHERE invoice_id = $1", kind.item_table))
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                insert_items(tx, "invoice_id", id, kind.item_table, kind.tax_table, &input.items).await?;
                audit_emit(tx, &actor, &format!("{}.updated", kind.base), &format!("inventory.{}", kind.base), id, json!({"total_amount": totals.total_amount})).await?;
                let doc: Value = sqlx::query_scalar(&format!("SELECT to_jsonb(t) FROM {} t WHERE id = $1", kind.table))
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "invoice_id", kind.item_table, kind.tax_table).await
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
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}", kind.base);
    let uri_c = uri.clone();
    let delete = format!("delete-{}", kind.base);
    let any = format!("manage-any-{}", kind.base);
    let own = format!("manage-own-{}", kind.base);
    require_cap(state, actor, &delete, &uri_c)?;
    let scope = scope_for(state, actor, &delete, &any, &own, &uri_c)?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() == Some("posted") {
                    return Err(AppError::conflict("cannot delete posted invoice"));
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

async fn post_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}/{{id}}/post", kind.base);
    let uri_c = uri.clone();
    let post_perm = format!("post-{}", kind.base);
    let any = format!("manage-any-{}", kind.base);
    let own = format!("manage-own-{}", kind.base);
    require_cap(state, actor, &post_perm, &uri_c)?;
    let scope = scope_for(state, actor, &post_perm, &any, &own, &uri_c)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() != Some("draft") {
                    return Err(AppError::conflict("only draft invoices can be posted"));
                }
                let warehouse_id = existing["warehouse_id"].as_i64();
                if kind.has_type {
                    if existing["type"].as_str() == Some("product") {
                        let items: Vec<(i64, i32)> = sqlx::query_as(
                            "SELECT product_id, quantity FROM sales_invoice_items WHERE invoice_id = $1",
                        )
                        .bind(id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        for (product_id, quantity) in items {
                            adjust_stock(tx, warehouse_id, product_id, -(quantity as f64), false).await?;
                        }
                    }
                } else {
                    let items: Vec<(i64, i32)> = sqlx::query_as(
                        "SELECT product_id, quantity FROM purchase_invoice_items WHERE invoice_id = $1",
                    )
                    .bind(id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                    for (product_id, quantity) in items {
                        adjust_stock(tx, warehouse_id, product_id, quantity as f64, true).await?;
                    }
                }
                sqlx::query(&format!("UPDATE {} SET status = 'posted', updated_at = now() WHERE id = $1 AND created_by = $2", kind.table))
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, &format!("{}.posted", kind.base), &format!("inventory.{}", kind.base), id, json!({})).await?;
                let doc: Value = sqlx::query_scalar(&format!("SELECT to_jsonb(t) FROM {} t WHERE id = $1", kind.table))
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "invoice_id", kind.item_table, kind.tax_table).await
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn print_impl(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    kind: &'static Kind,
) -> Result<Response, Response> {
    let uri = format!("/api/v1/{}/{{id}}/print", kind.base);
    let uri_c = uri.clone();
    let print_perm = format!("print-{}", kind.base);
    let any = format!("manage-any-{}", kind.base);
    let own = format!("manage-own-{}", kind.base);
    require_cap(state, actor, &print_perm, &uri_c)?;
    let scope = scope_for(state, actor, &print_perm, &any, &own, &uri_c)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let doc = require_doc(tx, kind.table, id, &actor, scope, kind.spec.owner_cols, &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                let doc = attach_children(tx, doc, "invoice_id", kind.item_table, kind.tax_table).await?;
                let party_id = doc[kind.party_col].as_i64();
                let party_label = if kind.party_col == "vendor_id" { "vendor" } else { "customer" };
                let party: Option<Value> = sqlx::query_scalar("SELECT to_jsonb(u) FROM users u WHERE u.id = $1")
                    .bind(party_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                let warehouse: Option<Value> = match doc["warehouse_id"].as_i64() {
                    Some(wid) => sqlx::query_scalar("SELECT to_jsonb(w) FROM warehouses w WHERE w.id = $1 AND w.created_by = $2")
                        .bind(wid)
                        .bind(actor.company_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)?,
                    None => None,
                };
                let mut doc = doc;
                if let Some(obj) = doc.as_object_mut() {
                    obj.insert(party_label.to_string(), party.unwrap_or(Value::Null));
                    obj.insert("warehouse".to_string(), warehouse.unwrap_or(Value::Null));
                }
                Ok(doc)
            })
        })
        .await
        .map_err(|e| err_response(&e, &uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}
