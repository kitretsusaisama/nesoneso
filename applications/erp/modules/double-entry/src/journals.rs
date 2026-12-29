use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{emit, pg, require_any, validation_error};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::{current_year, valid_date};

#[derive(Clone)]
struct ManualLine {
    account_id: i64,
    description: String,
    debit: f64,
    credit: f64,
}

struct ManualInput {
    journal_date: String,
    description: String,
    reference_type: String,
    items: Vec<ManualLine>,
    total_debit: f64,
    total_credit: f64,
}

fn parse_id(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn parse_num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn parse_manual(body: &Value) -> Result<ManualInput, AppError> {
    let Some(obj) = body.as_object() else {
        return Err(validation_error(
            "request body must be a JSON object",
            Map::new(),
        ));
    };
    let mut fields = Map::new();
    let journal_date = obj
        .get("journal_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&journal_date) {
        fields.insert(
            "journal_date".into(),
            json!("a valid YYYY-MM-DD journal_date is required"),
        );
    }
    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if description.len() < 5 {
        fields.insert(
            "description".into(),
            json!("description is required and must be at least 5 characters"),
        );
    }
    let reference_type = obj
        .get("reference_type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual")
        .to_string();
    if reference_type.len() > 50 {
        fields.insert(
            "reference_type".into(),
            json!("reference_type must be at most 50 characters"),
        );
    }
    let mut lines = Vec::new();
    let mut total_debit = 0.0_f64;
    let mut total_credit = 0.0_f64;
    match obj.get("items") {
        Some(Value::Array(items)) if items.len() >= 2 => {
            for (index, raw) in items.iter().enumerate() {
                let Some(item) = raw.as_object() else {
                    fields.insert(format!("items.{index}"), json!("item must be an object"));
                    continue;
                };
                let account_id = item.get("account_id").and_then(parse_id);
                let debit = match item.get("debit_amount") {
                    None | Some(Value::Null) => Some(0.0),
                    Some(v) => parse_num(v),
                };
                let credit = match item.get("credit_amount") {
                    None | Some(Value::Null) => Some(0.0),
                    Some(v) => parse_num(v),
                };
                let (Some(account_id), Some(debit), Some(credit)) = (account_id, debit, credit)
                else {
                    fields.insert(
                        format!("items.{index}"),
                        json!("account_id and numeric debit_amount/credit_amount are required"),
                    );
                    continue;
                };
                if debit < 0.0 || credit < 0.0 || !debit.is_finite() || !credit.is_finite() {
                    fields.insert(
                        format!("items.{index}"),
                        json!("debit_amount and credit_amount must be >= 0"),
                    );
                    continue;
                }
                if (debit > 0.0 && credit > 0.0) || (debit == 0.0 && credit == 0.0) {
                    fields.insert(
                        format!("items.{index}"),
                        json!("each line must have either a debit or a credit amount, not both or neither"),
                    );
                    continue;
                }
                let line_description = item
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                total_debit += debit;
                total_credit += credit;
                lines.push(ManualLine {
                    account_id,
                    description: line_description,
                    debit,
                    credit,
                });
            }
        }
        Some(Value::Array(items)) if items.len() < 2 => {
            fields.insert("items".into(), json!("at least 2 line items are required"));
        }
        Some(_) => {
            fields.insert("items".into(), json!("items must be an array"));
        }
        None => {
            fields.insert("items".into(), json!("items are required"));
        }
    }
    if fields.is_empty() && (total_debit - total_credit).abs() > 0.01 {
        fields.insert(
            "items".into(),
            json!("journal entry is not balanced; debit and credit must be equal"),
        );
    }
    if !fields.is_empty() {
        return Err(validation_error("validation failed", fields));
    }
    Ok(ManualInput {
        journal_date,
        description,
        reference_type,
        items: lines,
        total_debit,
        total_credit,
    })
}

async fn validate_accounts(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    lines: &[ManualLine],
) -> Result<(), AppError> {
    let mut fields = Map::new();
    for (index, line) in lines.iter().enumerate() {
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM chart_of_accounts WHERE id = $1 AND created_by = $2",
        )
        .bind(line.account_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        if exists.is_none() {
            fields.insert(
                format!("items.{index}.account_id"),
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

async fn fetch_entry(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let row: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT je.*, \
         (SELECT COUNT(*) FROM journal_entry_items i WHERE i.journal_entry_id = je.id) AS items_count \
         FROM journal_entries je WHERE je.id = $1 AND je.created_by = $2) t",
    )
    .bind(id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(mut row) = row else {
        return Ok(None);
    };
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT i.*, c.account_code, c.account_name, \
         i.debit_amount::float8 AS debit_amount, i.credit_amount::float8 AS credit_amount \
         FROM journal_entry_items i LEFT JOIN chart_of_accounts c ON c.id = i.account_id \
         WHERE i.journal_entry_id = $1 ORDER BY i.id) t",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(obj) = row.as_object_mut() {
        obj.insert("items".into(), Value::Array(items));
    }
    Ok(Some(row))
}

async fn list_entries(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
    only_manual: bool,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/ledger-summary";
    require_any(
        state,
        actor,
        &["manage-ledger-summary", "manage-double-entry", "print-ledger-summary"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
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
    let status = get("status")
        .filter(|v| !v.is_empty() && *v != "all")
        .map(str::to_string);
    let date_from = get("date_from")
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let date_to = get("date_to")
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    if date_from.as_deref().is_some_and(|d| !valid_date(d))
        || date_to.as_deref().is_some_and(|d| !valid_date(d))
    {
        return Err(problem_response(
            &AppError::validation("date_from and date_to must be YYYY-MM-DD"),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM journal_entries je WHERE je.created_by = ");
                cq.push_bind(actor.company_id);
                if only_manual {
                    cq.push(" AND je.entry_type = 'manual'");
                }
                if let Some(term) = &search {
                    cq.push(" AND (je.journal_number ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR je.description ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                if let Some(st) = &status {
                    cq.push(" AND je.status = ");
                    cq.push_bind(st.clone());
                }
                if let Some(df) = &date_from {
                    cq.push(" AND je.journal_date >= ");
                    cq.push_bind(df.clone());
                    cq.push("::date");
                }
                if let Some(dt) = &date_to {
                    cq.push(" AND je.journal_date <= ");
                    cq.push_bind(dt.clone());
                    cq.push("::date");
                }
                let total: i64 = cq
                    .build_query_scalar()
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT je.*, \
                     (SELECT COUNT(*) FROM journal_entry_items i WHERE i.journal_entry_id = je.id) AS items_count \
                     FROM journal_entries je WHERE je.created_by = ",
                );
                qb.push_bind(actor.company_id);
                if only_manual {
                    qb.push(" AND je.entry_type = 'manual'");
                }
                if let Some(term) = &search {
                    qb.push(" AND (je.journal_number ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR je.description ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                if let Some(st) = &status {
                    qb.push(" AND je.status = ");
                    qb.push_bind(st.clone());
                }
                if let Some(df) = &date_from {
                    qb.push(" AND je.journal_date >= ");
                    qb.push_bind(df.clone());
                    qb.push("::date");
                }
                if let Some(dt) = &date_to {
                    qb.push(" AND je.journal_date <= ");
                    qb.push_bind(dt.clone());
                    qb.push("::date");
                }
                qb.push(" ORDER BY je.journal_date DESC, je.id DESC LIMIT ");
                qb.push_bind(page.limit() as i64);
                qb.push(" OFFSET ");
                qb.push_bind(page.offset() as i64);
                qb.push(") t");
                let mut rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                for row in &mut rows {
                    if let Some(entry_id) = row.get("id").and_then(Value::as_i64) {
                        let items: Vec<Value> = sqlx::query_scalar(
                            "SELECT row_to_json(t) AS row FROM (SELECT i.*, c.account_code, \
                             c.account_name, i.debit_amount::float8 AS debit_amount, \
                             i.credit_amount::float8 AS credit_amount FROM journal_entry_items i \
                             LEFT JOIN chart_of_accounts c ON c.id = i.account_id \
                             WHERE i.journal_entry_id = $1 ORDER BY i.id) t",
                        )
                        .bind(entry_id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        if let Some(obj) = row.as_object_mut() {
                            obj.insert("items".into(), Value::Array(items));
                        }
                    }
                }
                let accounts: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, account_code, account_name \
                     FROM chart_of_accounts WHERE created_by = $1 ORDER BY account_code) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok((rows, total, accounts))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (rows, total, accounts) = outcome;
    let p = HttpPage::new(rows, page_info.page, page_info.per_page, Some(total as u64));
    let mut meta = p.meta();
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("accounts".into(), Value::Array(accounts));
    }
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn ledger_summary(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_entries(&state, &actor, raw.as_deref(), false).await
}

async fn list_manual_entries(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_entries(&state, &actor, raw.as_deref(), true).await
}

async fn next_journal_number(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    company_id: i64,
) -> Result<String, AppError> {
    let year = current_year();
    let prefix = format!("JE-{year}-");
    let next: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(substring(journal_number from $2)::int), 0) + 1 \
         FROM journal_entries WHERE created_by = $1 AND journal_number LIKE $3",
    )
    .bind(company_id)
    .bind((prefix.chars().count() + 1) as i32)
    .bind(format!("{prefix}%"))
    .fetch_one(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(format!("{prefix}{next:03}"))
}

async fn create_manual_entry(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/ledger-summary/manual-journal-entries";
    require_any(&state, &actor, &["manage-ledger-summary", "manage-double-entry"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_manual(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                validate_accounts(tx, &actor, &input.items).await?;
                let number = next_journal_number(tx, actor.company_id).await?;
                let entry_id: i64 = sqlx::query_scalar(
                    "INSERT INTO journal_entries (journal_number, journal_date, entry_type, \
                     reference_type, reference_id, description, total_debit, total_credit, status, \
                     creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2::date, 'manual', $3, NULL, $4, $5::float8::numeric, \
                     $6::float8::numeric, 'draft', $7, $8, now(), now()) RETURNING id",
                )
                .bind(&number)
                .bind(&input.journal_date)
                .bind(&input.reference_type)
                .bind(&input.description)
                .bind(input.total_debit)
                .bind(input.total_credit)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                for line in &input.items {
                    sqlx::query(
                        "INSERT INTO journal_entry_items (journal_entry_id, account_id, description, \
                         debit_amount, credit_amount, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4::float8::numeric, $5::float8::numeric, $6, $7, now(), now())",
                    )
                    .bind(entry_id)
                    .bind(line.account_id)
                    .bind(&line.description)
                    .bind(line.debit)
                    .bind(line.credit)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                let row = fetch_entry(tx, &actor, entry_id)
                    .await?
                    .ok_or_else(|| AppError::not_found("journal entry"))?;
                emit(
                    tx,
                    &actor,
                    "double-entry.manual-journal-entry.created",
                    "double-entry.manual-journal-entry",
                    &entry_id.to_string(),
                    &json!({"id": entry_id, "journal_number": number}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn show_manual_entry(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/ledger-summary/manual-journal-entries";
    require_any(&state, &actor, &["manage-ledger-summary", "manage-double-entry"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row = fetch_entry(tx, &actor, id).await?;
                match row {
                    Some(row) if row.get("entry_type").and_then(Value::as_str) == Some("manual") => {
                        Ok(row)
                    }
                    _ => Err(AppError::not_found("manual journal entry")),
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_manual_entry(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/ledger-summary/manual-journal-entries";
    require_any(&state, &actor, &["manage-ledger-summary", "manage-double-entry"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_manual(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_entry(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("manual journal entry"))?;
                if existing.get("entry_type").and_then(Value::as_str) != Some("manual") {
                    return Err(AppError::not_found("manual journal entry"));
                }
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(AppError::conflict("only draft journal entries can be updated"));
                }
                validate_accounts(tx, &actor, &input.items).await?;
                sqlx::query(
                    "UPDATE journal_entries SET journal_date = $1::date, reference_type = $2, \
                     description = $3, total_debit = $4::float8::numeric, \
                     total_credit = $5::float8::numeric, updated_at = now() \
                     WHERE id = $6 AND created_by = $7",
                )
                .bind(&input.journal_date)
                .bind(&input.reference_type)
                .bind(&input.description)
                .bind(input.total_debit)
                .bind(input.total_credit)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                sqlx::query("DELETE FROM journal_entry_items WHERE journal_entry_id = $1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                for line in &input.items {
                    sqlx::query(
                        "INSERT INTO journal_entry_items (journal_entry_id, account_id, description, \
                         debit_amount, credit_amount, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4::float8::numeric, $5::float8::numeric, $6, $7, now(), now())",
                    )
                    .bind(id)
                    .bind(line.account_id)
                    .bind(&line.description)
                    .bind(line.debit)
                    .bind(line.credit)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                let row = fetch_entry(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("manual journal entry"))?;
                emit(
                    tx,
                    &actor,
                    "double-entry.manual-journal-entry.updated",
                    "double-entry.manual-journal-entry",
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

async fn delete_manual_entry(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/ledger-summary/manual-journal-entries";
    require_any(&state, &actor, &["manage-ledger-summary", "manage-double-entry"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_entry(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("manual journal entry"))?;
                if existing.get("entry_type").and_then(Value::as_str) != Some("manual") {
                    return Err(AppError::not_found("manual journal entry"));
                }
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(AppError::conflict("only draft journal entries can be deleted"));
                }
                sqlx::query("DELETE FROM journal_entry_items WHERE journal_entry_id = $1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                sqlx::query("DELETE FROM journal_entries WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "double-entry.manual-journal-entry.deleted",
                    "double-entry.manual-journal-entry",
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

async fn post_manual_entry(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/ledger-summary/manual-journal-entries";
    require_any(&state, &actor, &["manage-ledger-summary", "manage-double-entry"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_entry(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("manual journal entry"))?;
                if existing.get("entry_type").and_then(Value::as_str) != Some("manual") {
                    return Err(AppError::not_found("manual journal entry"));
                }
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(AppError::conflict("only draft journal entries can be posted"));
                }
                let total_debit = existing
                    .get("total_debit")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let total_credit = existing
                    .get("total_credit")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                if (total_debit - total_credit).abs() > 0.01 {
                    return Err(AppError::conflict(
                        "journal entry is not balanced. Debit and credit must be equal.",
                    ));
                }
                sqlx::query(
                    "UPDATE journal_entries SET status = 'posted', updated_at = now() \
                     WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let lines: Vec<(i64, f64, f64)> = sqlx::query_as(
                    "SELECT account_id, debit_amount::float8, credit_amount::float8 \
                     FROM journal_entry_items WHERE journal_entry_id = $1",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                for (account_id, debit, credit) in lines {
                    sqlx::query(
                        "UPDATE chart_of_accounts SET current_balance = current_balance + \
                         CASE WHEN normal_balance = 'debit' THEN ($1::float8 - $2::float8) \
                              ELSE ($2::float8 - $1::float8) END::numeric, updated_at = now() \
                         WHERE id = $3 AND created_by = $4",
                    )
                    .bind(debit)
                    .bind(credit)
                    .bind(account_id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                let row = fetch_entry(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("manual journal entry"))?;
                emit(
                    tx,
                    &actor,
                    "double-entry.manual-journal-entry.posted",
                    "double-entry.manual-journal-entry",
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

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/double-entry/ledger-summary",
            get(ledger_summary),
        )
        .route(
            "/api/v1/double-entry/ledger-summary/print",
            get(ledger_summary),
        )
        .route(
            "/api/v1/double-entry/ledger-summary/manual-journal-entries",
            get(list_manual_entries).post(create_manual_entry),
        )
        .route(
            "/api/v1/double-entry/ledger-summary/manual-journal-entries/{id}",
            get(show_manual_entry)
                .put(update_manual_entry)
                .delete(delete_manual_entry),
        )
        .route(
            "/api/v1/double-entry/ledger-summary/manual-journal-entries/{id}/post",
            post(post_manual_entry),
        )
}
