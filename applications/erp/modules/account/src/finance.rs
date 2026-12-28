use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder, Row};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{
    emit, pg, require, require_any, validation_error, visibility, Visibility,
};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::ledger::{conflict, create_journal, insert_bank_transaction, not_found, JournalLine};

struct DocConfig {
    table: &'static str,
    number_col: &'static str,
    date_col: &'static str,
    category_table: &'static str,
    permission_base: &'static str,
    resource_type: &'static str,
    number_prefix: &'static str,
    path: &'static str,
    journal_type: &'static str,
}

const REVENUE: DocConfig = DocConfig {
    table: "revenues",
    number_col: "revenue_number",
    date_col: "revenue_date",
    category_table: "revenue_categories",
    permission_base: "revenues",
    resource_type: "account.revenue",
    number_prefix: "REV",
    path: "/api/v1/account/revenues",
    journal_type: "revenue",
};

const EXPENSE: DocConfig = DocConfig {
    table: "expenses",
    number_col: "expense_number",
    date_col: "expense_date",
    category_table: "expense_categories",
    permission_base: "expenses",
    resource_type: "account.expense",
    number_prefix: "EXP",
    path: "/api/v1/account/expenses",
    journal_type: "expense",
};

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

struct DocInput {
    date: String,
    category_id: i64,
    bank_account_id: i64,
    chart_of_account_id: Option<i64>,
    amount: f64,
    description: Option<String>,
    reference_number: Option<String>,
}

fn parse_id(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn parse_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn parse_doc_input(body: &Value) -> Result<DocInput, eghil_framework::AppError> {
    let Some(obj) = body.as_object() else {
        return Err(validation_error("request body must be a JSON object", Map::new()));
    };
    let mut fields = Map::new();
    let date = obj
        .get("revenue_date")
        .or_else(|| obj.get("expense_date"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&date) {
        fields.insert("date".into(), json!("a valid YYYY-MM-DD date is required"));
    }
    let category_id = obj.get("category_id").and_then(parse_id);
    if category_id.is_none() {
        fields.insert("category_id".into(), json!("category_id is required"));
    }
    let bank_account_id = obj.get("bank_account_id").and_then(parse_id);
    if bank_account_id.is_none() {
        fields.insert("bank_account_id".into(), json!("bank_account_id is required"));
    }
    let chart_of_account_id = match obj.get("chart_of_account_id") {
        None | Some(Value::Null) => None,
        Some(v) => match parse_id(v) {
            Some(id) => Some(id),
            None => {
                fields.insert(
                    "chart_of_account_id".into(),
                    json!("chart_of_account_id must be an integer"),
                );
                None
            }
        },
    };
    let amount = obj.get("amount").and_then(parse_number);
    if !matches!(amount, Some(a) if a.is_finite() && a >= 0.0) {
        fields.insert("amount".into(), json!("amount must be a number >= 0"));
    }
    let description = match obj.get("description") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            fields.insert("description".into(), json!("description must be a string"));
            None
        }
    };
    let reference_number = match obj.get("reference_number") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.len() <= 255 => Some(s.clone()),
        Some(_) => {
            fields.insert(
                "reference_number".into(),
                json!("reference_number must be a string of at most 255 characters"),
            );
            None
        }
    };
    if !fields.is_empty() {
        return Err(validation_error("validation failed", fields));
    }
    Ok(DocInput {
        date,
        category_id: category_id.unwrap_or_default(),
        bank_account_id: bank_account_id.unwrap_or_default(),
        chart_of_account_id,
        amount: amount.unwrap_or_default(),
        description,
        reference_number,
    })
}

async fn validate_refs(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    cfg: &DocConfig,
    input: &DocInput,
) -> Result<(), eghil_framework::AppError> {
    let mut fields = Map::new();
    let category_exists: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT id FROM {} WHERE id = $1 AND created_by = $2",
        cfg.category_table
    ))
    .bind(input.category_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if category_exists.is_none() {
        fields.insert(
            "category_id".into(),
            json!("category does not exist in this company"),
        );
    }
    let bank_exists: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM bank_accounts WHERE id = $1 AND created_by = $2",
    )
    .bind(input.bank_account_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if bank_exists.is_none() {
        fields.insert(
            "bank_account_id".into(),
            json!("bank account does not exist in this company"),
        );
    }
    if let Some(chart_id) = input.chart_of_account_id {
        let chart_exists: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM chart_of_accounts WHERE id = $1 AND created_by = $2",
        )
        .bind(chart_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        if chart_exists.is_none() {
            fields.insert(
                "chart_of_account_id".into(),
                json!("chart of account does not exist in this company"),
            );
        }
    }
    if fields.is_empty() {
        Ok(())
    } else {
        Err(validation_error("validation failed", fields))
    }
}

async fn fetch_doc(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    cfg: &DocConfig,
    actor: &AuthenticatedActor,
    id: i64,
    vis: Visibility,
) -> Result<Option<Value>, eghil_framework::AppError> {
    let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT d.*, c.category_name, b.account_name AS bank_account_name FROM ");
    qb.push(cfg.table);
    qb.push(" d LEFT JOIN ");
    qb.push(cfg.category_table);
    qb.push(" c ON c.id = d.category_id LEFT JOIN bank_accounts b ON b.id = d.bank_account_id WHERE d.id = ");
    qb.push_bind(id);
    qb.push(" AND d.created_by = ");
    qb.push_bind(actor.company_id);
    if vis == Visibility::Own {
        qb.push(" AND d.creator_id = ");
        qb.push_bind(actor.user.id);
    }
    qb.push(") t");
    qb.build_query_scalar()
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)
}

fn parse_id_param(raw: Option<&str>, key: &str) -> Result<Option<i64>, eghil_framework::AppError> {
    match raw {
        Some(v) if !v.is_empty() => v
            .parse::<i64>()
            .map(Some)
            .map_err(|_| validation_error(&format!("{key} must be an integer"), Map::new())),
        _ => Ok(None),
    }
}

async fn list_docs(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    raw: Option<&str>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let caps = [
        format!("manage-{}", cfg.permission_base),
        format!("view-{}", cfg.permission_base),
    ];
    let cap_refs: Vec<&str> = caps.iter().map(String::as_str).collect();
    let snap = require_any(state, &actor, &cap_refs).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, cfg.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let pairs: Vec<(&str, &str)> = raw
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied()).map_err(|e| {
        let err: eghil_framework::AppError = e.into();
        problem_response(&err, Some(err_uri))
    })?;
    let page_info = page.clone();
    let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let category_id = parse_id_param(get("category_id"), "category_id")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let bank_account_id = parse_id_param(get("bank_account_id"), "bank_account_id")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status_filter = get("status").filter(|s| !s.is_empty() && *s != "all").map(str::to_string);
    let year = parse_id_param(get("year"), "year").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let month = parse_id_param(get("month"), "month").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let search = get("search").filter(|s| !s.is_empty()).map(str::to_string);
    let sort = match get("sort").unwrap_or("created_at") {
        "id" => "id",
        "amount" => "amount",
        "status" => "status",
        "created_at" => "created_at",
        _ => "created_at",
    };
    let direction = if get("direction").map(str::to_ascii_lowercase).as_deref() == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };

    let cfg_copy = cfg;
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                // status summary ignores the status filter, matching WorkDo
                let mut sq = QueryBuilder::new("SELECT status, COUNT(*) FROM ");
                sq.push(cfg_copy.table);
                sq.push(" WHERE created_by = ");
                sq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    sq.push(" AND creator_id = ");
                    sq.push_bind(actor.user.id);
                }
                if let Some(cid) = category_id {
                    sq.push(" AND category_id = ");
                    sq.push_bind(cid);
                }
                if let Some(bid) = bank_account_id {
                    sq.push(" AND bank_account_id = ");
                    sq.push_bind(bid);
                }
                sq.push(" GROUP BY status");
                let status_rows = sq
                    .build()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                let mut status_counts = Map::new();
                for row in status_rows {
                    let status: String = row.try_get(0).map_err(pg)?;
                    let count: i64 = row.try_get(1).map_err(pg)?;
                    status_counts.insert(status, json!(count));
                }

                let build_where = |qb: &mut QueryBuilder<'_, Postgres>, with_status: bool| {
                    qb.push(" WHERE created_by = ");
                    qb.push_bind(actor.company_id);
                    if vis == Visibility::Own {
                        qb.push(" AND creator_id = ");
                        qb.push_bind(actor.user.id);
                    }
                    if let Some(cid) = category_id {
                        qb.push(" AND category_id = ");
                        qb.push_bind(cid);
                    }
                    if let Some(bid) = bank_account_id {
                        qb.push(" AND bank_account_id = ");
                        qb.push_bind(bid);
                    }
                    if with_status {
                        if let Some(status) = &status_filter {
                            qb.push(" AND status = ");
                            qb.push_bind(status.clone());
                        }
                    }
                    if let Some(y) = year {
                        qb.push(" AND EXTRACT(YEAR FROM ");
                        qb.push(cfg_copy.date_col);
                        qb.push(") = ");
                        qb.push_bind(y);
                    }
                    if let Some(m) = month {
                        qb.push(" AND EXTRACT(MONTH FROM ");
                        qb.push(cfg_copy.date_col);
                        qb.push(") = ");
                        qb.push_bind(m);
                    }
                    if let Some(term) = &search {
                        qb.push(" AND (");
                        qb.push(cfg_copy.number_col);
                        qb.push("::text ILIKE ");
                        qb.push_bind(format!("%{term}%"));
                        qb.push(" OR description::text ILIKE ");
                        qb.push_bind(format!("%{term}%"));
                        qb.push(" OR COALESCE(reference_number, '') ILIKE ");
                        qb.push_bind(format!("%{term}%"));
                        qb.push(")");
                    }
                };
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM ");
                cq.push(cfg_copy.table);
                build_where(&mut cq, true);
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;

                let mut inner = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT * FROM (SELECT d.*, c.category_name, b.account_name AS bank_account_name FROM ");
                inner.push(cfg_copy.table);
                inner.push(" d LEFT JOIN ");
                inner.push(cfg_copy.category_table);
                inner.push(" c ON c.id = d.category_id LEFT JOIN bank_accounts b ON b.id = d.bank_account_id) d");
                // build_where uses unqualified column names, okay on derived table
                build_where(&mut inner, true);
                inner.push(" ORDER BY ");
                inner.push(quote_col(sort));
                inner.push(" ");
                inner.push(direction);
                inner.push(" NULLS LAST, id DESC LIMIT ");
                inner.push_bind(page.limit() as i64);
                inner.push(" OFFSET ");
                inner.push_bind(page.offset() as i64);
                inner.push(") t");
                let rows: Vec<Value> = inner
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

fn quote_col(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

async fn create_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    body: Value,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    require(state, &actor, &format!("create-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_doc_input(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                validate_refs(tx, &actor, cfg_copy, &input).await?;
                let now = time::OffsetDateTime::now_utc();
                let prefix = format!(
                    "{}-{:04}-{:02}-",
                    cfg_copy.number_prefix,
                    now.year(),
                    u8::from(now.month())
                );
                let next: i32 = sqlx::query_scalar(&format!(
                    "SELECT COALESCE(MAX(substring({num} from $2)::int), 0) + 1 FROM {table} \
                     WHERE created_by = $1 AND {num} LIKE $3",
                    num = quote_col(cfg_copy.number_col),
                    table = quote_col(cfg_copy.table)
                ))
                .bind(actor.company_id)
                .bind((prefix.chars().count() + 1) as i32)
                .bind(format!("{prefix}%"))
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let number = format!("{prefix}{next:03}");
                let sql = format!(
                    "INSERT INTO {table} ({num}, {date_col}, category_id, bank_account_id, \
                     chart_of_account_id, amount, description, reference_number, status, \
                     creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2::date, $3, $4, $5, $6::float8::numeric, $7, $8, 'draft', \
                     $9, $10, now(), now()) RETURNING id",
                    table = quote_col(cfg_copy.table),
                    num = quote_col(cfg_copy.number_col),
                    date_col = quote_col(cfg_copy.date_col)
                );
                let id: i64 = sqlx::query_scalar(&sql)
                    .bind(&number)
                    .bind(&input.date)
                    .bind(input.category_id)
                    .bind(input.bank_account_id)
                    .bind(input.chart_of_account_id)
                    .bind(input.amount)
                    .bind(&input.description)
                    .bind(&input.reference_number)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let row = fetch_doc(tx, cfg_copy, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.created", cfg_copy.resource_type),
                    cfg_copy.resource_type,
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

async fn show_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let caps = [
        format!("manage-{}", cfg.permission_base),
        format!("view-{}", cfg.permission_base),
    ];
    let cap_refs: Vec<&str> = caps.iter().map(String::as_str).collect();
    let snap = require_any(state, &actor, &cap_refs).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, cfg.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_doc(tx, cfg_copy, &actor, id, vis).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&not_found(), Some(err_uri))),
    }
}

async fn update_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    id: i64,
    body: Value,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let snap = require(state, &actor, &format!("edit-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, cfg.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let input = parse_doc_input(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_doc(tx, cfg_copy, &actor, id, vis)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(conflict("only draft records can be updated"));
                }
                validate_refs(tx, &actor, cfg_copy, &input).await?;
                let sql = format!(
                    "UPDATE {table} SET {date_col} = $1::date, category_id = $2, \
                     bank_account_id = $3, chart_of_account_id = $4, amount = $5::float8::numeric, \
                     description = $6, reference_number = $7, updated_at = now() \
                     WHERE id = $8 AND created_by = $9",
                    table = quote_col(cfg_copy.table),
                    date_col = quote_col(cfg_copy.date_col)
                );
                sqlx::query(&sql)
                    .bind(&input.date)
                    .bind(input.category_id)
                    .bind(input.bank_account_id)
                    .bind(input.chart_of_account_id)
                    .bind(input.amount)
                    .bind(&input.description)
                    .bind(&input.reference_number)
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                let row = fetch_doc(tx, cfg_copy, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.updated", cfg_copy.resource_type),
                    cfg_copy.resource_type,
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

async fn delete_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let snap = require(state, &actor, &format!("delete-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, cfg.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let cfg_copy = cfg;
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_doc(tx, cfg_copy, &actor, id, vis)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(conflict("only draft records can be deleted"));
                }
                sqlx::query(&format!(
                    "DELETE FROM {} WHERE id = $1 AND created_by = $2",
                    quote_col(cfg_copy.table)
                ))
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.deleted", cfg_copy.resource_type),
                    cfg_copy.resource_type,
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

async fn approve_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let snap = require(state, &actor, &format!("approve-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, cfg.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_doc(tx, cfg_copy, &actor, id, vis)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(conflict("only draft records can be approved"));
                }
                sqlx::query(&format!(
                    "UPDATE {} SET status = 'approved', approved_by = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3",
                    quote_col(cfg_copy.table)
                ))
                .bind(actor.user.id)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_doc(tx, cfg_copy, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.approved", cfg_copy.resource_type),
                    cfg_copy.resource_type,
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

async fn post_doc(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static DocConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let snap = require(state, &actor, &format!("post-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, cfg.permission_base) {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_doc(tx, cfg_copy, &actor, id, vis)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("approved") {
                    return Err(conflict("only approved records can be posted"));
                }
                let number = existing
                    .get(cfg_copy.number_col)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let date = existing
                    .get(cfg_copy.date_col)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let amount = existing
                    .get("amount")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let category_id = existing
                    .get("category_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let bank_account_id = existing
                    .get("bank_account_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let chart_of_account_id = existing
                    .get("chart_of_account_id")
                    .and_then(Value::as_i64);
                let bank_gl: Option<i64> = sqlx::query_scalar(
                    "SELECT gl_account_id FROM bank_accounts WHERE id = $1 AND created_by = $2 AND is_active = true",
                )
                .bind(bank_account_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?
                .flatten();
                let category_gl: Option<i64> = sqlx::query_scalar(&format!(
                    "SELECT gl_account_id FROM {} WHERE id = $1 AND created_by = $2",
                    cfg_copy.category_table
                ))
                .bind(category_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?
                .flatten();
                let doc_gl = chart_of_account_id.or(category_gl);
                let mut fields = Map::new();
                if bank_gl.is_none() {
                    fields.insert(
                        "bank_account_id".into(),
                        json!("bank account must be active and have a GL account assigned"),
                    );
                }
                if doc_gl.is_none() {
                    fields.insert(
                        "chart_of_account_id".into(),
                        json!("a revenue/expense GL account must be selected"),
                    );
                }
                if amount <= 0.0 {
                    fields.insert("amount".into(), json!("amount must be greater than 0"));
                }
                if !fields.is_empty() {
                    return Err(validation_error("posting validation failed", fields));
                }
                let bank_gl = bank_gl.unwrap_or_default();
                let doc_gl = doc_gl.unwrap_or_default();
                let lines = if cfg_copy.journal_type == "revenue" {
                    vec![
                        JournalLine {
                            account_id: bank_gl,
                            debit: amount,
                            credit: 0.0,
                            description: format!("Revenue received - {number}"),
                        },
                        JournalLine {
                            account_id: doc_gl,
                            debit: 0.0,
                            credit: amount,
                            description: format!("Revenue earned - {number}"),
                        },
                    ]
                } else {
                    vec![
                        JournalLine {
                            account_id: doc_gl,
                            debit: amount,
                            credit: 0.0,
                            description: format!("Expense incurred - {number}"),
                        },
                        JournalLine {
                            account_id: bank_gl,
                            debit: 0.0,
                            credit: amount,
                            description: format!("Expense payment - {number}"),
                        },
                    ]
                };
                let journal_id = create_journal(
                    tx,
                    &actor,
                    &date,
                    &format!("{} Entry - #{number}", cfg_copy.journal_type),
                    "automatic",
                    cfg_copy.journal_type,
                    id,
                    &lines,
                )
                .await?;
                insert_bank_transaction(
                    tx,
                    &actor,
                    bank_account_id,
                    &date,
                    if cfg_copy.journal_type == "revenue" {
                        "credit"
                    } else {
                        "debit"
                    },
                    &number,
                    &format!(
                        "{} Posted: {}",
                        cfg_copy.journal_type,
                        existing
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                    ),
                    amount,
                )
                .await?;
                sqlx::query(&format!(
                    "UPDATE {} SET status = 'posted', updated_at = now() WHERE id = $1 AND created_by = $2",
                    quote_col(cfg_copy.table)
                ))
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_doc(tx, cfg_copy, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.posted", cfg_copy.resource_type),
                    cfg_copy.resource_type,
                    &id.to_string(),
                    &json!({"id": id, "journal_entry_id": journal_id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn list_revenues(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_docs(&state, &actor, &REVENUE, raw.as_deref()).await
}
async fn create_revenue(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    create_doc(&state, &actor, &REVENUE, body).await
}
async fn show_revenue(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    show_doc(&state, &actor, &REVENUE, id).await
}
async fn update_revenue(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    update_doc(&state, &actor, &REVENUE, id, body).await
}
async fn delete_revenue(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    delete_doc(&state, &actor, &REVENUE, id).await
}
async fn approve_revenue(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    approve_doc(&state, &actor, &REVENUE, id).await
}
async fn post_revenue(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    post_doc(&state, &actor, &REVENUE, id).await
}

async fn list_expenses(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_docs(&state, &actor, &EXPENSE, raw.as_deref()).await
}
async fn create_expense(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    create_doc(&state, &actor, &EXPENSE, body).await
}
async fn show_expense(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    show_doc(&state, &actor, &EXPENSE, id).await
}
async fn update_expense(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    update_doc(&state, &actor, &EXPENSE, id, body).await
}
async fn delete_expense(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    delete_doc(&state, &actor, &EXPENSE, id).await
}
async fn approve_expense(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    approve_doc(&state, &actor, &EXPENSE, id).await
}
async fn post_expense(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    post_doc(&state, &actor, &EXPENSE, id).await
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/account/revenues",
            get(list_revenues).post(create_revenue),
        )
        .route(
            "/api/v1/account/revenues/{id}",
            get(show_revenue).put(update_revenue).delete(delete_revenue),
        )
        .route(
            "/api/v1/account/revenues/{id}/approve",
            post(approve_revenue),
        )
        .route("/api/v1/account/revenues/{id}/post", post(post_revenue))
        .route(
            "/api/v1/account/expenses",
            get(list_expenses).post(create_expense),
        )
        .route(
            "/api/v1/account/expenses/{id}",
            get(show_expense).put(update_expense).delete(delete_expense),
        )
        .route(
            "/api/v1/account/expenses/{id}/approve",
            post(approve_expense),
        )
        .route("/api/v1/account/expenses/{id}/post", post(post_expense))
}
