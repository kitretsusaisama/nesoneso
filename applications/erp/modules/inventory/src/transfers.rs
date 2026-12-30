use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde::Deserialize;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::pg;
use erp_core_platform::state::ErpState;

use crate::{
    adjust_stock, audit_emit, err_response, fetch_doc, list_docs, require_cap, scope_for, show_doc, ListSpec,
};

static SPEC: ListSpec = ListSpec {
    table: "transfers",
    owner_cols: &["creator_id"],
    filters: &["from_warehouse", "to_warehouse", "product_id"],
    search_cols: &[],
    sortable: &["date", "quantity", "created_at", "id"],
    default_sort: "created_at",
    date_col: Some("date"),
    overdue: false,
};

#[derive(Debug, Deserialize)]
struct TransferInput {
    from_warehouse: i64,
    to_warehouse: i64,
    product_id: i64,
    quantity: f64,
    #[serde(default)]
    date: Option<String>,
}

fn validate(input: &TransferInput) -> Result<(), AppError> {
    if input.from_warehouse == input.to_warehouse {
        return Err(AppError::validation("from_warehouse and to_warehouse must differ"));
    }
    if input.product_id <= 0 || !input.quantity.is_finite() || input.quantity <= 0.0 {
        return Err(AppError::validation("product_id and a positive quantity are required"));
    }
    Ok(())
}

pub(crate) fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/transfers", get(list).post(create))
        .route("/api/v1/transfers/{id}", get(show).delete(destroy))
}

async fn list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let uri = "/api/v1/transfers";
    let scope = scope_for(&state, &actor, "manage-transfers", "manage-any-transfers", "manage-own-transfers", uri)?;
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
    show_doc(&state, &actor, id, "transfers", &["creator_id"], "/api/v1/transfers", None, "transfers", "manage-any-transfers", "manage-own-transfers").await
}

async fn create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<TransferInput>,
) -> Result<Response, Response> {
    let uri = "/api/v1/transfers";
    require_cap(&state, &actor, "create-transfers", uri)?;
    validate(&input).map_err(|e| err_response(&e, uri))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Value = sqlx::query_scalar(
                    "INSERT INTO transfers (from_warehouse, to_warehouse, product_id, quantity, date, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,COALESCE($5::date, CURRENT_DATE),$6,$7,now(),now()) RETURNING to_jsonb(transfers)",
                )
                .bind(input.from_warehouse)
                .bind(input.to_warehouse)
                .bind(input.product_id)
                .bind(input.quantity)
                .bind(input.date.as_deref())
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                adjust_stock(tx, Some(input.from_warehouse), input.product_id, -input.quantity, false).await?;
                adjust_stock(tx, Some(input.to_warehouse), input.product_id, input.quantity, true).await?;
                let id = row.get("id").and_then(Value::as_i64).unwrap_or_default();
                audit_emit(tx, &actor, "transfer.created", "inventory.transfer", id, json!({
                    "product_id": input.product_id,
                    "from_warehouse": input.from_warehouse,
                    "to_warehouse": input.to_warehouse,
                    "quantity": input.quantity
                })).await?;
                Ok(row)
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
    let uri = "/api/v1/transfers";
    let scope = scope_for(&state, &actor, "delete-transfers", "manage-any-transfers", "manage-own-transfers", uri)?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(row) = fetch_doc(tx, "transfers", id, &actor, scope, &["creator_id"]).await? else {
                    return Err(AppError::not_found("record"));
                };
                let from_warehouse = row["from_warehouse"].as_i64();
                let to_warehouse = row["to_warehouse"].as_i64();
                let product_id = row["product_id"].as_i64().unwrap_or_default();
                let quantity = row["quantity"].as_f64().or_else(|| row["quantity"].as_str().and_then(|s| s.parse::<f64>().ok())).unwrap_or(0.0);
                adjust_stock(tx, from_warehouse, product_id, quantity, true).await?;
                adjust_stock(tx, to_warehouse, product_id, -quantity, false).await?;
                sqlx::query("DELETE FROM transfers WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                audit_emit(tx, &actor, "transfer.deleted", "inventory.transfer", id, json!({"product_id": product_id})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

