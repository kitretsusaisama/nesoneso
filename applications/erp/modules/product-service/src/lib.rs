#![allow(clippy::result_large_err)]

pub mod items;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use eghil_framework::eghil_policy::AccessSnapshot;
use eghil_framework::{AppError, PolicyEngine};
use eghil_http::Envelope;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;

use erp_core_platform::audit::record_audit;
use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::error::problem_response;
use erp_core_platform::outbox::enqueue_outbox;
use erp_core_platform::state::ErpState;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp product-service: {e}"))
}

pub(crate) fn snapshot(
    policy: &PolicyEngine,
    actor: &AuthenticatedActor,
) -> Result<AccessSnapshot, AppError> {
    policy
        .snapshot(actor.principal_id, actor.tenant_id)
        .ok_or_else(|| AppError::denied("authorization snapshot missing"))
}

pub(crate) fn require(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capability: &str,
) -> Result<AccessSnapshot, AppError> {
    let snap = snapshot(&state.policy, actor)?;
    if !snap.has_capability(capability) {
        return Err(AppError::denied(format!("missing capability {capability}")));
    }
    Ok(snap)
}

pub(crate) fn require_any(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capabilities: &[&str],
) -> Result<AccessSnapshot, AppError> {
    let snap = snapshot(&state.policy, actor)?;
    if capabilities
        .iter()
        .any(|capability| snap.has_capability(capability))
    {
        Ok(snap)
    } else {
        Err(AppError::denied(format!(
            "missing one of capabilities {}",
            capabilities.join(", ")
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Visibility {
    Any,
    Own,
    None,
}

pub(crate) fn visibility(snap: &AccessSnapshot, base: &str) -> Visibility {
    if snap.has_capability(&format!("manage-any-{base}")) {
        Visibility::Any
    } else if snap.has_capability(&format!("manage-own-{base}")) {
        Visibility::Own
    } else {
        Visibility::None
    }
}

pub(crate) async fn emit_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &AuthenticatedActor,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    metadata: &Value,
) -> Result<(), AppError> {
    record_audit(
        tx,
        actor.tenant_id,
        actor.user.id,
        *actor.principal_id.as_uuid(),
        action,
        resource_type,
        resource_id,
        metadata.clone(),
    )
    .await?;
    enqueue_outbox(
        tx,
        actor.tenant_id,
        action,
        "erp.product-service",
        json!({
            "resource_type": resource_type,
            "resource_id": resource_id,
            "metadata": metadata,
        }),
    )
    .await?;
    Ok(())
}

pub(crate) fn validation_error(message: &str, fields: serde_json::Map<String, Value>) -> AppError {
    AppError::validation(message).with_details(json!({"fields": Value::Object(fields)}))
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(items::routes())
        .route(
            "/api/v1/product-service/item-categories",
            get(list_categories).post(create_category),
        )
        .route(
            "/api/v1/product-service/item-categories/{id}",
            axum::routing::put(update_category).delete(delete_category),
        )
        .route(
            "/api/v1/product-service/taxes",
            get(list_taxes).post(create_tax),
        )
        .route(
            "/api/v1/product-service/taxes/{id}",
            axum::routing::put(update_tax).delete(delete_tax),
        )
        .route(
            "/api/v1/product-service/units",
            get(list_units).post(create_unit),
        )
        .route(
            "/api/v1/product-service/units/{id}",
            axum::routing::put(update_unit).delete(delete_unit),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub creator_id: Option<i64>,
    pub created_by: Option<i64>,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CategoryInput {
    pub name: String,
    pub color: String,
}

impl CategoryInput {
    fn validate(&self) -> Result<(), AppError> {
        let mut fields = serde_json::Map::new();
        if self.name.trim().is_empty() || self.name.len() > 255 {
            fields.insert(
                "name".into(),
                json!("name is required and must be at most 255 characters"),
            );
        }
        if self.color.trim().is_empty() || self.color.len() > 7 {
            fields.insert(
                "color".into(),
                json!("color is required and must be at most 7 characters"),
            );
        }
        if fields.is_empty() {
            Ok(())
        } else {
            Err(validation_error("category validation failed", fields))
        }
    }
}

async fn list_categories(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Json<Value>, Response> {
    let snap = require(&state, &actor, "manage-product-service-categories")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    let own_only = match visibility(&snap, "product-service-categories") {
        Visibility::Any => false,
        Visibility::Own => true,
        Visibility::None => {
            return Ok(Json(json!(Envelope::ok(Vec::<Category>::new()))));
        }
    };
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, {
            move |tx| {
                Box::pin(async move {
                    let rows: Vec<Category> = sqlx::query_as(
                        "SELECT id, name, color, creator_id, created_by, created_at::text AS created_at \
                         FROM product_service_categories \
                         WHERE created_by = $1 AND ($2 = false OR creator_id = $3) \
                         ORDER BY created_at DESC NULLS LAST, id DESC",
                    )
                    .bind(actor.company_id)
                    .bind(own_only)
                    .bind(actor.user.id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                    Ok(rows)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    Ok(Json(json!(Envelope::ok(outcome))))
}

async fn create_category(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<CategoryInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "create-product-service-categories")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let row: Category = sqlx::query_as(
                        "INSERT INTO product_service_categories (name, color, creator_id, created_by) \
                         VALUES ($1, $2, $3, $4) \
                         RETURNING id, name, color, creator_id, created_by, created_at::text AS created_at",
                    )
                    .bind(input.name.trim())
                    .bind(input.color.trim())
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.category.created",
                        "product_service_category",
                        &row.id.to_string(),
                        &json!({"name": row.name, "color": row.color}),
                    )
                    .await?;
                    Ok(row)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    Ok((StatusCode::CREATED, Json(json!(Envelope::ok(row)))).into_response())
}

async fn update_category(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<CategoryInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "edit-product-service-categories")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let row: Option<Category> = sqlx::query_as(
                        "UPDATE product_service_categories SET name = $1, color = $2 \
                         WHERE id = $3 AND created_by = $4 \
                         RETURNING id, name, color, creator_id, created_by, created_at::text AS created_at",
                    )
                    .bind(input.name.trim())
                    .bind(input.color.trim())
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let row = row.ok_or_else(|| AppError::not_found("product service category"))?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.category.updated",
                        "product_service_category",
                        &row.id.to_string(),
                        &json!({"name": row.name, "color": row.color}),
                    )
                    .await?;
                    Ok(row)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_category(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    require(&state, &actor, "delete-product-service-categories")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let deleted: Option<i64> = sqlx::query_scalar(
                        "DELETE FROM product_service_categories WHERE id = $1 AND created_by = $2 RETURNING id",
                    )
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let deleted = deleted.ok_or_else(|| AppError::not_found("product service category"))?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.category.deleted",
                        "product_service_category",
                        &deleted.to_string(),
                        &json!({}),
                    )
                    .await?;
                    Ok(())
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/item-categories")))?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true})))).into_response())
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Tax {
    pub id: i64,
    pub tax_name: String,
    pub rate: f64,
    pub creator_id: Option<i64>,
    pub created_by: Option<i64>,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TaxInput {
    pub tax_name: String,
    pub rate: f64,
}

impl TaxInput {
    fn validate(&self) -> Result<(), AppError> {
        let mut fields = serde_json::Map::new();
        if self.tax_name.trim().is_empty() || self.tax_name.len() > 255 {
            fields.insert(
                "tax_name".into(),
                json!("tax_name is required and must be at most 255 characters"),
            );
        }
        if !self.rate.is_finite() || !(0.0..=100.0).contains(&self.rate) {
            fields.insert("rate".into(), json!("rate must be between 0 and 100"));
        }
        if fields.is_empty() {
            Ok(())
        } else {
            Err(validation_error("tax validation failed", fields))
        }
    }
}

async fn list_taxes(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Json<Value>, Response> {
    let snap = require(&state, &actor, "manage-product-service-taxes")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    let own_only = match visibility(&snap, "product-service-taxes") {
        Visibility::Any => false,
        Visibility::Own => true,
        Visibility::None => {
            return Ok(Json(json!(Envelope::ok(Vec::<Tax>::new()))));
        }
    };
    let rows: Vec<Tax> = state
        .pool
        .with_tenant(actor.tenant_id, {
            move |tx| {
                Box::pin(async move {
                    sqlx::query_as(
                        "SELECT id, tax_name, rate::float8 AS rate, creator_id, created_by, created_at::text AS created_at \
                         FROM product_service_taxes \
                         WHERE created_by = $1 AND ($2 = false OR creator_id = $3) \
                         ORDER BY created_at DESC NULLS LAST, id DESC",
                    )
                    .bind(actor.company_id)
                    .bind(own_only)
                    .bind(actor.user.id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    Ok(Json(json!(Envelope::ok(rows))))
}

async fn create_tax(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<TaxInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "create-product-service-taxes")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let row: Tax = sqlx::query_as(
                        "INSERT INTO product_service_taxes (tax_name, rate, creator_id, created_by) \
                         VALUES ($1, $2::float8::numeric, $3, $4) \
                         RETURNING id, tax_name, rate::float8 AS rate, creator_id, created_by, created_at::text AS created_at",
                    )
                    .bind(input.tax_name.trim())
                    .bind(input.rate)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.tax.created",
                        "product_service_tax",
                        &row.id.to_string(),
                        &json!({"tax_name": row.tax_name, "rate": row.rate}),
                    )
                    .await?;
                    Ok(row)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    Ok((StatusCode::CREATED, Json(json!(Envelope::ok(row)))).into_response())
}

async fn update_tax(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<TaxInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "edit-product-service-taxes")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let row: Option<Tax> = sqlx::query_as(
                        "UPDATE product_service_taxes SET tax_name = $1, rate = $2::float8::numeric \
                         WHERE id = $3 AND created_by = $4 \
                         RETURNING id, tax_name, rate::float8 AS rate, creator_id, created_by, created_at::text AS created_at",
                    )
                    .bind(input.tax_name.trim())
                    .bind(input.rate)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let row = row.ok_or_else(|| AppError::not_found("product service tax"))?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.tax.updated",
                        "product_service_tax",
                        &row.id.to_string(),
                        &json!({"tax_name": row.tax_name, "rate": row.rate}),
                    )
                    .await?;
                    Ok(row)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_tax(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    require(&state, &actor, "delete-product-service-taxes")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let deleted: Option<i64> = sqlx::query_scalar(
                        "DELETE FROM product_service_taxes WHERE id = $1 AND created_by = $2 RETURNING id",
                    )
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let deleted = deleted.ok_or_else(|| AppError::not_found("product service tax"))?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.tax.deleted",
                        "product_service_tax",
                        &deleted.to_string(),
                        &json!({}),
                    )
                    .await?;
                    Ok(())
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/taxes")))?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true})))).into_response())
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Unit {
    pub id: i64,
    pub unit_name: String,
    pub creator_id: Option<i64>,
    pub created_by: Option<i64>,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnitInput {
    pub unit_name: String,
}

impl UnitInput {
    fn validate(&self) -> Result<(), AppError> {
        let mut fields = serde_json::Map::new();
        if self.unit_name.trim().is_empty() || self.unit_name.len() > 255 {
            fields.insert(
                "unit_name".into(),
                json!("unit_name is required and must be at most 255 characters"),
            );
        }
        if fields.is_empty() {
            Ok(())
        } else {
            Err(validation_error("unit validation failed", fields))
        }
    }
}

async fn list_units(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Json<Value>, Response> {
    let snap = require(&state, &actor, "manage-product-service-units")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    let own_only = match visibility(&snap, "product-service-units") {
        Visibility::Any => false,
        Visibility::Own => true,
        Visibility::None => {
            return Ok(Json(json!(Envelope::ok(Vec::<Unit>::new()))));
        }
    };
    let rows: Vec<Unit> = state
        .pool
        .with_tenant(actor.tenant_id, {
            move |tx| {
                Box::pin(async move {
                    sqlx::query_as(
                        "SELECT id, unit_name, creator_id, created_by, created_at::text AS created_at \
                         FROM product_service_units \
                         WHERE created_by = $1 AND ($2 = false OR creator_id = $3) \
                         ORDER BY created_at DESC NULLS LAST, id DESC",
                    )
                    .bind(actor.company_id)
                    .bind(own_only)
                    .bind(actor.user.id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    Ok(Json(json!(Envelope::ok(rows))))
}

async fn create_unit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<UnitInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "create-product-service-units")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let row: Unit = sqlx::query_as(
                        "INSERT INTO product_service_units (unit_name, creator_id, created_by) \
                         VALUES ($1, $2, $3) \
                         RETURNING id, unit_name, creator_id, created_by, created_at::text AS created_at",
                    )
                    .bind(input.unit_name.trim())
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.unit.created",
                        "product_service_unit",
                        &row.id.to_string(),
                        &json!({"unit_name": row.unit_name}),
                    )
                    .await?;
                    Ok(row)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    Ok((StatusCode::CREATED, Json(json!(Envelope::ok(row)))).into_response())
}

async fn update_unit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<UnitInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "edit-product-service-units")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let row: Option<Unit> = sqlx::query_as(
                        "UPDATE product_service_units SET unit_name = $1 \
                         WHERE id = $2 AND created_by = $3 \
                         RETURNING id, unit_name, creator_id, created_by, created_at::text AS created_at",
                    )
                    .bind(input.unit_name.trim())
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let row = row.ok_or_else(|| AppError::not_found("product service unit"))?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.unit.updated",
                        "product_service_unit",
                        &row.id.to_string(),
                        &json!({"unit_name": row.unit_name}),
                    )
                    .await?;
                    Ok(row)
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_unit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    require(&state, &actor, "delete-product-service-units")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let deleted: Option<i64> = sqlx::query_scalar(
                        "DELETE FROM product_service_units WHERE id = $1 AND created_by = $2 RETURNING id",
                    )
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let deleted = deleted.ok_or_else(|| AppError::not_found("product service unit"))?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.unit.deleted",
                        "product_service_unit",
                        &deleted.to_string(),
                        &json!({}),
                    )
                    .await?;
                    Ok(())
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/units")))?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true})))).into_response())
}
