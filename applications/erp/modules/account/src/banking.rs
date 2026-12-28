use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{
    emit, pg, require, validation_error, visibility, Visibility,
};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::ledger::{
    conflict, create_journal, insert_bank_transaction, not_found, JournalLine,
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

struct TransferInput {
    transfer_date: String,
    from_account_id: i64,
    to_account_id: i64,
    transfer_amount: f64,
    transfer_charges: f64,
    reference_number: Option<String>,
    description: String,
}

fn parse_id(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn parse_num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn parse_transfer(body: &Value) -> Result<TransferInput, AppError> {
    let Some(obj) = body.as_object() else {
        return Err(validation_error(
            "request body must be a JSON object",
            Map::new(),
        ));
    };
    let mut fields = Map::new();
    let transfer_date = obj
        .get("transfer_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&transfer_date) {
        fields.insert(
            "transfer_date".into(),
            json!("a valid YYYY-MM-DD transfer_date is required"),
        );
    }
    let from_account_id = obj.get("from_account_id").and_then(parse_id);
    if from_account_id.is_none() {
        fields.insert("from_account_id".into(), json!("from_account_id is required"));
    }
    let to_account_id = obj.get("to_account_id").and_then(parse_id);
    if to_account_id.is_none() {
        fields.insert("to_account_id".into(), json!("to_account_id is required"));
    }
    if from_account_id.is_some() && from_account_id == to_account_id {
        fields.insert(
            "to_account_id".into(),
            json!("destination account must be different from source account"),
        );
    }
    let transfer_amount = obj.get("transfer_amount").and_then(parse_num);
    if !matches!(transfer_amount, Some(a) if a.is_finite() && a >= 0.01) {
        fields.insert(
            "transfer_amount".into(),
            json!("transfer_amount must be greater than 0"),
        );
    }
    let transfer_charges = match obj.get("transfer_charges") {
        None | Some(Value::Null) => 0.0,
        Some(v) => match parse_num(v) {
            Some(n) if n.is_finite() && n >= 0.0 => n,
            _ => {
                fields.insert(
                    "transfer_charges".into(),
                    json!("transfer_charges must be a number >= 0"),
                );
                0.0
            }
        },
    };
    let reference_number = match obj.get("reference_number") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.len() <= 255 => Some(s.clone()),
        Some(_) => {
            fields.insert(
                "reference_number".into(),
                json!("reference_number must be at most 255 characters"),
            );
            None
        }
    };
    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if description.is_empty() || description.len() > 500 {
        fields.insert(
            "description".into(),
            json!("description is required and must be at most 500 characters"),
        );
    }
    if !fields.is_empty() {
        return Err(validation_error("validation failed", fields));
    }
    Ok(TransferInput {
        transfer_date,
        from_account_id: from_account_id.unwrap_or_default(),
        to_account_id: to_account_id.unwrap_or_default(),
        transfer_amount: transfer_amount.unwrap_or_default(),
        transfer_charges,
        reference_number,
        description,
    })
}

async fn validate_transfer_accounts(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    input: &TransferInput,
) -> Result<(), AppError> {
    let mut fields = Map::new();
    for (key, id) in [
        ("from_account_id", input.from_account_id),
        ("to_account_id", input.to_account_id),
    ] {
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM bank_accounts WHERE id = $1 AND created_by = $2",
        )
        .bind(id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        if exists.is_none() {
            fields.insert(key.into(), json!("bank account does not exist in this company"));
        }
    }
    if fields.is_empty() {
        Ok(())
    } else {
        Err(validation_error("validation failed", fields))
    }
}

async fn fetch_transfer(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let mut qb = QueryBuilder::new(
        "SELECT row_to_json(t) AS row FROM (SELECT t.*, fa.account_name AS from_account_name, \
         ta.account_name AS to_account_name FROM bank_transfers t \
         LEFT JOIN bank_accounts fa ON fa.id = t.from_account_id \
         LEFT JOIN bank_accounts ta ON ta.id = t.to_account_id \
         WHERE t.id = ",
    );
    qb.push_bind(id);
    qb.push(" AND t.created_by = ");
    qb.push_bind(actor.company_id);
    qb.push(") t");
    qb.build_query_scalar()
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)
}

async fn list_transfers(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transfers";
    let snap = require(&state, &actor, "manage-bank-transfers")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "bank-transfers") {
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
        let err: eghil_framework::AppError = e.into();
        problem_response(&err, Some(err_uri))
    })?;
    let page_info = page.clone();
    let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let status = get("status").filter(|s| !s.is_empty() && *s != "all").map(str::to_string);
    let search = get("search").filter(|s| !s.is_empty()).map(str::to_string);
    let sort = match get("sort").unwrap_or("created_at") {
        "transfer_date" => "transfer_date",
        "transfer_amount" => "transfer_amount",
        "status" => "status",
        "id" => "id",
        _ => "created_at",
    };
    let direction = if get("direction").map(str::to_ascii_lowercase).as_deref() == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut sq = QueryBuilder::new("SELECT status, COUNT(*) FROM bank_transfers WHERE created_by = ");
                sq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    sq.push(" AND creator_id = ");
                    sq.push_bind(actor.user.id);
                }
                sq.push(" GROUP BY status");
                let rows = sq.build().fetch_all(&mut **tx).await.map_err(pg)?;
                let mut status_counts = Map::new();
                for row in rows {
                    let status: String = sqlx::Row::try_get(&row, 0).map_err(pg)?;
                    let count: i64 = sqlx::Row::try_get(&row, 1).map_err(pg)?;
                    status_counts.insert(status, json!(count));
                }
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM bank_transfers WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    cq.push(" AND creator_id = ");
                    cq.push_bind(actor.user.id);
                }
                if let Some(st) = &status {
                    cq.push(" AND status = ");
                    cq.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    cq.push(" AND (transfer_number::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR COALESCE(reference_number, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR description::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT t.*, fa.account_name AS from_account_name, \
                     ta.account_name AS to_account_name FROM bank_transfers t \
                     LEFT JOIN bank_accounts fa ON fa.id = t.from_account_id \
                     LEFT JOIN bank_accounts ta ON ta.id = t.to_account_id WHERE t.created_by = ",
                );
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND t.creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                if let Some(st) = &status {
                    qb.push(" AND t.status = ");
                    qb.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    qb.push(" AND (t.transfer_number::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR COALESCE(t.reference_number, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR t.description::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                qb.push(" ORDER BY t.");
                qb.push(sort);
                qb.push(" ");
                qb.push(direction);
                qb.push(" NULLS LAST, t.id DESC LIMIT ");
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

async fn create_transfer(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transfers";
    require(&state, &actor, "create-bank-transfers")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_transfer(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                validate_transfer_accounts(tx, &actor, &input).await?;
                let now = time::OffsetDateTime::now_utc();
                let prefix = format!(
                    "TRF-{:04}-{:02}-",
                    now.year(),
                    u8::from(now.month())
                );
                let next: i32 = sqlx::query_scalar(
                    "SELECT COALESCE(MAX(substring(transfer_number from $2)::int), 0) + 1 \
                     FROM bank_transfers WHERE created_by = $1 AND transfer_number LIKE $3",
                )
                .bind(actor.company_id)
                .bind((prefix.chars().count() + 1) as i32)
                .bind(format!("{prefix}%"))
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let number = format!("{prefix}{next:03}");
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO bank_transfers (transfer_number, transfer_date, from_account_id, \
                     to_account_id, transfer_amount, transfer_charges, reference_number, description, \
                     status, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1, $2::date, $3, $4, $5::float8::numeric, $6::float8::numeric, $7, $8, \
                     'pending', $9, $10, now(), now()) RETURNING id",
                )
                .bind(&number)
                .bind(&input.transfer_date)
                .bind(input.from_account_id)
                .bind(input.to_account_id)
                .bind(input.transfer_amount)
                .bind(input.transfer_charges)
                .bind(&input.reference_number)
                .bind(&input.description)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_transfer(tx, &actor, id)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    "account.bank-transfer.created",
                    "account.bank-transfer",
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

async fn update_transfer(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transfers";
    require(&state, &actor, "edit-bank-transfers")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_transfer(&body).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_transfer(tx, &actor, id)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("pending") {
                    return Err(conflict("only pending transfers can be updated"));
                }
                validate_transfer_accounts(tx, &actor, &input).await?;
                sqlx::query(
                    "UPDATE bank_transfers SET transfer_date = $1::date, from_account_id = $2, \
                     to_account_id = $3, transfer_amount = $4::float8::numeric, \
                     transfer_charges = $5::float8::numeric, reference_number = $6, \
                     description = $7, updated_at = now() WHERE id = $8 AND created_by = $9",
                )
                .bind(&input.transfer_date)
                .bind(input.from_account_id)
                .bind(input.to_account_id)
                .bind(input.transfer_amount)
                .bind(input.transfer_charges)
                .bind(&input.reference_number)
                .bind(&input.description)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_transfer(tx, &actor, id)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    "account.bank-transfer.updated",
                    "account.bank-transfer",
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

async fn delete_transfer(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transfers";
    require(&state, &actor, "delete-bank-transfers")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_transfer(tx, &actor, id)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("pending") {
                    return Err(conflict("only pending transfers can be deleted"));
                }
                sqlx::query("DELETE FROM bank_transfers WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "account.bank-transfer.deleted",
                    "account.bank-transfer",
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

async fn process_transfer(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transfers";
    require(&state, &actor, "process-bank-transfers")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_transfer(tx, &actor, id)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("pending") {
                    return Err(conflict("transfer is not in pending status"));
                }
                let date = existing
                    .get("transfer_date")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let number = existing
                    .get("transfer_number")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let amount = existing
                    .get("transfer_amount")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let charges = existing
                    .get("transfer_charges")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let from_id = existing
                    .get("from_account_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let to_id = existing
                    .get("to_account_id")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let from_gl: Option<i64> = sqlx::query_scalar(
                    "SELECT gl_account_id FROM bank_accounts WHERE id = $1 AND created_by = $2",
                )
                .bind(from_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?
                .flatten();
                let to_gl: Option<i64> = sqlx::query_scalar(
                    "SELECT gl_account_id FROM bank_accounts WHERE id = $1 AND created_by = $2",
                )
                .bind(to_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?
                .flatten();
                let mut fields = Map::new();
                if from_gl.is_none() {
                    fields.insert(
                        "from_account_id".into(),
                        json!("source bank account must have a GL account assigned"),
                    );
                }
                if to_gl.is_none() {
                    fields.insert(
                        "to_account_id".into(),
                        json!("destination bank account must have a GL account assigned"),
                    );
                }
                let charges_gl: Option<i64> = if charges > 0.0 {
                    sqlx::query_scalar(
                        "SELECT id FROM chart_of_accounts WHERE account_code = '5510' \
                         AND created_by = $1 LIMIT 1",
                    )
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                } else {
                    None
                };
                if charges > 0.0 && charges_gl.is_none() {
                    fields.insert(
                        "transfer_charges".into(),
                        json!("bank charges GL account (5510) is required when charges are set"),
                    );
                }
                if !fields.is_empty() {
                    return Err(validation_error("transfer posting validation failed", fields));
                }
                let from_gl = from_gl.unwrap_or_default();
                let to_gl = to_gl.unwrap_or_default();
                let total = amount + charges;
                let mut lines = vec![
                    JournalLine {
                        account_id: to_gl,
                        debit: amount,
                        credit: 0.0,
                        description: format!("Transfer received - {number}"),
                    },
                    JournalLine {
                        account_id: from_gl,
                        debit: 0.0,
                        credit: total,
                        description: format!("Transfer sent - {number}"),
                    },
                ];
                if charges > 0.0 {
                    lines.push(JournalLine {
                        account_id: charges_gl.unwrap_or_default(),
                        debit: charges,
                        credit: 0.0,
                        description: format!("Bank transfer charges - {number}"),
                    });
                }
                let journal_id = create_journal(
                    tx,
                    &actor,
                    &date,
                    &format!("Bank Transfer #{number}"),
                    "automatic",
                    "bank_transfer",
                    id,
                    &lines,
                )
                .await?;
                insert_bank_transaction(
                    tx,
                    &actor,
                    from_id,
                    &date,
                    "debit",
                    &number,
                    &format!("Transfer to bank account #{to_id}"),
                    amount,
                )
                .await?;
                insert_bank_transaction(
                    tx,
                    &actor,
                    to_id,
                    &date,
                    "credit",
                    &number,
                    &format!("Transfer from bank account #{from_id}"),
                    amount,
                )
                .await?;
                if charges > 0.0 {
                    insert_bank_transaction(
                        tx,
                        &actor,
                        from_id,
                        &date,
                        "debit",
                        &format!("{number}-CHARGES"),
                        &format!("Transfer charges for {number}"),
                        charges,
                    )
                    .await?;
                }
                sqlx::query(
                    "UPDATE bank_transfers SET status = 'completed', journal_entry_id = $1, \
                     updated_at = now() WHERE id = $2 AND created_by = $3",
                )
                .bind(journal_id)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_transfer(tx, &actor, id)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    "account.bank-transfer.processed",
                    "account.bank-transfer",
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

async fn list_bank_transactions(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transactions";
    require(&state, &actor, "manage-bank-transactions")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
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
    let bank_account_id: Option<i64> = get("bank_account_id")
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<i64>()
                .map_err(|_| AppError::validation("bank_account_id must be an integer"))
        })
        .transpose()
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let transaction_type = get("transaction_type").filter(|v| !v.is_empty()).map(str::to_string);
    let search = get("search").filter(|v| !v.is_empty()).map(str::to_string);
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM bank_transactions WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if let Some(bid) = bank_account_id {
                    cq.push(" AND bank_account_id = ");
                    cq.push_bind(bid);
                }
                if let Some(tt) = &transaction_type {
                    cq.push(" AND transaction_type = ");
                    cq.push_bind(tt.clone());
                }
                if let Some(term) = &search {
                    cq.push(" AND (COALESCE(reference_number, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR description::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT bt.*, ba.account_name AS bank_account_name \
                     FROM bank_transactions bt LEFT JOIN bank_accounts ba ON ba.id = bt.bank_account_id \
                     WHERE bt.created_by = ",
                );
                qb.push_bind(actor.company_id);
                if let Some(bid) = bank_account_id {
                    qb.push(" AND bt.bank_account_id = ");
                    qb.push_bind(bid);
                }
                if let Some(tt) = &transaction_type {
                    qb.push(" AND bt.transaction_type = ");
                    qb.push_bind(tt.clone());
                }
                if let Some(term) = &search {
                    qb.push(" AND (COALESCE(bt.reference_number, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR bt.description::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                qb.push(" ORDER BY bt.transaction_date DESC, bt.id DESC LIMIT ");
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

async fn mark_reconciled(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = "/api/v1/account/bank-transactions";
    require(&state, &actor, "reconcile-bank-transactions")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE bank_transactions SET reconciliation_status = 'reconciled', \
                     updated_at = now() WHERE id = $1 AND created_by = $2 \
                     AND reconciliation_status = 'unreconciled' RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM bank_transactions \
                     WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if row.is_none() {
                    return Err(not_found());
                }
                if updated.is_none() {
                    return Err(conflict("transaction is not unreconciled"));
                }
                emit(
                    tx,
                    &actor,
                    "account.bank-transaction.reconciled",
                    "account.bank-transaction",
                    &id.to_string(),
                    &json!({"id": id}),
                )
                .await?;
                Ok(row.unwrap_or(Value::Null))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/account/bank-transfers",
            get(list_transfers).post(create_transfer),
        )
        .route(
            "/api/v1/account/bank-transfers/{id}",
            axum::routing::put(update_transfer).delete(delete_transfer),
        )
        .route(
            "/api/v1/account/bank-transfers/{id}/process",
            post(process_transfer),
        )
        .route(
            "/api/v1/account/bank-transactions",
            get(list_bank_transactions),
        )
        .route(
            "/api/v1/account/bank-transactions/{id}/mark-reconciled",
            post(mark_reconciled),
        )
}
