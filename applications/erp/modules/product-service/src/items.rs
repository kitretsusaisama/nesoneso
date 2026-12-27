use axum::extract::{Extension, Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::{FromRow, Postgres, Transaction};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::{emit_event, pg, require, require_any, validation_error, visibility, Visibility};

#[derive(Debug, Clone, FromRow)]
pub struct ItemCore {
    id: i64,
    name: String,
    sku: Option<String>,
    tax_ids: Option<Value>,
    category_id: Option<i64>,
    description: Option<String>,
    long_description: Option<String>,
    sale_price: Option<f64>,
    purchase_price: Option<f64>,
    unit: Option<String>,
    image: Option<String>,
    images: Option<Value>,
    #[sqlx(rename = "type")]
    item_type: Option<String>,
    is_active: bool,
    creator_id: Option<i64>,
    created_by: Option<i64>,
    created_at: Option<String>,
}

impl serde::Serialize for ItemCore {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("Item", 18)?;
        state.serialize_field("id", &self.id)?;
        state.serialize_field("name", &self.name)?;
        state.serialize_field("sku", &self.sku)?;
        state.serialize_field("tax_ids", &self.tax_ids)?;
        state.serialize_field("category_id", &self.category_id)?;
        state.serialize_field("description", &self.description)?;
        state.serialize_field("long_description", &self.long_description)?;
        state.serialize_field("sale_price", &self.sale_price)?;
        state.serialize_field("purchase_price", &self.purchase_price)?;
        state.serialize_field("unit", &self.unit)?;
        state.serialize_field("image", &self.image)?;
        state.serialize_field("images", &self.images)?;
        state.serialize_field("type", &self.item_type)?;
        state.serialize_field("is_active", &self.is_active)?;
        state.serialize_field("creator_id", &self.creator_id)?;
        state.serialize_field("created_by", &self.created_by)?;
        state.serialize_field("created_at", &self.created_at)?;
        state.end()
    }
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct StockView {
    pub warehouse_id: i64,
    pub warehouse_name: String,
    pub quantity: f64,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct TaxView {
    pub id: i64,
    pub tax_name: String,
    pub rate: f64,
}

#[derive(Debug, Serialize)]
pub struct ItemView {
    #[serde(flatten)]
    pub item: ItemCore,
    pub category_name: Option<String>,
    pub unit_name: Option<String>,
    pub total_quantity: f64,
    pub taxes: Vec<TaxView>,
    pub warehouse_stocks: Vec<StockView>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ItemInput {
    pub name: String,
    pub sku: String,
    pub tax_ids: Vec<i64>,
    pub category_id: i64,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub long_description: Option<String>,
    pub sale_price: f64,
    pub purchase_price: f64,
    pub unit: String,
    #[serde(default)]
    pub quantity: Option<i64>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub images: Option<Vec<String>>,
    #[serde(default)]
    pub warehouse_id: Option<i64>,
    #[serde(default, rename = "type")]
    pub item_type: Option<String>,
}

struct ValidatedItem {
    name: String,
    sku: String,
    tax_ids: Vec<i64>,
    category_id: i64,
    description: Option<String>,
    long_description: Option<String>,
    sale_price: f64,
    purchase_price: f64,
    unit: Option<String>,
    item_type: String,
    quantity: Option<i64>,
    image: Option<String>,
    images: Option<Value>,
    warehouse_id: Option<i64>,
}

fn basename(value: &str) -> String {
    value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .trim()
        .to_string()
}

fn field_error(message: &str, field: &str, detail: &str) -> AppError {
    let mut fields = Map::new();
    fields.insert(field.into(), json!(detail));
    validation_error(message, fields)
}

impl ItemInput {
    fn validate(&self) -> Result<ValidatedItem, AppError> {
        let mut fields = Map::new();
        let name = self.name.trim().to_string();
        let sku = self.sku.trim().to_string();
        if name.is_empty() || name.len() > 255 {
            fields.insert(
                "name".into(),
                json!("name is required and must be at most 255 characters"),
            );
        }
        if sku.is_empty() || sku.len() > 255 {
            fields.insert(
                "sku".into(),
                json!("sku is required and must be at most 255 characters"),
            );
        }
        let tax_ids: Vec<i64> = {
            let mut ids = self.tax_ids.clone();
            ids.sort_unstable();
            ids.dedup();
            ids
        };
        if tax_ids.is_empty() {
            fields.insert("tax_ids".into(), json!("tax_ids must be a non-empty array"));
        }
        if !self.sale_price.is_finite() || self.sale_price < 0.0 {
            fields.insert("sale_price".into(), json!("sale_price must be >= 0"));
        }
        if !self.purchase_price.is_finite() || self.purchase_price < 0.0 {
            fields.insert(
                "purchase_price".into(),
                json!("purchase_price must be >= 0"),
            );
        }
        let unit_raw = self.unit.trim();
        if unit_raw.is_empty() || unit_raw.len() > 255 {
            fields.insert("unit".into(), json!("unit is required"));
        }
        let item_type = self
            .item_type
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("product")
            .to_string();
        if item_type.len() > 255 {
            fields.insert("type".into(), json!("type must be at most 255 characters"));
        }
        if let Some(quantity) = self.quantity {
            if quantity < 0 {
                fields.insert("quantity".into(), json!("quantity must be >= 0"));
            }
        }
        let needs_stock = item_type != "service";
        if needs_stock {
            if self.quantity.is_none() {
                fields.insert(
                    "quantity".into(),
                    json!("quantity is required unless type is service"),
                );
            }
            if self.warehouse_id.is_none() {
                fields.insert(
                    "warehouse_id".into(),
                    json!("warehouse_id is required unless type is service"),
                );
            }
        }
        if !fields.is_empty() {
            return Err(validation_error(
                "product service item validation failed",
                fields,
            ));
        }
        let unit = if unit_raw.eq_ignore_ascii_case("none") {
            None
        } else {
            Some(unit_raw.to_string())
        };
        let image = self
            .image
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(basename);
        let images = self.images.as_ref().and_then(|list| {
            let names: Vec<Value> = list
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| Value::String(basename(s)))
                .collect();
            if names.is_empty() {
                None
            } else {
                Some(Value::Array(names))
            }
        });
        Ok(ValidatedItem {
            name,
            sku,
            tax_ids,
            category_id: self.category_id,
            description: self.description.clone(),
            long_description: self.long_description.clone(),
            sale_price: self.sale_price,
            purchase_price: self.purchase_price,
            unit,
            item_type,
            quantity: self.quantity,
            image,
            images,
            warehouse_id: self.warehouse_id,
        })
    }
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/product-service/items",
            get(list_items).post(create_item),
        )
        .route(
            "/api/v1/product-service/items/{id}",
            get(show_item).put(update_item).delete(delete_item),
        )
        .route(
            "/api/v1/product-service/stock",
            get(list_stock).post(adjust_stock),
        )
}

const ITEM_COLUMNS: &str = "id, name, sku, tax_ids, category_id, description, long_description, \
    sale_price::float8 AS sale_price, purchase_price::float8 AS purchase_price, unit, image, images, \
    \"type\", is_active, creator_id, created_by, created_at::text AS created_at";

struct ListParams {
    page: PageQuery,
    name: String,
    item_type: String,
    category_id: Option<i64>,
    is_active: Option<bool>,
    sort: String,
    direction: String,
    sku: String,
}

fn parse_list(raw: Option<&str>, default_sort: &str) -> Result<ListParams, AppError> {
    let pairs: Vec<(&str, &str)> = raw
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|part| part.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied())?;
    let get =
        |key: &str| -> Option<&str> { pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v) };
    let sort = match get("sort").unwrap_or(default_sort) {
        "name" => "name",
        "sku" => "sku",
        "sale_price" => "sale_price",
        "purchase_price" => "purchase_price",
        "created_at" => "created_at",
        "id" => "id",
        _ => default_sort,
    }
    .to_string();
    let direction = match get("direction")
        .unwrap_or("desc")
        .to_ascii_lowercase()
        .as_str()
    {
        "asc" => "ASC",
        _ => "DESC",
    }
    .to_string();
    let category_id = match get("category_id") {
        Some(v) if !v.is_empty() => Some(
            v.parse::<i64>()
                .map_err(|_| AppError::validation("category_id must be an integer"))?,
        ),
        _ => None,
    };
    let is_active = match get("is_active") {
        Some("1") | Some("true") | Some("on") => Some(true),
        Some("0") | Some("false") | Some("off") => Some(false),
        Some(v) if !v.is_empty() => {
            return Err(AppError::validation("is_active must be a boolean"))
        }
        _ => None,
    };
    Ok(ListParams {
        page,
        name: get("name").unwrap_or("").to_string(),
        item_type: get("type").unwrap_or("").to_string(),
        category_id,
        is_active,
        sort,
        direction,
        sku: get("sku").unwrap_or("").to_string(),
    })
}

async fn enrich(
    tx: &mut Transaction<'_, Postgres>,
    core: ItemCore,
    company_id: i64,
    include_taxes: bool,
) -> Result<ItemView, AppError> {
    let category_name: Option<String> = match core.category_id {
        Some(id) => sqlx::query_scalar(
            "SELECT name FROM product_service_categories WHERE id = $1 AND created_by = $2",
        )
        .bind(id)
        .bind(company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?,
        None => None,
    };
    let unit_name: Option<String> = match core.unit.as_deref().and_then(|s| s.parse::<i64>().ok()) {
        Some(id) => sqlx::query_scalar(
            "SELECT unit_name FROM product_service_units WHERE id = $1 AND created_by = $2",
        )
        .bind(id)
        .bind(company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?,
        None => None,
    };
    let stocks: Vec<StockView> = sqlx::query_as(
        "SELECT ws.warehouse_id, w.name AS warehouse_name, ws.quantity::float8 AS quantity \
         FROM warehouse_stocks ws \
         JOIN warehouses w ON w.id = ws.warehouse_id \
         WHERE ws.product_id = $1 \
         ORDER BY ws.warehouse_id",
    )
    .bind(core.id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let taxes: Vec<TaxView> = if include_taxes {
        let ids: Vec<i64> = core
            .tax_ids
            .clone()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        if ids.is_empty() {
            Vec::new()
        } else {
            sqlx::query_as(
                "SELECT id, tax_name, rate::float8 AS rate FROM product_service_taxes \
                 WHERE id = ANY($1) AND created_by = $2 ORDER BY id",
            )
            .bind(&ids)
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?
        }
    } else {
        Vec::new()
    };
    let total_quantity = stocks.iter().map(|s| s.quantity).sum();
    Ok(ItemView {
        item: core,
        category_name,
        unit_name,
        total_quantity,
        taxes,
        warehouse_stocks: stocks,
    })
}

async fn list_items(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    let snap = require(&state, &actor, "manage-product-service-item")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let own_only = match visibility(&snap, "product-service-item") {
        Visibility::Any => false,
        Visibility::Own => true,
        Visibility::None => {
            return Ok(Json(json!(Envelope::ok(Vec::<ItemView>::new()))));
        }
    };
    let params = parse_list(raw.as_deref(), "created_at")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let limit = params.page.limit() as i64;
    let offset = params.page.offset() as i64;
    let page_no = params.page.page;
    let per_page = params.page.per_page;
    let sort = params.sort.clone();
    let direction = params.direction.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let filter = "WHERE created_by = $1 AND ($2 = false OR creator_id = $3) \
                        AND ($4 = '' OR name ILIKE '%' || $4 || '%') \
                        AND ($5 = '' OR COALESCE(\"type\", '') = $5) \
                        AND ($6::bigint IS NULL OR category_id = $6) \
                        AND ($7::boolean IS NULL OR is_active = $7)";
                    let total: i64 = sqlx::query_scalar(&format!(
                        "SELECT count(*) FROM product_service_items {filter}"
                    ))
                    .bind(actor.company_id)
                    .bind(own_only)
                    .bind(actor.user.id)
                    .bind(&params.name)
                    .bind(&params.item_type)
                    .bind(params.category_id)
                    .bind(params.is_active)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let sql = format!(
                        "SELECT {ITEM_COLUMNS} FROM product_service_items {filter} \
                         ORDER BY {sort} {direction}, id DESC LIMIT $8 OFFSET $9"
                    );
                    let cores: Vec<ItemCore> = sqlx::query_as(&sql)
                        .bind(actor.company_id)
                        .bind(own_only)
                        .bind(actor.user.id)
                        .bind(&params.name)
                        .bind(&params.item_type)
                        .bind(params.category_id)
                        .bind(params.is_active)
                        .bind(limit)
                        .bind(offset)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                    let mut views = Vec::with_capacity(cores.len());
                    for core in cores {
                        views.push(enrich(tx, core, actor.company_id, false).await?);
                    }
                    Ok((views, total))
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let page = HttpPage::new(rows, page_no, per_page, Some(total as u64));
    let meta = page.meta();
    let envelope = Envelope::ok(page.items).with_meta(meta);
    Ok(Json(serde_json::to_value(envelope).map_err(|e| {
        problem_response(
            &AppError::internal(e.to_string()),
            Some("/api/v1/product-service/items"),
        )
    })?))
}

async fn validate_references(
    tx: &mut Transaction<'_, Postgres>,
    input: &ValidatedItem,
    company_id: i64,
) -> Result<(), AppError> {
    let category_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM product_service_categories WHERE id = $1 AND created_by = $2)",
    )
    .bind(input.category_id)
    .bind(company_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(pg)?;
    if !category_ok {
        return Err(field_error(
            "product service item validation failed",
            "category_id",
            "category_id does not exist",
        ));
    }
    let tax_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM product_service_taxes WHERE id = ANY($1) AND created_by = $2",
    )
    .bind(&input.tax_ids)
    .bind(company_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(pg)?;
    if tax_count != input.tax_ids.len() as i64 {
        return Err(field_error(
            "product service item validation failed",
            "tax_ids",
            "one or more tax_ids do not exist",
        ));
    }
    if let Some(warehouse_id) = input.warehouse_id {
        let warehouse_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM warehouses WHERE id = $1 AND created_by = $2)",
        )
        .bind(warehouse_id)
        .bind(company_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(pg)?;
        if !warehouse_ok {
            return Err(field_error(
                "product service item validation failed",
                "warehouse_id",
                "warehouse_id does not exist",
            ));
        }
    }
    Ok(())
}

async fn create_item(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<ItemInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "create-product-service-item")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let validated = input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let view = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    validate_references(tx, &validated, actor.company_id).await?;
                    let tax_value = json!(validated.tax_ids);
                    let core: ItemCore = sqlx::query_as(&format!(
                        "INSERT INTO product_service_items \
                         (name, sku, tax_ids, category_id, description, long_description, sale_price, \
                          purchase_price, unit, image, images, \"type\", is_active, creator_id, created_by) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7::float8::numeric, $8::float8::numeric, \
                                 $9, $10, $11, $12, true, $13, $14) \
                         RETURNING {ITEM_COLUMNS}"
                    ))
                    .bind(&validated.name)
                    .bind(&validated.sku)
                    .bind(tax_value)
                    .bind(validated.category_id)
                    .bind(&validated.description)
                    .bind(&validated.long_description)
                    .bind(validated.sale_price)
                    .bind(validated.purchase_price)
                    .bind(&validated.unit)
                    .bind(&validated.image)
                    .bind(&validated.images)
                    .bind(&validated.item_type)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if let (Some(warehouse_id), Some(quantity)) =
                        (validated.warehouse_id, validated.quantity)
                    {
                        sqlx::query(
                            "INSERT INTO warehouse_stocks (product_id, warehouse_id, quantity) \
                             VALUES ($1, $2, $3::float8::numeric)",
                        )
                        .bind(core.id)
                        .bind(warehouse_id)
                        .bind(quantity as f64)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    }
                    emit_event(
                        tx,
                        &actor,
                        "product-service.item.created",
                        "product_service_item",
                        &core.id.to_string(),
                        &json!({"name": core.name, "sku": core.sku}),
                    )
                    .await?;
                    enrich(tx, core, actor.company_id, false).await
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    Ok((StatusCode::CREATED, Json(json!(Envelope::ok(view)))).into_response())
}

async fn show_item(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    require_any(
        &state,
        &actor,
        &["view-product-service-item", "manage-product-service-item"],
    )
    .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let view = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let core: Option<ItemCore> = sqlx::query_as(&format!(
                        "SELECT {ITEM_COLUMNS} FROM product_service_items WHERE id = $1 AND created_by = $2"
                    ))
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let core = core.ok_or_else(|| AppError::not_found("product service item"))?;
                    enrich(tx, core, actor.company_id, true).await
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    Ok(Json(json!(Envelope::ok(view))).into_response())
}

async fn update_item(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<ItemInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "edit-product-service-item")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let validated = input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    let view = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let existing: Option<ItemCore> = sqlx::query_as(&format!(
                        "SELECT {ITEM_COLUMNS} FROM product_service_items WHERE id = $1 AND created_by = $2 FOR UPDATE"
                    ))
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let existing = existing.ok_or_else(|| AppError::not_found("product service item"))?;
                    validate_references(tx, &validated, actor.company_id).await?;
                    let image = if input.image.is_some() {
                        validated.image.clone()
                    } else {
                        existing.image.clone()
                    };
                    let images = if input.images.is_some() {
                        validated.images.clone()
                    } else {
                        existing.images.clone()
                    };
                    let tax_value = json!(validated.tax_ids);
                    let core: ItemCore = sqlx::query_as(&format!(
                        "UPDATE product_service_items SET \
                            name = $1, sku = $2, tax_ids = $3, category_id = $4, \
                            description = $5, long_description = $6, \
                            sale_price = $7::float8::numeric, purchase_price = $8::float8::numeric, \
                            unit = $9, image = $10, images = $11, \"type\" = $12 \
                         WHERE id = $13 AND created_by = $14 \
                         RETURNING {ITEM_COLUMNS}"
                    ))
                    .bind(&validated.name)
                    .bind(&validated.sku)
                    .bind(tax_value)
                    .bind(validated.category_id)
                    .bind(&validated.description)
                    .bind(&validated.long_description)
                    .bind(validated.sale_price)
                    .bind(validated.purchase_price)
                    .bind(&validated.unit)
                    .bind(&image)
                    .bind(&images)
                    .bind(&validated.item_type)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if let (Some(warehouse_id), Some(quantity)) =
                        (validated.warehouse_id, validated.quantity)
                    {
                        let existing_stock: Option<i64> = sqlx::query_scalar(
                            "SELECT id FROM warehouse_stocks WHERE product_id = $1 AND warehouse_id = $2 FOR UPDATE",
                        )
                        .bind(core.id)
                        .bind(warehouse_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)?;
                        if let Some(stock_id) = existing_stock {
                            sqlx::query(
                                "UPDATE warehouse_stocks SET quantity = $1::float8::numeric WHERE id = $2",
                            )
                            .bind(quantity as f64)
                            .bind(stock_id)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                        } else {
                            sqlx::query(
                                "INSERT INTO warehouse_stocks (product_id, warehouse_id, quantity) \
                                 VALUES ($1, $2, $3::float8::numeric)",
                            )
                            .bind(core.id)
                            .bind(warehouse_id)
                            .bind(quantity as f64)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                        }
                    }
                    emit_event(
                        tx,
                        &actor,
                        "product-service.item.updated",
                        "product_service_item",
                        &core.id.to_string(),
                        &json!({"name": core.name, "sku": core.sku}),
                    )
                    .await?;
                    enrich(tx, core, actor.company_id, false).await
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    Ok(Json(json!(Envelope::ok(view))).into_response())
}

async fn delete_item(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    require(&state, &actor, "delete-product-service-item")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let existing: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM product_service_items WHERE id = $1 AND created_by = $2 FOR UPDATE",
                    )
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let existing = existing.ok_or_else(|| AppError::not_found("product service item"))?;
                    sqlx::query("DELETE FROM warehouse_stocks WHERE product_id = $1")
                        .bind(existing)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    sqlx::query("DELETE FROM product_service_items WHERE id = $1")
                        .bind(existing)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    emit_event(
                        tx,
                        &actor,
                        "product-service.item.deleted",
                        "product_service_item",
                        &existing.to_string(),
                        &json!({}),
                    )
                    .await?;
                    Ok(())
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/items")))?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true})))).into_response())
}

async fn list_stock(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    require(&state, &actor, "manage-stock")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/stock")))?;
    let params = parse_list(raw.as_deref(), "created_at")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/stock")))?;
    let limit = params.page.limit() as i64;
    let offset = params.page.offset() as i64;
    let page_no = params.page.page;
    let per_page = params.page.per_page;
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let filter = "WHERE created_by = $1 AND COALESCE(\"type\", '') <> 'service' \
                        AND ($2 = '' OR name ILIKE '%' || $2 || '%') \
                        AND ($3 = '' OR COALESCE(sku, '') ILIKE '%' || $3 || '%')";
                    let total: i64 = sqlx::query_scalar(&format!(
                        "SELECT count(*) FROM product_service_items {filter}"
                    ))
                    .bind(actor.company_id)
                    .bind(&params.name)
                    .bind(&params.sku)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let sql = format!(
                        "SELECT {ITEM_COLUMNS} FROM product_service_items {filter} \
                         ORDER BY created_at DESC NULLS LAST, id DESC LIMIT $4 OFFSET $5"
                    );
                    let cores: Vec<ItemCore> = sqlx::query_as(&sql)
                        .bind(actor.company_id)
                        .bind(&params.name)
                        .bind(&params.sku)
                        .bind(limit)
                        .bind(offset)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                    let mut views = Vec::with_capacity(cores.len());
                    for core in cores {
                        views.push(enrich(tx, core, actor.company_id, false).await?);
                    }
                    Ok((views, total))
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/stock")))?;
    let page = HttpPage::new(rows, page_no, per_page, Some(total as u64));
    let meta = page.meta();
    let envelope = Envelope::ok(page.items).with_meta(meta);
    Ok(Json(serde_json::to_value(envelope).map_err(|e| {
        problem_response(
            &AppError::internal(e.to_string()),
            Some("/api/v1/product-service/stock"),
        )
    })?))
}

#[derive(Debug, Deserialize)]
pub struct StockAdjustInput {
    pub product_id: i64,
    pub warehouse_id: i64,
    pub quantity: f64,
}

#[derive(Debug, Serialize)]
struct StockOutcome {
    product_id: i64,
    warehouse_id: i64,
    quantity: f64,
}

async fn adjust_stock(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<StockAdjustInput>,
) -> Result<Response, Response> {
    require(&state, &actor, "create-stock")
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/stock")))?;
    if !input.quantity.is_finite() || input.quantity < 0.0 {
        return Err(problem_response(
            &field_error(
                "stock validation failed",
                "quantity",
                "quantity must be >= 0",
            ),
            Some("/api/v1/product-service/stock"),
        ));
    }
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, {
            let actor = actor.clone();
            move |tx| {
                Box::pin(async move {
                    let product_ok: bool = sqlx::query_scalar(
                        "SELECT EXISTS(SELECT 1 FROM product_service_items WHERE id = $1 AND created_by = $2)",
                    )
                    .bind(input.product_id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if !product_ok {
                        return Err(field_error(
                            "stock validation failed",
                            "product_id",
                            "product_id does not exist",
                        ));
                    }
                    let warehouse_ok: bool = sqlx::query_scalar(
                        "SELECT EXISTS(SELECT 1 FROM warehouses WHERE id = $1 AND created_by = $2)",
                    )
                    .bind(input.warehouse_id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if !warehouse_ok {
                        return Err(field_error(
                            "stock validation failed",
                            "warehouse_id",
                            "warehouse_id does not exist",
                        ));
                    }
                    let existing: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM warehouse_stocks WHERE product_id = $1 AND warehouse_id = $2 FOR UPDATE",
                    )
                    .bind(input.product_id)
                    .bind(input.warehouse_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let quantity = if let Some(stock_id) = existing {
                        sqlx::query_scalar(
                            "UPDATE warehouse_stocks SET quantity = quantity + $1::float8::numeric \
                             WHERE id = $2 RETURNING quantity::float8",
                        )
                        .bind(input.quantity)
                        .bind(stock_id)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                    } else {
                        sqlx::query_scalar(
                            "INSERT INTO warehouse_stocks (product_id, warehouse_id, quantity) \
                             VALUES ($1, $2, $3::float8::numeric) RETURNING quantity::float8",
                        )
                        .bind(input.product_id)
                        .bind(input.warehouse_id)
                        .bind(input.quantity)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                    };
                    emit_event(
                        tx,
                        &actor,
                        "product-service.stock.adjusted",
                        "warehouse_stock",
                        &format!("{}:{}", input.product_id, input.warehouse_id),
                        &json!({
                            "product_id": input.product_id,
                            "warehouse_id": input.warehouse_id,
                            "quantity": input.quantity,
                            "resulting_quantity": quantity,
                        }),
                    )
                    .await?;
                    Ok(StockOutcome {
                        product_id: input.product_id,
                        warehouse_id: input.warehouse_id,
                        quantity,
                    })
                })
            }
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/product-service/stock")))?;
    Ok(Json(json!(Envelope::ok(outcome))).into_response())
}
