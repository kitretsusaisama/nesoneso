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
    attach_children, audit_emit, err_response, fetch_doc, insert_items, list_docs, next_number, require_cap,
    require_doc, scope_for, validate_items, ItemInput, ListSpec, Totals,
};

static SPEC: ListSpec = ListSpec {
    table: "sales_proposals",
    owner_cols: &["creator_id", "customer_id"],
    filters: &["customer_id", "warehouse_id"],
    search_cols: &["proposal_number"],
    sortable: &[
        "proposal_number", "proposal_date", "due_date", "subtotal", "tax_amount", "total_amount", "status",
        "created_at", "id",
    ],
    default_sort: "created_at",
    date_col: Some("proposal_date"),
    overdue: false,
};

#[derive(Debug, Deserialize)]
struct ProposalInput {
    #[serde(default)]
    proposal_number: Option<String>,
    #[serde(alias = "proposal_date")]
    invoice_date: String,
    due_date: String,
    customer_id: i64,
    #[serde(default)]
    warehouse_id: Option<i64>,
    #[serde(default)]
    payment_terms: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    items: Vec<ItemInput>,
}

fn validate(input: &ProposalInput) -> Result<(), AppError> {
    validate_items(&input.items)
}

pub(crate) fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/sales-proposals", get(list).post(create))
        .route(
            "/api/v1/sales-proposals/{id}",
            get(show).put(update).delete(destroy),
        )
        .route("/api/v1/sales-proposals/{id}/print", get(print_proposal))
        .route("/api/v1/sales-proposals/{id}/sent", post(sent))
        .route("/api/v1/sales-proposals/{id}/accept", post(accept))
        .route("/api/v1/sales-proposals/{id}/reject", post(reject))
        .route("/api/v1/sales-proposals/{id}/convert-to-invoice", post(convert))
}

async fn list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals";
    let scope = scope_for(&state, &actor, "manage-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let body = list_docs(&state, &actor, raw.as_deref(), &SPEC, scope)
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(body).into_response())
}

async fn show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals";
    require_cap(&state, &actor, "view-sales-proposals", uri)
        .or_else(|_| require_cap(&state, &actor, "manage-sales-proposals", uri))?;
    let scope = scope_for(&state, &actor, "view-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(doc) = fetch_doc(tx, "sales_proposals", id, &actor, scope, &["creator_id", "customer_id"]).await? else {
                    return Ok(None);
                };
                Ok(Some(attach_children(tx, doc, "proposal_id", "sales_proposal_items", "sales_proposal_item_taxes").await?))
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    match row {
        Some(doc) => Ok(Json(json!(Envelope::ok(doc))).into_response()),
        None => Err(err_response(&AppError::not_found("record"), uri)),
    }
}

async fn create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<ProposalInput>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals";
    require_cap(&state, &actor, "create-sales-proposals", uri)?;
    validate(&input).map_err(|e| err_response(&e, uri))?;
    let totals = Totals::compute(&input.items);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let number = match input.proposal_number.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(v) => v.to_string(),
                    None => next_number(tx, "sales_proposals", "proposal_number", "SP").await?,
                };
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO sales_proposals (proposal_number, proposal_date, due_date, customer_id, warehouse_id, payment_terms, notes, subtotal, tax_amount, discount_amount, total_amount, status, converted_to_invoice, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2::date,$3::date,$4,$5,$6,$7,$8,$9,$10,$11,'draft',false,$12,$13,now(),now()) RETURNING id",
                )
                .bind(&number)
                .bind(&input.invoice_date)
                .bind(&input.due_date)
                .bind(input.customer_id)
                .bind(input.warehouse_id)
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
                .map_err(pg)?;
                insert_items(tx, "proposal_id", id, "sales_proposal_items", "sales_proposal_item_taxes", &input.items).await?;
                audit_emit(tx, &actor, "sales-proposals.created", "inventory.sales_proposal", id, json!({
                    "proposal_number": number, "total_amount": totals.total_amount
                })).await?;
                let doc: Value = sqlx::query_scalar("SELECT to_jsonb(t) FROM sales_proposals t WHERE id = $1")
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "proposal_id", "sales_proposal_items", "sales_proposal_item_taxes").await
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<ProposalInput>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals";
    require_cap(&state, &actor, "edit-sales-proposals", uri)?;
    validate(&input).map_err(|e| err_response(&e, uri))?;
    let scope = scope_for(&state, &actor, "edit-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, "sales_proposals", id, &actor, scope, &["creator_id", "customer_id"], uri)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["converted_to_invoice"].as_bool() == Some(true) {
                    return Err(AppError::conflict("cannot update converted proposal"));
                }
                let totals = Totals::compute(&input.items);
                sqlx::query(
                    "UPDATE sales_proposals SET proposal_date=$1::date, due_date=$2::date, customer_id=$3, warehouse_id=$4, payment_terms=$5, notes=$6, subtotal=$7, tax_amount=$8, discount_amount=$9, total_amount=$10, updated_at=now() WHERE id=$11 AND created_by=$12",
                )
                .bind(&input.invoice_date).bind(&input.due_date).bind(input.customer_id).bind(input.warehouse_id)
                .bind(&input.payment_terms).bind(&input.notes).bind(totals.subtotal).bind(totals.tax_amount)
                .bind(totals.discount_amount).bind(totals.total_amount).bind(id).bind(actor.company_id)
                .execute(&mut **tx).await.map_err(pg)?;
                sqlx::query("DELETE FROM sales_proposal_items WHERE proposal_id = $1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                insert_items(tx, "proposal_id", id, "sales_proposal_items", "sales_proposal_item_taxes", &input.items).await?;
                audit_emit(tx, &actor, "sales-proposals.updated", "inventory.sales_proposal", id, json!({"total_amount": totals.total_amount})).await?;
                let doc: Value = sqlx::query_scalar("SELECT to_jsonb(t) FROM sales_proposals t WHERE id = $1")
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                attach_children(tx, doc, "proposal_id", "sales_proposal_items", "sales_proposal_item_taxes").await
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn destroy(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals";
    require_cap(&state, &actor, "delete-sales-proposals", uri)?;
    let scope = scope_for(&state, &actor, "delete-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, "sales_proposals", id, &actor, scope, &["creator_id", "customer_id"], uri)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["converted_to_invoice"].as_bool() == Some(true) {
                    return Err(AppError::conflict("cannot delete converted proposal"));
                }
                sqlx::query("DELETE FROM sales_proposals WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, "sales-proposals.deleted", "inventory.sales_proposal", id, json!({})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn transition(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    permission: &str,
    from: &'static str,
    to: &'static str,
    uri: &str,
) -> Result<Response, Response> {
    require_cap(state, actor, permission, uri)?;
    let scope = scope_for(state, actor, permission, "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let actor = actor.clone();
    let uri_c = uri.to_string();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = require_doc(tx, "sales_proposals", id, &actor, scope, &["creator_id", "customer_id"], &uri_c)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if existing["status"].as_str() != Some(from) {
                    return Err(AppError::conflict(format!("only {from} proposals can transition to {to}")));
                }
                sqlx::query("UPDATE sales_proposals SET status = $1, updated_at = now() WHERE id = $2 AND created_by = $3")
                    .bind(to)
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, &format!("sales-proposals.{to}"), "inventory.sales_proposal", id, json!({"status": to})).await?;
                let doc: Value = sqlx::query_scalar("SELECT to_jsonb(t) FROM sales_proposals t WHERE id = $1")
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(doc)
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn sent(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    transition(&state, &actor, id, "sent-sales-proposals", "draft", "sent", "/api/v1/sales-proposals/{id}/sent").await
}

async fn accept(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    transition(&state, &actor, id, "accept-sales-proposals", "sent", "accepted", "/api/v1/sales-proposals/{id}/accept").await
}

async fn reject(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    transition(&state, &actor, id, "reject-sales-proposals", "sent", "rejected", "/api/v1/sales-proposals/{id}/reject").await
}

async fn convert(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals/{id}/convert-to-invoice";
    require_cap(&state, &actor, "convert-sales-proposals", uri)?;
    let scope = scope_for(&state, &actor, "convert-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let proposal = require_doc(tx, "sales_proposals", id, &actor, scope, &["creator_id", "customer_id"], uri)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                if proposal["status"].as_str() != Some("accepted") {
                    return Err(AppError::conflict("only accepted proposals can be converted to invoice"));
                }
                if proposal["converted_to_invoice"].as_bool() == Some(true) {
                    return Err(AppError::conflict("proposal already converted to invoice"));
                }
                let number = next_number(tx, "sales_invoices", "invoice_number", "SI").await?;
                let invoice_id: i64 = sqlx::query_scalar(
                    "INSERT INTO sales_invoices (invoice_number, invoice_date, due_date, customer_id, warehouse_id, type, payment_terms, notes, subtotal, tax_amount, discount_amount, total_amount, paid_amount, balance_amount, status, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, CURRENT_DATE, $2::date, $3, COALESCE($4, 1), 'product', $5, $6, $7, $8, $9, $10, 0, $10, 'draft', $11, $12, now(), now()) RETURNING id",
                )
                .bind(&number)
                .bind(proposal["due_date"].as_str())
                .bind(proposal["customer_id"].as_i64())
                .bind(proposal["warehouse_id"].as_i64())
                .bind(proposal["payment_terms"].as_str())
                .bind(proposal["notes"].as_str())
                .bind(proposal["subtotal"].as_f64())
                .bind(proposal["tax_amount"].as_f64())
                .bind(proposal["discount_amount"].as_f64())
                .bind(proposal["total_amount"].as_f64())
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let items: Vec<Value> = sqlx::query_scalar(
                    "SELECT to_jsonb(i) || jsonb_build_object('taxes', COALESCE((SELECT jsonb_agg(to_jsonb(x) ORDER BY x.id) FROM sales_proposal_item_taxes x WHERE x.item_id = i.id), '[]'::jsonb)) \
                     FROM sales_proposal_items i WHERE i.proposal_id = $1 ORDER BY i.id",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                for item in items {
                    let new_item_id: i64 = sqlx::query_scalar(
                        "INSERT INTO sales_invoice_items (invoice_id, product_id, quantity, unit_price, discount_percentage, discount_amount, tax_percentage, tax_amount, total_amount, created_at, updated_at) \
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,now(),now()) RETURNING id",
                    )
                    .bind(invoice_id)
                    .bind(item["product_id"].as_i64())
                    .bind(item["quantity"].as_i64())
                    .bind(item["unit_price"].as_f64())
                    .bind(item["discount_percentage"].as_f64())
                    .bind(item["discount_amount"].as_f64())
                    .bind(item["tax_percentage"].as_f64())
                    .bind(item["tax_amount"].as_f64())
                    .bind(item["total_amount"].as_f64())
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if let Some(taxes) = item["taxes"].as_array() {
                        for tax in taxes {
                            sqlx::query("INSERT INTO sales_invoice_item_taxes (item_id, tax_name, tax_rate, created_at, updated_at) VALUES ($1,$2,$3,now(),now())")
                                .bind(new_item_id)
                                .bind(tax["tax_name"].as_str())
                                .bind(tax["tax_rate"].as_f64())
                                .execute(&mut **tx)
                                .await
                                .map_err(pg)?;
                        }
                    }
                }
                sqlx::query("UPDATE sales_proposals SET converted_to_invoice = true, invoice_id = $1, updated_at = now() WHERE id = $2 AND created_by = $3")
                    .bind(invoice_id)
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, "sales-proposals.converted", "inventory.sales_proposal", id, json!({"invoice_id": invoice_id})).await?;
                let invoice: Value = sqlx::query_scalar("SELECT to_jsonb(t) FROM sales_invoices t WHERE id = $1")
                    .bind(invoice_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let invoice = attach_children(tx, invoice, "invoice_id", "sales_invoice_items", "sales_invoice_item_taxes").await?;
                Ok(invoice)
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn print_proposal(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = "/api/v1/sales-proposals/{id}/print";
    require_cap(&state, &actor, "print-sales-proposals", uri)?;
    let scope = scope_for(&state, &actor, "print-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", uri)?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let doc = require_doc(tx, "sales_proposals", id, &actor, scope, &["creator_id", "customer_id"], uri)
                    .await
                    .map_err(|_| AppError::not_found("record"))?;
                let doc = attach_children(tx, doc, "proposal_id", "sales_proposal_items", "sales_proposal_item_taxes").await?;
                let customer: Option<Value> = sqlx::query_scalar("SELECT to_jsonb(u) FROM users u WHERE u.id = $1")
                    .bind(doc["customer_id"].as_i64())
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
                    obj.insert("customer".to_string(), customer.unwrap_or(Value::Null));
                    obj.insert("warehouse".to_string(), warehouse.unwrap_or(Value::Null));
                }
                Ok(doc)
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}
