#![allow(clippy::result_large_err)]
#![allow(clippy::type_complexity)]

use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder, Row};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, validation_error, visibility, Visibility};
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

struct ItemTax {
    tax_name: String,
    tax_rate: f64,
}

struct QuoteItem {
    product_id: i64,
    quantity: f64,
    unit_price: f64,
    discount_percentage: f64,
    discount_amount: f64,
    tax_percentage: f64,
    tax_amount: f64,
    total_amount: f64,
    taxes: Vec<ItemTax>,
}

struct QuoteInput {
    quotation_date: String,
    due_date: String,
    customer_id: i64,
    warehouse_id: Option<i64>,
    payment_terms: Option<String>,
    notes: Option<String>,
    items: Vec<QuoteItem>,
    subtotal: f64,
    discount_amount: f64,
    tax_amount: f64,
    total_amount: f64,
}

fn parse_quote(body: &Value) -> Result<QuoteInput, AppError> {
    let Some(obj) = body.as_object() else {
        return Err(validation_error(
            "request body must be a JSON object",
            Map::new(),
        ));
    };
    let mut fields = Map::new();
    let quotation_date = obj
        .get("quotation_date")
        .or_else(|| obj.get("invoice_date"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&quotation_date) {
        fields.insert(
            "quotation_date".into(),
            json!("a valid YYYY-MM-DD quotation_date is required"),
        );
    }
    let due_date = obj
        .get("due_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&due_date) || due_date < quotation_date {
        fields.insert(
            "due_date".into(),
            json!("due_date must be a valid date on or after quotation_date"),
        );
    }
    let customer_id = obj.get("customer_id").and_then(parse_id);
    if customer_id.is_none() {
        fields.insert("customer_id".into(), json!("customer_id is required"));
    }
    let warehouse_id = match obj.get("warehouse_id") {
        None | Some(Value::Null) => None,
        Some(v) => match parse_id(v) {
            Some(id) => Some(id),
            None => {
                fields.insert("warehouse_id".into(), json!("warehouse_id must be an integer"));
                None
            }
        },
    };
    let payment_terms = match obj.get("payment_terms") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.len() <= 255 => Some(s.clone()),
        Some(_) => {
            fields.insert(
                "payment_terms".into(),
                json!("payment_terms must be at most 255 characters"),
            );
            None
        }
    };
    let notes = match obj.get("notes") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            fields.insert("notes".into(), json!("notes must be a string"));
            None
        }
    };
    let mut items = Vec::new();
    let mut subtotal = 0.0;
    let mut total_discount = 0.0;
    let mut total_tax = 0.0;
    match obj.get("items") {
        Some(Value::Array(raw_items)) if !raw_items.is_empty() => {
            for (index, raw) in raw_items.iter().enumerate() {
                let Some(item) = raw.as_object() else {
                    fields.insert(format!("items.{index}"), json!("item must be an object"));
                    continue;
                };
                let product_id = item.get("product_id").and_then(parse_id);
                let quantity = item.get("quantity").and_then(parse_num);
                let unit_price = item.get("unit_price").and_then(parse_num);
                let discount_percentage = match item.get("discount_percentage") {
                    None | Some(Value::Null) => Some(0.0),
                    Some(v) => parse_num(v),
                };
                let tax_percentage = match item.get("tax_percentage") {
                    None | Some(Value::Null) => Some(0.0),
                    Some(v) => parse_num(v),
                };
                let (Some(product_id), Some(quantity), Some(unit_price), Some(discount_percentage), Some(tax_percentage)) =
                    (product_id, quantity, unit_price, discount_percentage, tax_percentage)
                else {
                    fields.insert(
                        format!("items.{index}"),
                        json!("product_id, quantity, unit_price, discount_percentage and tax_percentage must be numeric"),
                    );
                    continue;
                };
                if quantity < 1.0 || unit_price < 0.0 || !(0.0..=100.0).contains(&discount_percentage) || tax_percentage < 0.0 {
                    fields.insert(
                        format!("items.{index}"),
                        json!("item numeric values are out of range"),
                    );
                    continue;
                }
                let base = quantity * unit_price;
                let discount = base * discount_percentage / 100.0;
                let after_discount = base - discount;
                let tax = after_discount * tax_percentage / 100.0;
                let line_total = after_discount + tax;
                let mut taxes = Vec::new();
                if let Some(Value::Array(raw_taxes)) = item.get("taxes") {
                    for raw_tax in raw_taxes {
                        if let Some(t) = raw_tax.as_object() {
                            let name = t
                                .get("tax_name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let rate = t
                                .get("tax_rate")
                                .or_else(|| t.get("rate"))
                                .and_then(parse_num)
                                .unwrap_or(0.0);
                            if !name.is_empty() && rate >= 0.0 {
                                taxes.push(ItemTax {
                                    tax_name: name,
                                    tax_rate: rate,
                                });
                            }
                        }
                    }
                }
                subtotal += base;
                total_discount += discount;
                total_tax += tax;
                items.push(QuoteItem {
                    product_id,
                    quantity,
                    unit_price,
                    discount_percentage,
                    discount_amount: discount,
                    tax_percentage,
                    tax_amount: tax,
                    total_amount: line_total,
                    taxes,
                });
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
        return Err(validation_error("validation failed", fields));
    }
    Ok(QuoteInput {
        quotation_date,
        due_date,
        customer_id: customer_id.unwrap_or_default(),
        warehouse_id,
        payment_terms,
        notes,
        items,
        subtotal,
        discount_amount: total_discount,
        tax_amount: total_tax,
        total_amount: subtotal + total_tax - total_discount,
    })
}

async fn validate_refs(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    input: &QuoteInput,
) -> Result<(), AppError> {
    let mut fields = Map::new();
    let customer: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM users WHERE id = $1 AND created_by = $2",
    )
    .bind(input.customer_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if customer.is_none() {
        // fall back to users without tenant filter for legacy company admin rows
        let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
            .bind(input.customer_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)?;
        if exists.is_none() {
            fields.insert(
                "customer_id".into(),
                json!("customer user does not exist"),
            );
        }
    }
    if let Some(warehouse_id) = input.warehouse_id {
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM warehouses WHERE id = $1 AND created_by = $2",
        )
        .bind(warehouse_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        if exists.is_none() {
            fields.insert(
                "warehouse_id".into(),
                json!("warehouse does not exist in this company"),
            );
        }
    }
    for (index, item) in input.items.iter().enumerate() {
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM product_service_items WHERE id = $1 AND created_by = $2",
        )
        .bind(item.product_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        if exists.is_none() {
            fields.insert(
                format!("items.{index}.product_id"),
                json!("product does not exist in this company"),
            );
        }
    }
    if fields.is_empty() {
        Ok(())
    } else {
        Err(validation_error("validation failed", fields))
    }
}

async fn next_number(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    table: &str,
    column: &str,
    prefix: &str,
    width: usize,
) -> Result<String, AppError> {
    let sql = format!(
        "SELECT COALESCE(MAX(substring(\"{column}\" from $2)::int), 0) + 1 \
         FROM \"{table}\" WHERE created_by = $1 AND \"{column}\" LIKE $3"
    );
    let next: i32 = sqlx::query_scalar(&sql)
        .bind(actor.company_id)
        .bind((prefix.chars().count() + 1) as i32)
        .bind(format!("{prefix}%"))
        .fetch_one(&mut **tx)
        .await
        .map_err(pg)?;
    Ok(format!("{prefix}{next:0width$}"))
}

async fn insert_items(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    quotation_id: i64,
    items: &[QuoteItem],
) -> Result<(), AppError> {
    for item in items {
        let item_id: i64 = sqlx::query_scalar(
            "INSERT INTO sales_quotation_items (quotation_id, product_id, quantity, unit_price, \
             discount_percentage, discount_amount, tax_percentage, tax_amount, total_amount, \
             created_at, updated_at) \
             VALUES ($1, $2, $3::float8::numeric, $4::float8::numeric, $5::float8::numeric, \
             $6::float8::numeric, $7::float8::numeric, $8::float8::numeric, $9::float8::numeric, \
             now(), now()) RETURNING id",
        )
        .bind(quotation_id)
        .bind(item.product_id)
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(item.discount_percentage)
        .bind(item.discount_amount)
        .bind(item.tax_percentage)
        .bind(item.tax_amount)
        .bind(item.total_amount)
        .fetch_one(&mut **tx)
        .await
        .map_err(pg)?;
        let _ = actor;
        for tax in &item.taxes {
            sqlx::query(
                "INSERT INTO sales_quotation_item_taxes (item_id, tax_name, tax_rate, created_at, updated_at) \
                 VALUES ($1, $2, $3::float8::numeric, now(), now())",
            )
            .bind(item_id)
            .bind(&tax.tax_name)
            .bind(tax.tax_rate)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
        }
    }
    Ok(())
}

async fn fetch_quote(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
    vis: Visibility,
) -> Result<Option<Value>, AppError> {
    let mut qb = QueryBuilder::new(
        "SELECT row_to_json(t) AS row FROM (SELECT q.*, u.name AS customer_name, \
         u.email AS customer_email, w.name AS warehouse_name FROM sales_quotations q \
         LEFT JOIN users u ON u.id = q.customer_id LEFT JOIN warehouses w ON w.id = q.warehouse_id \
         WHERE q.id = ",
    );
    qb.push_bind(id);
    qb.push(" AND q.created_by = ");
    qb.push_bind(actor.company_id);
    if vis == Visibility::Own {
        qb.push(" AND q.creator_id = ");
        qb.push_bind(actor.user.id);
    }
    qb.push(") t");
    let Some(mut row): Option<Value> = qb
        .build_query_scalar()
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?
    else {
        return Ok(None);
    };
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT i.*, p.name AS product_name, \
         p.sku AS product_sku FROM sales_quotation_items i \
         LEFT JOIN product_service_items p ON p.id = i.product_id \
         WHERE i.quotation_id = $1 ORDER BY i.id) t",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let mut enriched = Vec::new();
    for mut item in items {
        if let Some(item_id) = item.get("id").and_then(Value::as_i64) {
            let taxes: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) AS row FROM (SELECT * FROM sales_quotation_item_taxes \
                 WHERE item_id = $1 ORDER BY id) t",
            )
            .bind(item_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            if let Some(obj) = item.as_object_mut() {
                obj.insert("taxes".into(), Value::Array(taxes));
            }
        }
        enriched.push(item);
    }
    if let Some(obj) = row.as_object_mut() {
        obj.insert("items".into(), Value::Array(enriched));
    }
    Ok(Some(row))
}

async fn list_quotes(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    let snap = require(&state, &actor, "manage-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "quotations") {
        Visibility::None => Visibility::Any,
        v => v,
    };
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
    let customer_id = get("customer_id")
        .filter(|v| !v.is_empty())
        .map(|v| v.parse::<i64>())
        .transpose()
        .map_err(|_| problem_response(&AppError::validation("customer_id must be an integer"), Some(err_uri)))?;
    let status = get("status").filter(|v| !v.is_empty() && *v != "all").map(str::to_string);
    let search = get("search").filter(|v| !v.is_empty()).map(str::to_string);
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut sq = QueryBuilder::new("SELECT status, COUNT(*) FROM sales_quotations WHERE created_by = ");
                sq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    sq.push(" AND creator_id = ");
                    sq.push_bind(actor.user.id);
                }
                sq.push(" GROUP BY status");
                let rows = sq.build().fetch_all(&mut **tx).await.map_err(pg)?;
                let mut status_counts = Map::new();
                for row in rows {
                    let st: String = row.try_get(0).map_err(pg)?;
                    let count: i64 = row.try_get(1).map_err(pg)?;
                    status_counts.insert(st, json!(count));
                }
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM sales_quotations WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    cq.push(" AND creator_id = ");
                    cq.push_bind(actor.user.id);
                }
                if let Some(cid) = customer_id {
                    cq.push(" AND customer_id = ");
                    cq.push_bind(cid);
                }
                if let Some(st) = &status {
                    cq.push(" AND status = ");
                    cq.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    cq.push(" AND (quotation_number ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR COALESCE(notes, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT q.*, u.name AS customer_name, \
                     w.name AS warehouse_name FROM sales_quotations q \
                     LEFT JOIN users u ON u.id = q.customer_id LEFT JOIN warehouses w ON w.id = q.warehouse_id \
                     WHERE q.created_by = ",
                );
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND q.creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                if let Some(cid) = customer_id {
                    qb.push(" AND q.customer_id = ");
                    qb.push_bind(cid);
                }
                if let Some(st) = &status {
                    qb.push(" AND q.status = ");
                    qb.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    qb.push(" AND (q.quotation_number ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR COALESCE(q.notes, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                qb.push(" ORDER BY q.created_at DESC NULLS LAST, q.id DESC LIMIT ");
                qb.push_bind(page.limit() as i64);
                qb.push(" OFFSET ");
                qb.push_bind(page.offset() as i64);
                qb.push(") t");
                let rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok((rows, total, status_counts))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (rows, total, status_counts) = outcome;
    let p = HttpPage::new(rows, page_info.page, page_info.per_page, Some(total as u64));
    let mut meta = p.meta();
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("status_counts".into(), Value::Object(status_counts));
    }
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn create_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    require(&state, &actor, "create-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_quote(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                validate_refs(tx, &actor, &input).await?;
                let now = time::OffsetDateTime::now_utc();
                let prefix = format!(
                    "QT-{:04}-{:02}-",
                    now.year(),
                    u8::from(now.month())
                );
                let number = next_number(tx, &actor, "sales_quotations", "quotation_number", &prefix, 3).await?;
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO sales_quotations (quotation_number, revision_number, \
                     parent_quotation_id, quotation_date, customer_id, warehouse_id, due_date, \
                     subtotal, tax_amount, discount_amount, total_amount, status, \
                     converted_to_invoice, payment_terms, notes, creator_id, created_by, \
                     created_at, updated_at) \
                     VALUES ($1, 1, NULL, $2::date, $3, $4, $5::date, $6::float8::numeric, \
                     $7::float8::numeric, $8::float8::numeric, $9::float8::numeric, 'draft', \
                     false, $10, $11, $12, $13, now(), now()) RETURNING id",
                )
                .bind(&number)
                .bind(&input.quotation_date)
                .bind(input.customer_id)
                .bind(input.warehouse_id)
                .bind(&input.due_date)
                .bind(input.subtotal)
                .bind(input.tax_amount)
                .bind(input.discount_amount)
                .bind(input.total_amount)
                .bind(&input.payment_terms)
                .bind(&input.notes)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                insert_items(tx, &actor, id, &input.items).await?;
                let row = fetch_quote(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                emit(
                    tx,
                    &actor,
                    "quotation.quotation.created",
                    "quotation.quotation",
                    &id.to_string(),
                    &json!({"id": id, "number": number}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn show_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    let snap = require(&state, &actor, "view-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "quotations") {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_quote(tx, &actor, id, vis).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("quotation"), Some(err_uri))),
    }
}

async fn update_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    let snap = require(&state, &actor, "edit-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "quotations") {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let input = parse_quote(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_quote(tx, &actor, id, vis)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(AppError::conflict("cannot update a sent quotation"));
                }
                validate_refs(tx, &actor, &input).await?;
                sqlx::query(
                    "UPDATE sales_quotations SET quotation_date = $1::date, due_date = $2::date, \
                     customer_id = $3, warehouse_id = $4, subtotal = $5::float8::numeric, \
                     tax_amount = $6::float8::numeric, discount_amount = $7::float8::numeric, \
                     total_amount = $8::float8::numeric, payment_terms = $9, notes = $10, \
                     updated_at = now() WHERE id = $11 AND created_by = $12",
                )
                .bind(&input.quotation_date)
                .bind(&input.due_date)
                .bind(input.customer_id)
                .bind(input.warehouse_id)
                .bind(input.subtotal)
                .bind(input.tax_amount)
                .bind(input.discount_amount)
                .bind(input.total_amount)
                .bind(&input.payment_terms)
                .bind(&input.notes)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                sqlx::query("DELETE FROM sales_quotation_items WHERE quotation_id = $1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                insert_items(tx, &actor, id, &input.items).await?;
                let row = fetch_quote(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                emit(
                    tx,
                    &actor,
                    "quotation.quotation.updated",
                    "quotation.quotation",
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    require(&state, &actor, "delete-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let status: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM sales_quotations WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(status) = status else {
                    return Err(AppError::not_found("quotation"));
                };
                if status == "sent" {
                    return Err(AppError::conflict("cannot delete a sent quotation"));
                }
                sqlx::query("DELETE FROM sales_quotation_items WHERE quotation_id = $1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                sqlx::query("DELETE FROM sales_quotations WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "quotation.quotation.deleted",
                    "quotation.quotation",
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn transition_quote(
    state: &ErpState,
    actor: &AuthenticatedActor,
    id: i64,
    cap: &str,
    from_status: &'static str,
    to_status: &'static str,
    event: &'static str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    require(state, actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let status: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM sales_quotations WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(status) = status else {
                    return Err(AppError::not_found("quotation"));
                };
                if status != from_status {
                    return Err(AppError::conflict(format!(
                        "only {from_status} quotations can be transitioned"
                    )));
                }
                sqlx::query(
                    "UPDATE sales_quotations SET status = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3",
                )
                .bind(to_status)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_quote(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                emit(
                    tx,
                    &actor,
                    event,
                    "quotation.quotation",
                    &id.to_string(),
                    &json!({"id": id, "status": to_status}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn sent_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    transition_quote(&state, &actor, id, "sent-quotations", "draft", "sent", "quotation.quotation.sent").await
}

async fn approve_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    transition_quote(&state, &actor, id, "approve-quotations", "sent", "accepted", "quotation.quotation.approved").await
}

async fn reject_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    transition_quote(&state, &actor, id, "reject-quotations", "sent", "rejected", "quotation.quotation.rejected").await
}

async fn clone_quote(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
    mode: &str,
) -> Result<i64, AppError> {
    let source: Option<(String, String, i64, Option<i64>, String, f64, f64, f64, f64, Option<String>, Option<String>, i32, Option<i64>)> =
        sqlx::query_as(
            "SELECT quotation_date::text, due_date::text, customer_id, warehouse_id, \
             COALESCE(notes, ''), subtotal::float8, tax_amount::float8, discount_amount::float8, \
             total_amount::float8, payment_terms, notes, revision_number, parent_quotation_id \
             FROM sales_quotations WHERE id = $1 AND created_by = $2",
        )
        .bind(id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
    let Some((quotation_date, due_date, customer_id, warehouse_id, _notes, subtotal, tax, discount, total, payment_terms, notes, revision, parent)) = source else {
        return Err(AppError::not_found("quotation"));
    };
    let now = time::OffsetDateTime::now_utc();
    let prefix = format!("QT-{:04}-{:02}-", now.year(), u8::from(now.month()));
    let number = next_number(tx, actor, "sales_quotations", "quotation_number", &prefix, 3).await?;
    let (parent_id, revision_number) = if mode == "revision" {
        (Some(parent.unwrap_or(id)), revision + 1)
    } else {
        (None, 1)
    };
    let new_id: i64 = sqlx::query_scalar(
        "INSERT INTO sales_quotations (quotation_number, revision_number, parent_quotation_id, \
         quotation_date, customer_id, warehouse_id, due_date, subtotal, tax_amount, \
         discount_amount, total_amount, status, converted_to_invoice, payment_terms, notes, \
         creator_id, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4::date, $5, $6, $7::date, $8::float8::numeric, $9::float8::numeric, \
         $10::float8::numeric, $11::float8::numeric, 'draft', false, $12, $13, $14, $15, now(), now()) \
         RETURNING id",
    )
    .bind(&number)
    .bind(revision_number)
    .bind(parent_id)
    .bind(&quotation_date)
    .bind(customer_id)
    .bind(warehouse_id)
    .bind(&due_date)
    .bind(subtotal)
    .bind(tax)
    .bind(discount)
    .bind(total)
    .bind(&payment_terms)
    .bind(&notes)
    .bind(actor.user.id)
    .bind(actor.company_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(pg)?;
    sqlx::query(
        "INSERT INTO sales_quotation_items (quotation_id, product_id, quantity, unit_price, \
         discount_percentage, discount_amount, tax_percentage, tax_amount, total_amount, \
         created_at, updated_at) \
         SELECT $1, product_id, quantity, unit_price, discount_percentage, discount_amount, \
         tax_percentage, tax_amount, total_amount, now(), now() \
         FROM sales_quotation_items WHERE quotation_id = $2",
    )
    .bind(new_id)
    .bind(id)
    .execute(&mut **tx)
    .await
    .map_err(pg)?;
    // Copy item taxes by mapping old item ids to new item ids in id order.
    let old_items: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM sales_quotation_items WHERE quotation_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let new_items: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM sales_quotation_items WHERE quotation_id = $1 ORDER BY id",
    )
    .bind(new_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    for ((old_id,), (new_item_id,)) in old_items.into_iter().zip(new_items.into_iter()) {
        sqlx::query(
            "INSERT INTO sales_quotation_item_taxes (item_id, tax_name, tax_rate, created_at, updated_at) \
             SELECT $1, tax_name, tax_rate, now(), now() FROM sales_quotation_item_taxes \
             WHERE item_id = $2 ORDER BY id",
        )
        .bind(new_item_id)
        .bind(old_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(new_id)
}

async fn create_revision(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    require(&state, &actor, "create-quotations-revision")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let status: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM sales_quotations WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(status) = status else {
                    return Err(AppError::not_found("quotation"));
                };
                if status == "draft" {
                    return Err(AppError::conflict("draft quotations cannot be revised"));
                }
                let new_id = clone_quote(tx, &actor, id, "revision").await?;
                let row = fetch_quote(tx, &actor, new_id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                emit(
                    tx,
                    &actor,
                    "quotation.quotation.revision_created",
                    "quotation.quotation",
                    &new_id.to_string(),
                    &json!({"id": new_id, "parent_id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn duplicate_quote(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    require(&state, &actor, "duplicate-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let new_id = clone_quote(tx, &actor, id, "duplicate").await?;
                let row = fetch_quote(tx, &actor, new_id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                emit(
                    tx,
                    &actor,
                    "quotation.quotation.duplicated",
                    "quotation.quotation",
                    &new_id.to_string(),
                    &json!({"id": new_id, "source_id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn convert_to_invoice(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/quotations";
    require(&state, &actor, "convert-to-invoice-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let source: Option<(String, bool, Option<i64>, i64, Option<i64>, String, f64, f64, f64, f64, Option<String>, Option<String>)> =
                    sqlx::query_as(
                        "SELECT status, converted_to_invoice, invoice_id, customer_id, warehouse_id, \
                         due_date::text, subtotal::float8, tax_amount::float8, discount_amount::float8, \
                         total_amount::float8, payment_terms, notes \
                         FROM sales_quotations WHERE id = $1 AND created_by = $2",
                    )
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                let Some((status, converted, _invoice_id, customer_id, warehouse_id, due_date, subtotal, tax, discount, total, payment_terms, notes)) = source else {
                    return Err(AppError::not_found("quotation"));
                };
                if status != "accepted" {
                    return Err(AppError::conflict("only accepted quotations can be converted to an invoice"));
                }
                if converted {
                    return Err(AppError::conflict("quotation already converted to invoice"));
                }
                let now = time::OffsetDateTime::now_utc();
                let prefix = format!("INV-{:04}-{:02}-", now.year(), u8::from(now.month()));
                let number = next_number(tx, &actor, "sales_invoices", "invoice_number", &prefix, 3).await?;
                let invoice_id: i64 = sqlx::query_scalar(
                    "INSERT INTO sales_invoices (invoice_number, customer_id, warehouse_id, \
                     invoice_date, due_date, subtotal, tax_amount, discount_amount, total_amount, \
                     balance_amount, paid_amount, status, payment_terms, notes, \"type\", \
                     creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4::date, $5::date, $6::float8::numeric, $7::float8::numeric, \
                     $8::float8::numeric, $9::float8::numeric, $9::float8::numeric, 0, 'draft', \
                     $10, $11, 'product', $12, $13, now(), now()) RETURNING id",
                )
                .bind(&number)
                .bind(customer_id)
                .bind(warehouse_id.unwrap_or(1))
                .bind(today())
                .bind(&due_date)
                .bind(subtotal)
                .bind(tax)
                .bind(discount)
                .bind(total)
                .bind(&payment_terms)
                .bind(&notes)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let items: Vec<(i64, f64, f64, f64, f64, f64, f64, f64)> = sqlx::query_as(
                    "SELECT product_id, quantity::float8, unit_price::float8, \
                     discount_percentage::float8, discount_amount::float8, tax_percentage::float8, \
                     tax_amount::float8, total_amount::float8 FROM sales_quotation_items \
                     WHERE quotation_id = $1 ORDER BY id",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                for (product_id, quantity, unit_price, dp, discount_amount, tp, tax_amount, total_amount) in items {
                    let new_item_id: i64 = sqlx::query_scalar(
                        "INSERT INTO sales_invoice_items (invoice_id, product_id, quantity, unit_price, \
                         discount_percentage, discount_amount, tax_percentage, tax_amount, total_amount, \
                         created_at, updated_at) \
                         VALUES ($1, $2, $3::float8::integer, $4::float8::numeric, $5::float8::numeric, \
                         $6::float8::numeric, $7::float8::numeric, $8::float8::numeric, \
                         $9::float8::numeric, now(), now()) RETURNING id",
                    )
                    .bind(invoice_id)
                    .bind(product_id)
                    .bind(quantity)
                    .bind(unit_price)
                    .bind(dp)
                    .bind(discount_amount)
                    .bind(tp)
                    .bind(tax_amount)
                    .bind(total_amount)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let _ = new_item_id;
                }
                sqlx::query(
                    "UPDATE sales_quotations SET converted_to_invoice = true, invoice_id = $1, \
                     updated_at = now() WHERE id = $2 AND created_by = $3",
                )
                .bind(invoice_id)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_quote(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("quotation"))?;
                emit(
                    tx,
                    &actor,
                    "quotation.quotation.converted_to_invoice",
                    "quotation.quotation",
                    &id.to_string(),
                    &json!({"id": id, "invoice_id": invoice_id, "invoice_number": number}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn warehouse_products(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/sales-quotations/warehouse/products";
    require(&state, &actor, "create-quotations")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let warehouse_id = pairs
        .iter()
        .find(|(k, _)| *k == "warehouse_id")
        .and_then(|(_, v)| v.parse::<i64>().ok());
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let sql = if warehouse_id.is_some() {
                    "SELECT row_to_json(t) AS row FROM (SELECT p.id, p.name, p.sku, \
                     p.sale_price::float8 AS sale_price, p.purchase_price::float8 AS purchase_price, \
                     p.unit, p.image, p.tax_ids, p.is_active, \
                     COALESCE(ws.quantity, 0)::float8 AS stock_quantity \
                     FROM product_service_items p LEFT JOIN warehouse_stocks ws \
                     ON ws.product_id = p.id AND ws.warehouse_id = $2 \
                     WHERE p.created_by = $1 AND p.is_active = true ORDER BY p.name) t"
                } else {
                    "SELECT row_to_json(t) AS row FROM (SELECT p.id, p.name, p.sku, \
                     p.sale_price::float8 AS sale_price, p.purchase_price::float8 AS purchase_price, \
                     p.unit, p.image, p.tax_ids, p.is_active, 0::float8 AS stock_quantity \
                     FROM product_service_items p WHERE p.created_by = $1 AND p.is_active = true \
                     ORDER BY p.name) t"
                };
                let mut q = sqlx::query_scalar(sql);
                q = q.bind(actor.company_id);
                if let Some(warehouse_id) = warehouse_id {
                    q = q.bind(warehouse_id);
                }
                let rows: Vec<Value> = q.fetch_all(&mut **tx).await.map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .route("/api/v1/quotations", get(list_quotes).post(create_quote))
        .route(
            "/api/v1/quotations/{id}",
            get(show_quote).put(update_quote).delete(delete_quote),
        )
        .route("/api/v1/quotations/{id}/sent", post(sent_quote))
        .route("/api/v1/quotations/{id}/approve", post(approve_quote))
        .route("/api/v1/quotations/{id}/reject", post(reject_quote))
        .route(
            "/api/v1/quotations/{id}/create-revision",
            post(create_revision),
        )
        .route("/api/v1/quotations/{id}/duplicate", post(duplicate_quote))
        .route(
            "/api/v1/quotations/{id}/convert-to-invoice",
            post(convert_to_invoice),
        )
        .route("/api/v1/quotations/{id}/print", get(show_quote))
        .route(
            "/api/v1/sales-quotations/warehouse/products",
            get(warehouse_products),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
