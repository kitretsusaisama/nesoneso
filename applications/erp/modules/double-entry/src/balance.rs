use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder, Row};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{emit, pg, require, validation_error};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::{today, valid_date};

fn code_num(code: &str) -> i32 {
    code.parse::<i32>().unwrap_or(0)
}

pub(crate) fn section_for(code: &str) -> (&'static str, &'static str) {
    let code = code_num(code);
    match code {
        1000..=1399 => ("assets", "current_assets"),
        1400..=1599 => ("assets", "other_assets"),
        1600..=1999 => ("assets", "fixed_assets"),
        2000..=2499 => ("liabilities", "current_liabilities"),
        2500..=2999 => ("liabilities", "long_term_liabilities"),
        3000..=3999 => ("equity", "equity"),
        _ => ("other", "other"),
    }
}

pub(crate) async fn account_balances_as_of(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    company_id: i64,
    as_of: &str,
) -> Result<Vec<Value>, AppError> {
    sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM ( \
            SELECT c.id, c.account_code, c.account_name, c.normal_balance, \
            CASE \
                WHEN c.normal_balance = 'debit' THEN \
                    COALESCE(c.opening_balance, 0) \
                    + COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN ji.debit_amount ELSE 0 END), 0) \
                    - COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN ji.credit_amount ELSE 0 END), 0) \
                ELSE \
                    COALESCE(c.opening_balance, 0) \
                    + COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN ji.credit_amount ELSE 0 END), 0) \
                    - COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN ji.debit_amount ELSE 0 END), 0) \
            END::float8 AS balance \
            FROM chart_of_accounts c \
            LEFT JOIN journal_entry_items ji ON ji.account_id = c.id \
            LEFT JOIN journal_entries je ON je.id = ji.journal_entry_id \
                AND je.created_by = c.created_by AND je.status = 'posted' \
                AND je.journal_date <= $1::date \
            WHERE c.is_active = true AND c.created_by = $2 \
            GROUP BY c.id, c.account_code, c.account_name, c.normal_balance, c.opening_balance \
            ORDER BY c.account_code \
        ) t",
    )
    .bind(as_of)
    .bind(company_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)
}

async fn fetch_balance_sheet(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let row: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT bs.*, \
         (SELECT COUNT(*) FROM balance_sheet_items bi WHERE bi.balance_sheet_id = bs.id) AS items_count \
         FROM balance_sheets bs WHERE bs.id = $1 AND bs.created_by = $2) t",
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
        "SELECT row_to_json(t) AS row FROM (SELECT bi.*, c.account_code, c.account_name, \
         c.normal_balance FROM balance_sheet_items bi \
         LEFT JOIN chart_of_accounts c ON c.id = bi.account_id \
         WHERE bi.balance_sheet_id = $1 ORDER BY c.account_code) t",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let notes: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT * FROM balance_sheet_notes \
         WHERE balance_sheet_id = $1 ORDER BY note_number, id) t",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let mut grouped: Map<String, Value> = Map::new();
    for item in &items {
        let section = item
            .get("section_type")
            .and_then(Value::as_str)
            .unwrap_or("other")
            .to_string();
        let sub = item
            .get("sub_section")
            .and_then(Value::as_str)
            .unwrap_or("other")
            .to_string();
        let entry = grouped
            .entry(section)
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(sections) = entry.as_object_mut() {
            sections
                .entry(sub.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Some(Value::Array(list)) = sections.get_mut(&sub) {
                list.push(item.clone());
            }
        }
    }
    if let Some(obj) = row.as_object_mut() {
        obj.insert("items".into(), Value::Array(items));
        obj.insert("notes".into(), Value::Array(notes));
        obj.insert("grouped_items".into(), Value::Object(grouped));
    }
    Ok(Some(row))
}

async fn generate_balance_sheet(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    date: &str,
    financial_year: &str,
) -> Result<Value, AppError> {
    let accounts = account_balances_as_of(tx, actor.company_id, date).await?;
    let mut net_income = 0.0_f64;
    let mut retained: Option<(i64, f64)> = None;
    for account in &accounts {
        let code = account
            .get("account_code")
            .and_then(Value::as_str)
            .unwrap_or("");
        let balance = account
            .get("balance")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let num = code_num(code);
        if (4000..=4999).contains(&num) {
            net_income += balance;
        } else if (5000..=5999).contains(&num) {
            net_income -= balance;
        }
        if code == "3200" {
            if let Some(id) = account.get("id").and_then(Value::as_i64) {
                retained = Some((id, balance));
            }
        }
    }
    let mut items: Vec<(i64, &'static str, &'static str, f64)> = Vec::new();
    let mut total_assets = 0.0_f64;
    let mut total_liabilities = 0.0_f64;
    let mut total_equity = 0.0_f64;
    let retained_id = retained.map(|(id, _)| id);
    for account in &accounts {
        let id = account.get("id").and_then(Value::as_i64).unwrap_or(0);
        let code = account
            .get("account_code")
            .and_then(Value::as_str)
            .unwrap_or("");
        let balance = account
            .get("balance")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        if retained_id == Some(id) {
            continue;
        }
        if balance.abs() <= 0.01 {
            continue;
        }
        let (section, sub) = section_for(code);
        if section == "other" {
            continue;
        }
        items.push((id, section, sub, balance));
        match section {
            "assets" => total_assets += balance,
            "liabilities" => total_liabilities += balance,
            "equity" => total_equity += balance,
            _ => {}
        }
    }
    if let Some((id, balance)) = retained {
        let retained_balance = balance + net_income;
        if retained_balance.abs() > 0.01 {
            items.push((id, "equity", "equity", retained_balance));
            total_equity += retained_balance;
        }
    }
    let is_balanced = (total_assets - (total_liabilities + total_equity)).abs() < 0.01;
    let bs_id: i64 = sqlx::query_scalar(
        "INSERT INTO balance_sheets (balance_sheet_date, financial_year, total_assets, \
         total_liabilities, total_equity, is_balanced, status, creator_id, created_by, \
         created_at, updated_at) \
         VALUES ($1::date, $2, $3::float8::numeric, $4::float8::numeric, $5::float8::numeric, \
         $6, 'draft', $7, $8, now(), now()) RETURNING id",
    )
    .bind(date)
    .bind(financial_year)
    .bind(total_assets)
    .bind(total_liabilities)
    .bind(total_equity)
    .bind(is_balanced)
    .bind(actor.user.id)
    .bind(actor.company_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(pg)?;
    for (account_id, section, sub, amount) in items {
        sqlx::query(
            "INSERT INTO balance_sheet_items (balance_sheet_id, account_id, section_type, \
             sub_section, amount, creator_id, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5::float8::numeric, $6, $7, now(), now())",
        )
        .bind(bs_id)
        .bind(account_id)
        .bind(section)
        .bind(sub)
        .bind(amount)
        .bind(actor.user.id)
        .bind(actor.company_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    fetch_balance_sheet(tx, actor, bs_id)
        .await?
        .ok_or_else(|| AppError::not_found("balance sheet"))
}

async fn list_balance_sheets(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "manage-balance-sheets")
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
    let financial_year = get("financial_year")
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let status = get("status")
        .filter(|v| !v.is_empty() && *v != "all")
        .map(str::to_string);
    let sort = match get("sort").unwrap_or("created_at") {
        "balance_sheet_date" => "created_at",
        "financial_year" => "financial_year",
        "total_assets" => "total_assets",
        "id" => "id",
        _ => "created_at",
    }
    .to_string();
    let sort = if sort == "created_at" && get("sort") == Some("balance_sheet_date") {
        "balance_sheet_date".to_string()
    } else {
        sort
    };
    let direction = if get("direction").map(str::to_ascii_lowercase).as_deref() == Some("asc") {
        "ASC"
    } else {
        "DESC"
    }
    .to_string();
    let actor = actor.clone();
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut sq = QueryBuilder::new(
                    "SELECT status, COUNT(*) FROM balance_sheets WHERE created_by = ",
                );
                sq.push_bind(actor.company_id);
                if let Some(fy) = &financial_year {
                    sq.push(" AND financial_year = ");
                    sq.push_bind(fy.clone());
                }
                sq.push(" GROUP BY status");
                let rows = sq.build().fetch_all(&mut **tx).await.map_err(pg)?;
                let mut status_counts = Map::new();
                for row in rows {
                    let st: String = row.try_get(0).map_err(pg)?;
                    let count: i64 = row.try_get(1).map_err(pg)?;
                    status_counts.insert(st, json!(count));
                }
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM balance_sheets WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if let Some(fy) = &financial_year {
                    cq.push(" AND financial_year = ");
                    cq.push_bind(fy.clone());
                }
                if let Some(st) = &status {
                    cq.push(" AND status = ");
                    cq.push_bind(st.clone());
                }
                let total: i64 = cq
                    .build_query_scalar()
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT bs.*, \
                     (SELECT COUNT(*) FROM balance_sheet_items bi WHERE bi.balance_sheet_id = bs.id) AS items_count \
                     FROM balance_sheets bs WHERE bs.created_by = ",
                );
                qb.push_bind(actor.company_id);
                if let Some(fy) = &financial_year {
                    qb.push(" AND bs.financial_year = ");
                    qb.push_bind(fy.clone());
                }
                if let Some(st) = &status {
                    qb.push(" AND bs.status = ");
                    qb.push_bind(st.clone());
                }
                qb.push(" ORDER BY bs.");
                qb.push(sort);
                qb.push(" ");
                qb.push(direction);
                qb.push(" NULLS LAST, bs.id DESC LIMIT ");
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
        let draft = status_counts.get("draft").and_then(Value::as_i64).unwrap_or(0);
        let finalized = status_counts
            .get("finalized")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        obj.insert(
            "summary".into(),
            json!({
                "total": draft + finalized,
                "draft": draft,
                "finalized": finalized,
            }),
        );
        obj.insert("status_counts".into(), Value::Object(status_counts));
    }
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn create_balance_sheet(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "create-balance-sheets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let mut fields = Map::new();
    let date = obj
        .get("balance_sheet_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&date) {
        fields.insert(
            "balance_sheet_date".into(),
            json!("a valid YYYY-MM-DD balance_sheet_date is required"),
        );
    }
    let financial_year = obj
        .get("financial_year")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if financial_year.is_empty() || financial_year.len() > 255 {
        fields.insert(
            "financial_year".into(),
            json!("financial_year is required and must be at most 255 characters"),
        );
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
                let row = generate_balance_sheet(tx, &actor, &date, &financial_year).await?;
                if let Some(id) = row.get("id").and_then(Value::as_i64) {
                    emit(
                        tx,
                        &actor,
                        "double-entry.balance-sheet.created",
                        "double-entry.balance-sheet",
                        &id.to_string(),
                        &json!({"id": id, "financial_year": financial_year}),
                    )
                    .await?;
                }
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn show_balance_sheet(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "view-balance-sheets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_balance_sheet(tx, &actor, id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(
            &AppError::not_found("balance sheet"),
            Some(err_uri),
        )),
    }
}

async fn finalize_balance_sheet(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "finalize-balance-sheets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_balance_sheet(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("balance sheet"))?;
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(AppError::conflict("only draft balance sheets can be finalized"));
                }
                if existing.get("is_balanced").and_then(Value::as_bool) != Some(true) {
                    return Err(AppError::conflict(
                        "balance sheet is not balanced and cannot be finalized",
                    ));
                }
                sqlx::query(
                    "UPDATE balance_sheets SET status = 'finalized', updated_at = now() \
                     WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_balance_sheet(tx, &actor, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("balance sheet"))?;
                emit(
                    tx,
                    &actor,
                    "double-entry.balance-sheet.finalized",
                    "double-entry.balance-sheet",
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

async fn delete_balance_sheet(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "delete-balance-sheets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let status: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM balance_sheets WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(status) = status else {
                    return Err(AppError::not_found("balance sheet"));
                };
                if status != "draft" {
                    return Err(AppError::conflict("only draft balance sheets can be deleted"));
                }
                sqlx::query("DELETE FROM balance_sheets WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "double-entry.balance-sheet.deleted",
                    "double-entry.balance-sheet",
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

async fn add_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "create-balance-sheet-notes")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let mut fields = Map::new();
    let title = obj
        .get("note_title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() || title.len() > 255 {
        fields.insert(
            "note_title".into(),
            json!("note_title is required and must be at most 255 characters"),
        );
    }
    let content = obj
        .get("note_content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if content.is_empty() {
        fields.insert("note_content".into(), json!("note_content is required"));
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
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM balance_sheets WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Err(AppError::not_found("balance sheet"));
                }
                let next_number: i32 = sqlx::query_scalar(
                    "SELECT COALESCE(MAX(note_number), 0) + 1 FROM balance_sheet_notes \
                     WHERE balance_sheet_id = $1",
                )
                .bind(id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let note_id: i64 = sqlx::query_scalar(
                    "INSERT INTO balance_sheet_notes (balance_sheet_id, note_number, note_title, \
                     note_content, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, now(), now()) RETURNING id",
                )
                .bind(id)
                .bind(next_number)
                .bind(&title)
                .bind(&content)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM balance_sheet_notes WHERE id = $1) t",
                )
                .bind(note_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "double-entry.balance-sheet-note.created",
                    "double-entry.balance-sheet-note",
                    &note_id.to_string(),
                    &json!({"id": note_id, "balance_sheet_id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((balance_sheet_id, note_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets";
    require(&state, &actor, "delete-balance-sheet-notes")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM balance_sheet_notes n USING balance_sheets bs \
                     WHERE n.id = $1 AND n.balance_sheet_id = $2 AND bs.id = n.balance_sheet_id \
                     AND bs.created_by = $3 RETURNING n.id",
                )
                .bind(note_id)
                .bind(balance_sheet_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() {
                    return Err(AppError::not_found("balance sheet note"));
                }
                emit(
                    tx,
                    &actor,
                    "double-entry.balance-sheet-note.deleted",
                    "double-entry.balance-sheet-note",
                    &note_id.to_string(),
                    &json!({"id": note_id, "balance_sheet_id": balance_sheet_id}),
                )
                .await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"id": note_id})))).into_response())
}

async fn compare_balance_sheets(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets/compare";
    require(&state, &actor, "create-balance-sheet-comparisons")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let mut fields = Map::new();
    let current_id = obj
        .get("current_period_id")
        .and_then(Value::as_i64);
    let previous_id = obj
        .get("previous_period_id")
        .and_then(Value::as_i64);
    if current_id.is_none() {
        fields.insert("current_period_id".into(), json!("current_period_id is required"));
    }
    if previous_id.is_none() {
        fields.insert(
            "previous_period_id".into(),
            json!("previous_period_id is required"),
        );
    }
    if !fields.is_empty() {
        return Err(problem_response(
            &validation_error("validation failed", fields),
            Some(err_uri),
        ));
    }
    let comparison_date = obj
        .get("comparison_date")
        .and_then(Value::as_str)
        .filter(|s| valid_date(s))
        .map(str::to_string)
        .unwrap_or_else(today);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let current_id = current_id.unwrap_or(0);
                let previous_id = previous_id.unwrap_or(0);
                for (label, bs_id) in [
                    ("current_period_id", current_id),
                    ("previous_period_id", previous_id),
                ] {
                    let exists: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM balance_sheets WHERE id = $1 AND created_by = $2",
                    )
                    .bind(bs_id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if exists.is_none() {
                        let mut errors = Map::new();
                        errors.insert(label.into(), json!("balance sheet does not exist"));
                        return Err(validation_error("validation failed", errors));
                    }
                }
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO comparative_balance_sheets (current_period_id, previous_period_id, \
                     comparison_date, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3::date, $4, $5, now(), now()) RETURNING id",
                )
                .bind(current_id)
                .bind(previous_id)
                .bind(&comparison_date)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM comparative_balance_sheets \
                     WHERE id = $1) t",
                )
                .bind(id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "double-entry.comparative-balance-sheet.created",
                    "double-entry.comparative-balance-sheet",
                    &id.to_string(),
                    &json!({"id": id, "current_period_id": current_id, "previous_period_id": previous_id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn list_comparisons(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets/comparisons";
    require(&state, &actor, "view-balance-sheet-comparisons")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT cb.*, \
                     cp.balance_sheet_date AS current_period_date, cp.financial_year AS current_period_year, \
                     pp.balance_sheet_date AS previous_period_date, pp.financial_year AS previous_period_year \
                     FROM comparative_balance_sheets cb \
                     LEFT JOIN balance_sheets cp ON cp.id = cb.current_period_id \
                     LEFT JOIN balance_sheets pp ON pp.id = cb.previous_period_id \
                     WHERE cb.created_by = $1 ORDER BY cb.created_at DESC NULLS LAST, cb.id DESC) t",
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

async fn show_comparison(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets/comparison";
    require(&state, &actor, "view-balance-sheet-comparisons")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let comparison: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM comparative_balance_sheets \
                     WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(comparison) = comparison else {
                    return Err(AppError::not_found("comparison"));
                };
                let current_id = comparison
                    .get("current_period_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let previous_id = comparison
                    .get("previous_period_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let current = fetch_balance_sheet(tx, &actor, current_id).await?;
                let previous = fetch_balance_sheet(tx, &actor, previous_id).await?;
                Ok(json!({
                    "comparison": comparison,
                    "current_period": current,
                    "previous_period": previous,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn year_end_close(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/balance-sheets/year-end-close";
    require(&state, &actor, "year-end-close")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let mut fields = Map::new();
    let financial_year = obj
        .get("financial_year")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if financial_year.is_empty() || financial_year.len() > 4 {
        fields.insert(
            "financial_year".into(),
            json!("financial_year is required and must be at most 4 characters"),
        );
    }
    let closing_date = obj
        .get("closing_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&closing_date) {
        fields.insert(
            "closing_date".into(),
            json!("a valid YYYY-MM-DD closing_date is required"),
        );
    }
    if !fields.is_empty() {
        return Err(problem_response(
            &validation_error("validation failed", fields),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let next_year = (financial_year.parse::<i32>().unwrap_or(0) + 1).to_string();
                let existing: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM opening_balances WHERE financial_year = $1 AND created_by = $2",
                )
                .bind(&next_year)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                if existing > 0 {
                    return Err(AppError::conflict(format!(
                        "Year-end close for {financial_year} has already been performed."
                    )));
                }
                let accounts = account_balances_as_of(tx, actor.company_id, &closing_date).await?;
                let mut created = 0_i64;
                for account in &accounts {
                    let code = account
                        .get("account_code")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let (section, _) = section_for(code);
                    if section == "other" {
                        continue;
                    }
                    let balance = account
                        .get("balance")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    let account_id = account.get("id").and_then(Value::as_i64).unwrap_or(0);
                    if balance.abs() <= 0.01 {
                        continue;
                    }
                    let normal = account
                        .get("normal_balance")
                        .and_then(Value::as_str)
                        .unwrap_or("debit");
                    let amount = balance.abs();
                    let balance_type = if (balance >= 0.0 && normal == "debit")
                        || (balance < 0.0 && normal == "credit")
                    {
                        "debit"
                    } else {
                        "credit"
                    };
                    sqlx::query(
                        "INSERT INTO opening_balances (account_id, financial_year, opening_balance, \
                         balance_type, effective_date, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3::float8::numeric, $4, ($5::date + 1), $6, $7, now(), now())",
                    )
                    .bind(account_id)
                    .bind(&next_year)
                    .bind(amount)
                    .bind(balance_type)
                    .bind(&closing_date)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    sqlx::query(
                        "UPDATE chart_of_accounts SET opening_balance = $1::float8::numeric, \
                         updated_at = now() WHERE id = $2 AND created_by = $3",
                    )
                    .bind(balance)
                    .bind(account_id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    created += 1;
                }
                emit(
                    tx,
                    &actor,
                    "double-entry.year-end-closed",
                    "double-entry.balance-sheet",
                    &financial_year,
                    &json!({
                        "financial_year": financial_year,
                        "next_financial_year": next_year,
                        "closing_date": closing_date,
                        "opening_balances_created": created,
                    }),
                )
                .await?;
                Ok(json!({
                    "financial_year": financial_year,
                    "next_financial_year": next_year,
                    "closing_date": closing_date,
                    "opening_balances_created": created,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/double-entry/balance-sheets",
            get(list_balance_sheets).post(create_balance_sheet),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/list",
            get(list_balance_sheets),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/comparisons",
            get(list_comparisons),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/comparison/print",
            get(list_comparisons),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/comparison/{id}",
            get(show_comparison),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/compare",
            post(compare_balance_sheets),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/year-end-close",
            post(year_end_close),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/{id}",
            get(show_balance_sheet).delete(delete_balance_sheet),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/{id}/print",
            get(show_balance_sheet),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/{id}/finalize",
            post(finalize_balance_sheet),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/{id}/notes",
            post(add_note),
        )
        .route(
            "/api/v1/double-entry/balance-sheets/{id}/notes/{note_id}",
            axum::routing::delete(delete_note),
        )
}
