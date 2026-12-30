use axum::extract::{Extension, Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use eghil_tokens::sha256_hex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;

use crate::audit::record_audit;
use crate::auth::AuthenticatedActor;
use crate::error::problem_response;
use crate::outbox::enqueue_outbox;
use crate::state::ErpState;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp warehouses: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Warehouse {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub city: String,
    pub zip_code: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub is_active: bool,
    pub creator_id: Option<i64>,
    pub created_by: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateWarehouse {
    pub name: String,
    pub address: String,
    pub city: String,
    pub zip_code: String,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

impl CreateWarehouse {
    fn validate(&self) -> Result<(), AppError> {
        let mut fields = serde_json::Map::new();
        if self.name.trim().is_empty() || self.name.len() > 255 {
            fields.insert(
                "name".into(),
                json!("name is required and must be at most 255 characters"),
            );
        }
        if self.address.trim().is_empty() {
            fields.insert("address".into(), json!("address is required"));
        }
        if self.city.trim().is_empty() || self.city.len() > 255 {
            fields.insert(
                "city".into(),
                json!("city is required and must be at most 255 characters"),
            );
        }
        if self.zip_code.trim().is_empty() || self.zip_code.len() > 64 {
            fields.insert(
                "zip_code".into(),
                json!("zip_code is required and must be at most 64 characters"),
            );
        }
        if let Some(email) = &self.email {
            if !email.trim().is_empty() && !email.contains('@') {
                fields.insert("email".into(), json!("email must be a valid address"));
            }
        }
        if !fields.is_empty() {
            return Err(AppError::validation("warehouse validation failed")
                .with_details(json!({"fields": Value::Object(fields)})));
        }
        Ok(())
    }
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/warehouses",
            get(list_warehouses).post(create_warehouse),
        )
        .route(
            "/api/v1/warehouses/{id}",
            get(show_warehouse).put(update_warehouse).delete(delete_warehouse),
        )
}

fn require_capability(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capability: &str,
) -> Result<(), AppError> {
    let snapshot = state
        .policy
        .snapshot(actor.principal_id, actor.tenant_id)
        .ok_or_else(|| AppError::denied("authorization snapshot missing"))?;
    if !snapshot.has_capability(capability) {
        return Err(AppError::denied(format!("missing capability {capability}")));
    }
    Ok(())
}

async fn list_warehouses(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    if let Err(err) = require_capability(&state, &actor, "warehouses.read") {
        return Err(problem_response(&err, Some("/api/v1/warehouses")));
    }
    let pairs = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|part| part.split_once('='));
    let page = PageQuery::from_pairs(pairs).map_err(|err| {
        let err: AppError = err.into();
        problem_response(&err, Some("/api/v1/warehouses"))
    })?;
    let limit = page.limit() as i64;
    let offset = page.offset() as i64;
    let (rows, total) = state
        .pool
        .with_tenant(
            actor.tenant_id,
            |tx| {
                Box::pin(async move {
                    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM warehouses")
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?;
                    let rows: Vec<Warehouse> = sqlx::query_as(
                        "SELECT id, name, address, city, zip_code, phone, email, is_active, creator_id, created_by \
                         FROM warehouses ORDER BY id ASC LIMIT $1 OFFSET $2",
                    )
                    .bind(limit)
                    .bind(offset)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                    Ok((rows, total))
                })
            },
        )
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/warehouses")))?;
    let http_page = HttpPage::new(rows, page.page, page.per_page, Some(total as u64));
    let meta = http_page.meta();
    let envelope = Envelope::ok(http_page.items).with_meta(meta);
    Ok(Json(serde_json::to_value(envelope).map_err(|err| {
        problem_response(
            &AppError::internal(err.to_string()),
            Some("/api/v1/warehouses"),
        )
    })?))
}

struct CreateOutcome {
    status: i32,
    body: Value,
}

async fn create_warehouse(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    headers: HeaderMap,
    Json(input): Json<CreateWarehouse>,
) -> Result<Response, Response> {
    if let Err(err) = require_capability(&state, &actor, "warehouses.create") {
        return Err(problem_response(&err, Some("/api/v1/warehouses")));
    }
    if let Err(err) = input.validate() {
        return Err(problem_response(&err, Some("/api/v1/warehouses")));
    }
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .map(str::to_string)
        .ok_or_else(|| {
            problem_response(
                &AppError::validation("Idempotency-Key header is required (1..=128 chars)"),
                Some("/api/v1/warehouses"),
            )
        })?;
    let request_hash = sha256_hex(&serde_json::to_string(&input).map_err(|err| {
        problem_response(
            &AppError::internal(err.to_string()),
            Some("/api/v1/warehouses"),
        )
    })?);
    let tenant = actor.tenant_id;
    let principal_uuid = *actor.principal_id.as_uuid();
    let user_id = actor.user.id;
    let company_id = actor.company_id;
    let pool = state.pool.clone();
    let outcome = pool
        .with_tenant(
            tenant,
            move |tx| {
                Box::pin(async move {
                    let reservation = sqlx::query(
                        "INSERT INTO erp_idempotency_keys (tenant_id, operation, key, request_hash) \
                         VALUES ($1, 'warehouses.create', $2, $3) ON CONFLICT DO NOTHING",
                    )
                    .bind(*tenant.as_uuid())
                    .bind(&key)
                    .bind(&request_hash)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if reservation.rows_affected() == 0 {
                        let existing: Option<(String, Option<i32>, Option<Value>)> = sqlx::query_as(
                            "SELECT request_hash, response_status, response_body FROM erp_idempotency_keys \
                             WHERE tenant_id = $1 AND operation = 'warehouses.create' AND key = $2",
                        )
                        .bind(*tenant.as_uuid())
                        .bind(&key)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)?;
                        let Some((stored_hash, status, body)) = existing else {
                            return Err(AppError::conflict(
                                "idempotency reservation disappeared",
                            ));
                        };
                        if stored_hash != request_hash {
                            return Err(AppError::conflict(
                                "idempotency key was used with a different request",
                            ));
                        }
                        let Some(status) = status else {
                            return Err(AppError::conflict("request is already in progress"));
                        };
                        return Ok(CreateOutcome {
                            status,
                            body: body.unwrap_or_else(|| json!({"ok": false})),
                        });
                    }
                    let row: Warehouse = sqlx::query_as(
                        "INSERT INTO warehouses (name, address, city, zip_code, phone, email, is_active, creator_id, created_by) \
                         VALUES ($1, $2, $3, $4, $5, $6, true, $7, $8) \
                         RETURNING id, name, address, city, zip_code, phone, email, is_active, creator_id, created_by",
                    )
                    .bind(input.name.trim())
                    .bind(input.address.trim())
                    .bind(input.city.trim())
                    .bind(input.zip_code.trim())
                    .bind(input.phone.as_deref().map(str::trim))
                    .bind(input.email.as_deref().map(str::trim))
                    .bind(Some(user_id))
                    .bind(company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let status = StatusCode::CREATED.as_u16() as i32;
                    let body = serde_json::to_value(Envelope::ok(&row))
                        .map_err(|e| AppError::internal(e.to_string()))?;
                    sqlx::query(
                        "UPDATE erp_idempotency_keys SET response_status = $1, response_body = $2 \
                         WHERE tenant_id = $3 AND operation = 'warehouses.create' AND key = $4",
                    )
                    .bind(status)
                    .bind(&body)
                    .bind(*tenant.as_uuid())
                    .bind(&key)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    record_audit(
                        tx,
                        tenant,
                        user_id,
                        principal_uuid,
                        "warehouse.created",
                        "warehouse",
                        &row.id.to_string(),
                        json!({"name": row.name}),
                    )
                    .await?;
                    enqueue_outbox(
                        tx,
                        tenant,
                        "warehouse.created",
                        "erp.warehouse",
                        json!({"warehouse_id": row.id, "name": row.name, "created_by": row.created_by}),
                    )
                    .await?;
                    Ok(CreateOutcome { status, body })
                })
            },
        )
        .await
        .map_err(|err| problem_response(&err, Some("/api/v1/warehouses")))?;
    let status = StatusCode::from_u16(outcome.status as u16).unwrap_or(StatusCode::OK);
    Ok((status, Json(outcome.body)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct UpdateWarehouse {
    pub name: Option<String>,
    pub address: Option<String>,
    pub city: Option<String>,
    pub zip_code: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub is_active: Option<bool>,
}

async fn show_warehouse(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = "/api/v1/warehouses/{id}";
    if let Err(err) = require_capability(&state, &actor, "warehouses.read") {
        return Err(problem_response(&err, Some(uri)));
    }
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT to_jsonb(t) FROM warehouses t WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|err| problem_response(&err, Some(uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("warehouse"), Some(uri))),
    }
}

async fn update_warehouse(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateWarehouse>,
) -> Result<Response, Response> {
    let uri = "/api/v1/warehouses/{id}";
    if let Err(err) = require_capability(&state, &actor, "warehouses.update") {
        return Err(problem_response(&err, Some(uri)));
    }
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing: Option<Warehouse> = sqlx::query_as(
                    "SELECT id, name, address, city, zip_code, phone, email, is_active, creator_id, created_by \
                     FROM warehouses WHERE id = $1 AND created_by = $2 FOR UPDATE",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(existing) = existing else {
                    return Err(AppError::not_found("warehouse"));
                };
                let merged = CreateWarehouse {
                    name: input.name.unwrap_or(existing.name),
                    address: input.address.unwrap_or(existing.address),
                    city: input.city.unwrap_or(existing.city),
                    zip_code: input.zip_code.unwrap_or(existing.zip_code),
                    phone: input.phone.or(existing.phone),
                    email: input.email.or(existing.email),
                };
                merged.validate()?;
                let row: Value = sqlx::query_scalar(
                    "UPDATE warehouses SET name = $1, address = $2, city = $3, zip_code = $4, phone = $5, email = $6, is_active = $7, updated_at = now() \
                     WHERE id = $8 AND created_by = $9 RETURNING to_jsonb(warehouses)",
                )
                .bind(merged.name.trim())
                .bind(merged.address.trim())
                .bind(merged.city.trim())
                .bind(merged.zip_code.trim())
                .bind(merged.phone.as_deref().map(str::trim))
                .bind(merged.email.as_deref().map(str::trim))
                .bind(input.is_active.unwrap_or(existing.is_active))
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                record_audit(
                    tx,
                    actor.tenant_id,
                    actor.user.id,
                    *actor.principal_id.as_uuid(),
                    "warehouse.updated",
                    "warehouse",
                    &id.to_string(),
                    json!({"name": merged.name}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|err| problem_response(&err, Some(uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_warehouse(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let uri = "/api/v1/warehouses/{id}";
    if let Err(err) = require_capability(&state, &actor, "warehouses.delete") {
        return Err(problem_response(&err, Some(uri)));
    }
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let affected = sqlx::query("DELETE FROM warehouses WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?
                    .rows_affected();
                if affected == 0 {
                    return Err(AppError::not_found("warehouse"));
                }
                record_audit(
                    tx,
                    actor.tenant_id,
                    actor.user.id,
                    *actor.principal_id.as_uuid(),
                    "warehouse.deleted",
                    "warehouse",
                    &id.to_string(),
                    json!({}),
                )
                .await?;
                Ok(())
            })
        })
        .await
        .map_err(|err| problem_response(&err, Some(uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}
