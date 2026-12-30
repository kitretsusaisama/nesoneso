#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, validation_error};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

fn valid_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3
        || parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
        || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    match (
        parts[0].parse::<i32>(),
        parts[1].parse::<u8>(),
        parts[2].parse::<u8>(),
    ) {
        (Ok(y), Ok(m), Ok(d)) => time::Month::try_from(m)
            .ok()
            .and_then(|month| time::Date::from_calendar_date(y, month, d).ok())
            .is_some(),
        _ => false,
    }
}

fn today() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    )
}

fn parse_id(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn parse_num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

async fn next_sale_number(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    company_id: i64,
) -> Result<String, AppError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos WHERE created_by = $1")
        .bind(company_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(pg)?;
    Ok(format!("#POS{:05}", count + 1))
}

async fn fetch_sale(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let sale: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT p.*, u.name AS customer_name, \
         u.email AS customer_email, w.name AS warehouse_name, u.avatar AS customer_avatar \
         FROM pos p LEFT JOIN users u ON u.id = p.customer_id \
         LEFT JOIN warehouses w ON w.id = p.warehouse_id \
         WHERE p.id = $1 AND p.created_by = $2) t",
    )
    .bind(id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(mut sale) = sale else {
        return Ok(None);
    };
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT i.*, pr.name AS product_name, pr.sku, \
         pr.image, i.price::float8 AS price, i.quantity::float8 AS quantity, \
         i.subtotal::float8 AS subtotal, i.tax_amount::float8 AS tax_amount, \
         i.total_amount::float8 AS total_amount \
         FROM pos_items i LEFT JOIN product_service_items pr ON pr.id = i.product_id \
         WHERE i.pos_id = $1 ORDER BY i.id) t",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let mut enriched = Vec::new();
    for mut item in items {
        let mut taxes = Vec::new();
        if let Some(ids) = item.get("tax_ids").and_then(Value::as_array) {
            for id_val in ids {
                if let Some(tax_id) = id_val.as_i64() {
                    if let Some(tax) = sqlx::query_scalar::<_, Value>(
                        "SELECT row_to_json(t) FROM (SELECT id, tax_name, rate::float8 AS rate \
                         FROM product_service_taxes WHERE id = $1 AND created_by = $2) t",
                    )
                    .bind(tax_id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                    {
                        taxes.push(tax);
                    }
                }
            }
        }
        if let Some(obj) = item.as_object_mut() {
            obj.insert("taxes".into(), Value::Array(taxes));
        }
        enriched.push(item);
    }
    let payment: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT pos_id, discount::float8 AS discount, \
         amount::float8 AS amount, discount_amount::float8 AS discount_amount \
         FROM pos_payments WHERE pos_id = $1 LIMIT 1) t",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let subtotal: f64 = enriched
        .iter()
        .filter_map(|i| i.get("subtotal").and_then(Value::as_f64))
        .sum();
    let tax_amount: f64 = enriched
        .iter()
        .filter_map(|i| i.get("tax_amount").and_then(Value::as_f64))
        .sum();
    let total_amount: f64 = enriched
        .iter()
        .filter_map(|i| i.get("total_amount").and_then(Value::as_f64))
        .sum();
    if let Some(obj) = sale.as_object_mut() {
        obj.insert("items".into(), Value::Array(enriched));
        obj.insert("payment".into(), payment.unwrap_or(Value::Null));
        obj.insert("subtotal".into(), json!(subtotal));
        obj.insert("tax_amount".into(), json!(tax_amount));
        obj.insert("total_amount".into(), json!(total_amount));
        let discount_amount = obj
            .get("payment")
            .and_then(|p| p.get("discount_amount"))
            .and_then(Value::as_f64)
            .unwrap_or(total_amount);
        obj.insert("discount_amount".into(), json!(discount_amount));
        obj.insert("total".into(), json!(discount_amount));
    }
    Ok(Some(sale))
}

async fn list_orders(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/orders";
    require(&state, &actor, "manage-pos-orders")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied()).map_err(|e| {
        let err: AppError = e.into();
        problem_response(&err, Some(err_uri))
    })?;
    let page_info = page.clone();
    let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let search = get("search").filter(|v| !v.is_empty()).map(str::to_string);
    let customer = get("customer").filter(|v| !v.is_empty()).map(str::to_string);
    let warehouse = get("warehouse").filter(|v| !v.is_empty()).map(str::to_string);
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut cq = QueryBuilder::new(
                    "SELECT COUNT(*) FROM pos p LEFT JOIN users u ON u.id = p.customer_id \
                     LEFT JOIN warehouses w ON w.id = p.warehouse_id WHERE p.created_by = ",
                );
                cq.push_bind(actor.company_id);
                if let Some(term) = &search {
                    cq.push(" AND (p.sale_number ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR COALESCE(u.name, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR COALESCE(w.name, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                if let Some(cust) = &customer {
                    cq.push(" AND u.name ILIKE ");
                    cq.push_bind(format!("%{cust}%"));
                }
                if let Some(wh) = &warehouse {
                    cq.push(" AND w.name ILIKE ");
                    cq.push_bind(format!("%{wh}%"));
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT p.*, u.name AS customer_name, \
                     u.email AS customer_email, w.name AS warehouse_name, \
                     COALESCE((SELECT discount_amount FROM pos_payments pay WHERE pay.pos_id = p.id LIMIT 1), 0)::float8 AS total, \
                     (SELECT COUNT(*) FROM pos_items pi WHERE pi.pos_id = p.id) AS items_count \
                     FROM pos p LEFT JOIN users u ON u.id = p.customer_id \
                     LEFT JOIN warehouses w ON w.id = p.warehouse_id WHERE p.created_by = ",
                );
                qb.push_bind(actor.company_id);
                if let Some(term) = &search {
                    qb.push(" AND (p.sale_number ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR COALESCE(u.name, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR COALESCE(w.name, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                if let Some(cust) = &customer {
                    qb.push(" AND u.name ILIKE ");
                    qb.push_bind(format!("%{cust}%"));
                }
                if let Some(wh) = &warehouse {
                    qb.push(" AND w.name ILIKE ");
                    qb.push_bind(format!("%{wh}%"));
                }
                qb.push(" ORDER BY p.created_at DESC NULLS LAST, p.id DESC LIMIT ");
                qb.push_bind(page.limit() as i64);
                qb.push(" OFFSET ");
                qb.push_bind(page.offset() as i64);
                qb.push(") t");
                let rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok((rows, total))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (rows, total) = outcome;
    let p = HttpPage::new(rows, page_info.page, page_info.per_page, Some(total as u64));
    let meta = p.meta();
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/products";
    require(&state, &actor, "create-pos").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let warehouse_id = get("warehouse_id")
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| {
            problem_response(
                &AppError::validation("warehouse_id is required"),
                Some(err_uri),
            )
        })?;
    let category_id = get("category_id")
        .filter(|v| !v.is_empty())
        .and_then(|v| v.parse::<i64>().ok());
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT p.id, p.name, p.sku, \
                     p.sale_price::float8 AS price, ws.quantity::float8 AS stock, \
                     c.name AS category, p.image, p.tax_ids FROM product_service_items p \
                     JOIN warehouse_stocks ws ON ws.product_id = p.id AND ws.warehouse_id = ",
                );
                qb.push_bind(warehouse_id);
                qb.push(
                    " LEFT JOIN product_service_categories c ON c.id = p.category_id \
                     WHERE p.created_by = ",
                );
                qb.push_bind(actor.company_id);
                qb.push(" AND p.is_active = true AND p.\"type\" != 'service' AND ws.quantity > 0");
                if let Some(cid) = category_id {
                    qb.push(" AND p.category_id = ");
                    qb.push_bind(cid);
                }
                qb.push(" ORDER BY p.name) t");
                let rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                let mut out = Vec::new();
                for mut row in rows {
                    let mut taxes = Vec::new();
                    if let Some(ids) = row.get("tax_ids").and_then(Value::as_array) {
                        for val in ids {
                            if let Some(tax_id) = val.as_i64() {
                                if let Some(tax) = sqlx::query_scalar::<_, Value>(
                                    "SELECT row_to_json(t) FROM (SELECT id, tax_name AS name, \
                                     rate::float8 AS rate FROM product_service_taxes \
                                     WHERE id = $1 AND created_by = $2) t",
                                )
                                .bind(tax_id)
                                .bind(actor.company_id)
                                .fetch_optional(&mut **tx)
                                .await
                                .map_err(pg)?
                                {
                                    taxes.push(tax);
                                }
                            }
                        }
                    }
                    if let Some(obj) = row.as_object_mut() {
                        obj.insert("taxes".into(), Value::Array(taxes));
                    }
                    out.push(row);
                }
                Ok(out)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn next_number(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/pos-number";
    require(&state, &actor, "create-pos").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let number = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { next_sale_number(tx, actor.company_id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"pos_number": number, "sale_number": number})))).into_response())
}

struct SaleItem {
    product_id: i64,
    quantity: f64,
    price: f64,
    tax_ids: Value,
    tax_amount: f64,
    subtotal: f64,
    total_amount: f64,
}

async fn store_sale(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/store";
    require(&state, &actor, "create-pos").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let mut fields = Map::new();
    let customer_id = match obj.get("customer_id") {
        None | Some(Value::Null) => None,
        Some(v) => match parse_id(v) {
            Some(id) => Some(id),
            None => {
                fields.insert("customer_id".into(), json!("customer_id must be an integer"));
                None
            }
        },
    };
    let warehouse_id = obj.get("warehouse_id").and_then(parse_id);
    if warehouse_id.is_none() {
        fields.insert("warehouse_id".into(), json!("warehouse_id is required"));
    }
    let pos_date = match obj.get("pos_date") {
        None | Some(Value::Null) => today(),
        Some(Value::String(s)) if valid_date(s) => s.clone(),
        Some(_) => {
            fields.insert("pos_date".into(), json!("pos_date must be YYYY-MM-DD"));
            today()
        }
    };
    let discount = match obj.get("discount") {
        None | Some(Value::Null) => 0.0,
        Some(v) => match parse_num(v) {
            Some(n) if n.is_finite() && n >= 0.0 => n,
            _ => {
                fields.insert("discount".into(), json!("discount must be a number >= 0"));
                0.0
            }
        },
    };
    let mut raw_items = Vec::new();
    match obj.get("items") {
        Some(Value::Array(items)) if !items.is_empty() => {
            for (index, raw) in items.iter().enumerate() {
                let Some(item) = raw.as_object() else {
                    fields.insert(format!("items.{index}"), json!("item must be an object"));
                    continue;
                };
                let product_id = item
                    .get("id")
                    .or_else(|| item.get("product_id"))
                    .and_then(parse_id);
                let quantity = item.get("quantity").and_then(parse_num);
                let price = item.get("price").and_then(parse_num);
                match (product_id, quantity, price) {
                    (Some(product_id), Some(quantity), Some(price))
                        if quantity >= 1.0 && price >= 0.0 =>
                    {
                        raw_items.push((product_id, quantity, price));
                    }
                    _ => {
                        fields.insert(
                            format!("items.{index}"),
                            json!("id/product_id, quantity (>= 1) and price (>= 0) are required"),
                        );
                    }
                }
            }
        }
        Some(Value::Array(_)) => {
            fields.insert("items".into(), json!("at least one item is required"));
        }
        Some(_) => {
            fields.insert("items".into(), json!("items must be an array"));
        }
        None => {
            fields.insert("items".into(), json!("items are required"));
        }
    }
    if !fields.is_empty() {
        return Err(problem_response(
            &validation_error("validation failed", fields),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let warehouse_exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM warehouses WHERE id = $1 AND created_by = $2",
                )
                .bind(warehouse_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if warehouse_exists.is_none() {
                    let mut fields = Map::new();
                    fields.insert(
                        "warehouse_id".into(),
                        json!("warehouse does not exist in this company"),
                    );
                    return Err(validation_error("validation failed", fields));
                }
                let mut items = Vec::new();
                let mut final_amount = 0.0;
                for (product_id, quantity, price) in raw_items {
                    let product: Option<(Value,)> = sqlx::query_as(
                        "SELECT tax_ids FROM product_service_items WHERE id = $1 AND created_by = $2",
                    )
                    .bind(product_id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let Some((tax_ids,)) = product else {
                        let mut fields = Map::new();
                        fields.insert(
                            format!("product.{product_id}"),
                            json!("product does not exist in this company"),
                        );
                        return Err(validation_error("validation failed", fields));
                    };
                    let subtotal = quantity * price;
                    let mut tax_rate = 0.0_f64;
                    if let Some(ids) = tax_ids.as_array() {
                        for val in ids {
                            if let Some(tax_id) = val.as_i64() {
                                if let Some(rate) = sqlx::query_scalar::<_, f64>(
                                    "SELECT COALESCE(SUM(rate), 0)::float8 FROM product_service_taxes \
                                     WHERE id = $1 AND created_by = $2",
                                )
                                .bind(tax_id)
                                .bind(actor.company_id)
                                .fetch_optional(&mut **tx)
                                .await
                                .map_err(pg)?
                                {
                                    tax_rate += rate;
                                }
                            }
                        }
                    }
                    let tax_amount = subtotal * tax_rate / 100.0;
                    let total_amount = subtotal + tax_amount;
                    final_amount += total_amount;
                    items.push(SaleItem {
                        product_id,
                        quantity,
                        price,
                        tax_ids,
                        tax_amount,
                        subtotal,
                        total_amount,
                    });
                }
                let sale_number = next_sale_number(tx, actor.company_id).await?;
                let sale_id: i64 = sqlx::query_scalar(
                    "INSERT INTO pos (sale_number, customer_id, warehouse_id, pos_date, status, \
                     creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4::date, 'completed', $5, $6, now(), now()) RETURNING id",
                )
                .bind(&sale_number)
                .bind(customer_id)
                .bind(warehouse_id)
                .bind(&pos_date)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                for item in &items {
                    sqlx::query(
                        "INSERT INTO pos_items (pos_id, product_id, quantity, price, subtotal, \
                         tax_ids, tax_amount, total_amount, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3::float8::numeric, $4::float8::numeric, $5::float8::numeric, \
                         $6::jsonb, $7::float8::numeric, $8::float8::numeric, $9, $10, now(), now())",
                    )
                    .bind(sale_id)
                    .bind(item.product_id)
                    .bind(item.quantity)
                    .bind(item.price)
                    .bind(item.subtotal)
                    .bind(&item.tax_ids)
                    .bind(item.tax_amount)
                    .bind(item.total_amount)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    // Decrement stock when stock row exists.
                    sqlx::query(
                        "UPDATE warehouse_stocks SET quantity = GREATEST(quantity - $1::float8::numeric, 0), \
                         updated_at = now() WHERE product_id = $2 AND warehouse_id = $3",
                    )
                    .bind(item.quantity)
                    .bind(item.product_id)
                    .bind(warehouse_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                let discount_amount = final_amount - discount;
                sqlx::query(
                    "INSERT INTO pos_payments (pos_id, discount, amount, discount_amount, \
                     creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2::float8::numeric, $3::float8::numeric, $4::float8::numeric, \
                     $5, $6, now(), now())",
                )
                .bind(sale_id)
                .bind(discount)
                .bind(final_amount)
                .bind(discount_amount)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_sale(tx, &actor, sale_id)
                    .await?
                    .ok_or_else(|| AppError::not_found("pos sale"))?;
                emit(
                    tx,
                    &actor,
                    "pos.sale.created",
                    "pos.sale",
                    &sale_id.to_string(),
                    &json!({"id": sale_id, "sale_number": sale_number}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn show_sale(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/orders";
    require(&state, &actor, "view-pos-orders").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_sale(tx, &actor, id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("pos sale"), Some(err_uri))),
    }
}

async fn dashboard(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/dashboard";
    require(&state, &actor, "manage-pos-dashboard")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total_sales: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM pos_payments WHERE created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let total_revenue: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(discount_amount), 0)::float8 FROM pos_payments WHERE created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let today_revenue: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(discount_amount), 0)::float8 FROM pos_payments \
                     WHERE created_by = $1 AND created_at::date = CURRENT_DATE",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let total_products: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM product_service_items WHERE created_by = $1 AND \"type\" != 'service'",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let recent_sales: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT p.*, u.name AS customer_name, \
                     w.name AS warehouse_name, COALESCE((SELECT discount_amount FROM pos_payments pay \
                     WHERE pay.pos_id = p.id LIMIT 1), 0)::float8 AS total FROM pos p \
                     LEFT JOIN users u ON u.id = p.customer_id LEFT JOIN warehouses w ON w.id = p.warehouse_id \
                     WHERE p.created_by = $1 ORDER BY p.created_at DESC NULLS LAST, p.id DESC LIMIT 5) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let top_products: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT ps.name, \
                     SUM(pi.quantity)::float8 AS total_quantity, \
                     SUM(pi.total_amount)::float8 AS total_revenue FROM pos_items pi \
                     JOIN pos p ON p.id = pi.pos_id JOIN product_service_items ps ON ps.id = pi.product_id \
                     WHERE p.created_by = $1 GROUP BY ps.name ORDER BY total_quantity DESC LIMIT 5) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(json!({
                    "today_sales": today_revenue,
                    "total_sales": total_sales,
                    "total_revenue": total_revenue,
                    "avg_transaction": if total_sales > 0 { total_revenue / total_sales as f64 } else { 0.0 },
                    "total_products": total_products,
                    "recent_sales": recent_sales,
                    "top_products": top_products,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn report_sales(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/reports/sales";
    require(&state, &actor, "manage-pos-reports")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied()).map_err(|e| {
        let err: AppError = e.into();
        problem_response(&err, Some(err_uri))
    })?;
    let page_info = page.clone();
    let actor = actor.clone();
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos WHERE created_by = $1")
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT p.*, u.name AS customer_name, \
                     w.name AS warehouse_name, COALESCE((SELECT SUM(total_amount) FROM pos_items i \
                     WHERE i.pos_id = p.id), 0)::float8 AS total, \
                     COALESCE((SELECT discount_amount FROM pos_payments pay WHERE pay.pos_id = p.id LIMIT 1), 0)::float8 AS paid_total \
                     FROM pos p LEFT JOIN users u ON u.id = p.customer_id \
                     LEFT JOIN warehouses w ON w.id = p.warehouse_id WHERE p.created_by = $1 \
                     ORDER BY p.created_at DESC NULLS LAST, p.id DESC LIMIT $2 OFFSET $3) t",
                )
                .bind(actor.company_id)
                .bind(page.limit() as i64)
                .bind(page.offset() as i64)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let daily: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT DATE(created_at) AS date, \
                     COALESCE(SUM(total_amount), 0)::float8 AS sales, COUNT(DISTINCT pos_id) AS count \
                     FROM pos_items WHERE created_by = $1 AND created_at >= CURRENT_DATE - INTERVAL '6 days' \
                     GROUP BY DATE(created_at) ORDER BY date) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let monthly: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT TO_CHAR(created_at, 'Mon YYYY') AS month, \
                     COALESCE(SUM(total_amount), 0)::float8 AS sales, COUNT(DISTINCT pos_id) AS count \
                     FROM pos_items WHERE created_by = $1 AND created_at >= CURRENT_DATE - INTERVAL '5 months' \
                     GROUP BY TO_CHAR(created_at, 'Mon YYYY'), DATE_TRUNC('month', created_at) \
                     ORDER BY DATE_TRUNC('month', created_at)) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let warehouse_sales: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT COALESCE(w.name, 'Unknown') AS name, \
                     COALESCE(SUM(i.total_amount), 0)::float8 AS sales, \
                     COUNT(DISTINCT p.id) AS count FROM pos p \
                     LEFT JOIN warehouses w ON w.id = p.warehouse_id \
                     JOIN pos_items i ON i.pos_id = p.id WHERE p.created_by = $1 \
                     GROUP BY w.name) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok((rows, total, daily, monthly, warehouse_sales))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (rows, total, daily, monthly, warehouse_sales) = outcome;
    let p = HttpPage::new(rows, page_info.page, page_info.per_page, Some(total as u64));
    let mut meta = p.meta();
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("daily_sales".into(), Value::Array(daily));
        obj.insert("monthly_sales".into(), Value::Array(monthly));
        obj.insert("warehouse_sales".into(), Value::Array(warehouse_sales));
    }
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn report_products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/reports/products";
    require(&state, &actor, "manage-pos-reports")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT ps.name, ps.sku, ps.image, \
                     SUM(pi.quantity)::float8 AS total_quantity, \
                     SUM(pi.total_amount)::float8 AS total_revenue, \
                     COUNT(DISTINCT pi.pos_id) AS total_orders FROM pos_items pi \
                     JOIN pos p ON p.id = pi.pos_id JOIN product_service_items ps ON ps.id = pi.product_id \
                     WHERE p.created_by = $1 GROUP BY ps.id, ps.name, ps.sku, ps.image \
                     ORDER BY total_revenue DESC LIMIT 20) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn report_customers(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/reports/customers";
    require(&state, &actor, "manage-pos-reports")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT p.customer_id, \
                     COALESCE(u.name, 'Walk-in') AS customer_name, u.email AS customer_email, \
                     COUNT(DISTINCT p.id) AS total_orders, \
                     SUM(pi.total_amount)::float8 AS total_spent, \
                     CASE WHEN COUNT(DISTINCT p.id) > 0 THEN (SUM(pi.total_amount) / COUNT(DISTINCT p.id))::float8 ELSE 0 END AS avg_order_value, \
                     MAX(p.created_at) AS last_order_date FROM pos p \
                     LEFT JOIN users u ON u.id = p.customer_id \
                     JOIN pos_items pi ON pi.pos_id = p.id WHERE p.created_by = $1 \
                     GROUP BY p.customer_id, u.name, u.email ORDER BY total_spent DESC LIMIT 20) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn barcode_page(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/pos/barcode";
    require(&state, &actor, "manage-pos-barcodes")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, name FROM warehouses \
                     WHERE created_by = $1 AND is_active = true ORDER BY name) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"warehouses": rows})))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .route("/api/v1/pos/orders", get(list_orders))
        .route("/api/v1/pos/orders/{id}", get(show_sale))
        .route("/api/v1/pos/orders/{id}/print", get(show_sale))
        .route("/api/v1/pos/products", get(products))
        .route("/api/v1/pos/pos-number", get(next_number))
        .route("/api/v1/pos/store", post(store_sale))
        .route("/api/v1/pos/dashboard", get(dashboard))
        .route("/api/v1/dashboard/pos", get(dashboard))
        .route("/api/v1/pos/barcode", get(barcode_page))
        .route("/api/v1/pos/barcode/{id}", get(show_sale))
        .route("/api/v1/pos/reports/sales", get(report_sales))
        .route("/api/v1/pos/reports/products", get(report_products))
        .route("/api/v1/pos/reports/customers", get(report_customers))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
