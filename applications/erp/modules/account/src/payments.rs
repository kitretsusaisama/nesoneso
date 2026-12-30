use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder, Row};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{
    emit, pg, require, require_any, validation_error, visibility, Visibility,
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

async fn lookup_account(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    code: &str,
) -> Result<Option<i64>, AppError> {
    sqlx::query_scalar(
        "SELECT id FROM chart_of_accounts WHERE account_code = $1 AND created_by = $2 LIMIT 1",
    )
    .bind(code)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)
}

async fn require_account(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    code: &str,
    fields: &mut Map<String, Value>,
) -> Result<i64, AppError> {
    match lookup_account(tx, actor, code).await? {
        Some(id) => Ok(id),
        None => {
            fields.insert(
                format!("account_{code}"),
                json!(format!("chart of account with code {code} is required")),
            );
            Ok(0)
        }
    }
}

struct PaymentConfig {
    table: &'static str,
    party_col: &'static str,
    number_prefix: &'static str,
    permission_base: &'static str,
    resource_type: &'static str,
    is_vendor: bool,
    path: &'static str,
    invoice_table: &'static str,
    allocation_table: &'static str,
    note_table: &'static str,
    note_app_table: &'static str,
    note_id_col: &'static str,
    note_number_col: &'static str,
}

const VENDOR_PAYMENT: PaymentConfig = PaymentConfig {
    table: "vendor_payments",
    party_col: "vendor_id",
    number_prefix: "VP",
    permission_base: "vendor-payments",
    resource_type: "account.vendor-payment",
    is_vendor: true,
    path: "/api/v1/account/vendor-payments",
    invoice_table: "purchase_invoices",
    allocation_table: "vendor_payment_allocations",
    note_table: "debit_notes",
    note_app_table: "debit_note_applications",
    note_id_col: "debit_note_id",
    note_number_col: "debit_note_number",
};

const CUSTOMER_PAYMENT: PaymentConfig = PaymentConfig {
    table: "customer_payments",
    party_col: "customer_id",
    number_prefix: "CP",
    permission_base: "customer-payments",
    resource_type: "account.customer-payment",
    is_vendor: false,
    path: "/api/v1/account/customer-payments",
    invoice_table: "sales_invoices",
    allocation_table: "customer_payment_allocations",
    note_table: "credit_notes",
    note_app_table: "credit_note_applications",
    note_id_col: "credit_note_id",
    note_number_col: "credit_note_number",
};

struct Allocation {
    invoice_id: i64,
    amount: f64,
}

struct NoteApplication {
    note_id: i64,
    amount: f64,
}

struct PaymentInput {
    payment_date: String,
    party_id: i64,
    bank_account_id: i64,
    reference_number: Option<String>,
    payment_amount: f64,
    notes: Option<String>,
    allocations: Vec<Allocation>,
    note_apps: Vec<NoteApplication>,
}

fn parse_payment(body: &Value, cfg: &PaymentConfig) -> Result<PaymentInput, AppError> {
    let Some(obj) = body.as_object() else {
        return Err(validation_error(
            "request body must be a JSON object",
            Map::new(),
        ));
    };
    let mut fields = Map::new();
    let date = obj
        .get("payment_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !valid_date(&date) || date > today() {
        fields.insert(
            "payment_date".into(),
            json!("payment_date must be a valid date not in the future"),
        );
    }
    let party_id = obj.get(cfg.party_col).and_then(parse_id);
    if party_id.is_none() {
        fields.insert(
            cfg.party_col.into(),
            json!(format!("{} is required", cfg.party_col)),
        );
    }
    let bank_account_id = obj.get("bank_account_id").and_then(parse_id);
    if bank_account_id.is_none() {
        fields.insert("bank_account_id".into(), json!("bank_account_id is required"));
    }
    let reference_number = match obj.get("reference_number") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.len() <= 100 => Some(s.clone()),
        Some(_) => {
            fields.insert(
                "reference_number".into(),
                json!("reference_number must be at most 100 characters"),
            );
            None
        }
    };
    let payment_amount = obj.get("payment_amount").and_then(parse_num);
    if !matches!(payment_amount, Some(a) if a.is_finite() && a >= 0.0) {
        fields.insert(
            "payment_amount".into(),
            json!("payment_amount must be a number >= 0"),
        );
    }
    let notes = match obj.get("notes") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            fields.insert("notes".into(), json!("notes must be a string"));
            None
        }
    };
    let mut allocations = Vec::new();
    let alloc_key = "allocations";
    match obj.get(alloc_key) {
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                let Some(a_obj) = item.as_object() else {
                    fields.insert(
                        format!("allocations.{index}"),
                        json!("each allocation must be an object"),
                    );
                    continue;
                };
                let invoice_id = a_obj.get("invoice_id").and_then(parse_id);
                let amount = a_obj.get("amount").and_then(parse_num);
                match (invoice_id, amount) {
                    (Some(invoice_id), Some(amount)) if amount.is_finite() && amount >= 0.01 => {
                        allocations.push(Allocation { invoice_id, amount });
                    }
                    _ => {
                        fields.insert(
                            format!("allocations.{index}"),
                            json!("invoice_id and amount (>= 0.01) are required"),
                        );
                    }
                }
            }
        }
        Some(_) => {
            fields.insert("allocations".into(), json!("allocations must be an array"));
        }
        None => {}
    }
    let note_key = if cfg.is_vendor { "debit_notes" } else { "credit_notes" };
    let id_key = if cfg.is_vendor { "debit_note_id" } else { "credit_note_id" };
    let mut note_apps = Vec::new();
    match obj.get(note_key) {
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                let Some(n_obj) = item.as_object() else {
                    fields.insert(
                        format!("{note_key}.{index}"),
                        json!("each note application must be an object"),
                    );
                    continue;
                };
                let note_id = n_obj.get(id_key).and_then(parse_id);
                let amount = n_obj.get("amount").and_then(parse_num);
                match (note_id, amount) {
                    (Some(note_id), Some(amount)) if amount.is_finite() && amount >= 0.01 => {
                        note_apps.push(NoteApplication { note_id, amount });
                    }
                    _ => {
                        fields.insert(
                            format!("{note_key}.{index}"),
                            json!(format!("{id_key} and amount (>= 0.01) are required")),
                        );
                    }
                }
            }
        }
        Some(Value::Null) | None => {}
        Some(_) => {
            fields.insert(note_key.into(), json!(format!("{note_key} must be an array")));
        }
    }
    if allocations.is_empty() && note_apps.is_empty() {
        fields.insert(
            "allocations".into(),
            json!("at least one invoice allocation or note application is required"),
        );
    }
    let total_note: f64 = note_apps.iter().map(|n| n.amount).sum();
    let total_alloc: f64 = allocations.iter().map(|a| a.amount).sum();
    if total_note > total_alloc + 0.0001 {
        fields.insert(
            note_key.into(),
            json!("note application amount cannot exceed total invoice allocation amount"),
        );
    }
    if !fields.is_empty() {
        return Err(validation_error("validation failed", fields));
    }
    Ok(PaymentInput {
        payment_date: date,
        party_id: party_id.unwrap_or_default(),
        bank_account_id: bank_account_id.unwrap_or_default(),
        reference_number,
        payment_amount: payment_amount.unwrap_or_default(),
        notes,
        allocations,
        note_apps,
    })
}

async fn fetch_payment(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    cfg: &PaymentConfig,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let sql = format!(
        "SELECT row_to_json(t) AS row FROM (SELECT p.*, u.name AS party_name FROM {table} p \
         LEFT JOIN users u ON u.id = p.{party} WHERE p.id = $1 AND p.created_by = $2) t",
        table = cfg.table,
        party = cfg.party_col
    );
    sqlx::query_scalar(&sql)
        .bind(id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)
}

async fn validate_payment_refs(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    cfg: &PaymentConfig,
    input: &PaymentInput,
) -> Result<(), AppError> {
    let mut fields = Map::new();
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
    for allocation in &input.allocations {
        let invoice: Option<(i64, f64)> = sqlx::query_as(&format!(
            "SELECT {party}, COALESCE(balance_amount, 0)::float8 FROM {table} \
             WHERE id = $1 AND created_by = $2",
            party = cfg.party_col,
            table = cfg.invoice_table
        ))
        .bind(allocation.invoice_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        match invoice {
            None => {
                fields.insert(
                    format!("allocations.{}", allocation.invoice_id),
                    json!("invoice does not exist in this company"),
                );
            }
            Some((party, balance)) => {
                if party != input.party_id {
                    fields.insert(
                        format!("allocations.{}", allocation.invoice_id),
                        json!("invoice does not belong to this vendor/customer"),
                    );
                } else if allocation.amount > balance + 0.0001 {
                    fields.insert(
                        format!("allocations.{}", allocation.invoice_id),
                        json!("allocation amount exceeds invoice balance"),
                    );
                }
            }
        }
    }
    for app in &input.note_apps {
        let note: Option<(i64, f64)> = sqlx::query_as(&format!(
            "SELECT {party}, COALESCE(balance_amount, 0)::float8 FROM {table} \
             WHERE id = $1 AND created_by = $2",
            party = if cfg.is_vendor { "vendor_id" } else { "customer_id" },
            table = cfg.note_table
        ))
        .bind(app.note_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        match note {
            None => {
                fields.insert(
                    format!("{}", app.note_id),
                    json!("note does not exist in this company"),
                );
            }
            Some((party, balance)) => {
                if party != input.party_id {
                    fields.insert(
                        app.note_id.to_string(),
                        json!("note does not belong to this vendor/customer"),
                    );
                } else if app.amount > balance + 0.0001 {
                    fields.insert(
                        app.note_id.to_string(),
                        json!("note application exceeds note balance"),
                    );
                }
            }
        }
    }
    if fields.is_empty() {
        Ok(())
    } else {
        Err(validation_error("validation failed", fields))
    }
}

async fn list_payments(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static PaymentConfig,
    raw: Option<&str>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let snap = require(state, &actor, &format!("manage-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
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
    let party_id = get(cfg.party_col)
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<i64>()
                .map_err(|_| AppError::validation("party id must be an integer"))
        })
        .transpose()
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let bank_account_id = get("bank_account_id")
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<i64>()
                .map_err(|_| AppError::validation("bank_account_id must be an integer"))
        })
        .transpose()
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = get("status")
        .filter(|v| !v.is_empty() && *v != "all")
        .map(str::to_string);
    let search = get("search").filter(|v| !v.is_empty()).map(str::to_string);
    let cfg_copy = cfg;
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut sq = QueryBuilder::new("SELECT status, COUNT(*) FROM ");
                sq.push(cfg_copy.table);
                sq.push(" WHERE created_by = ");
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
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM ");
                cq.push(cfg_copy.table);
                cq.push(" WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    cq.push(" AND creator_id = ");
                    cq.push_bind(actor.user.id);
                }
                if let Some(pid) = party_id {
                    cq.push(" AND ");
                    cq.push(cfg_copy.party_col);
                    cq.push(" = ");
                    cq.push_bind(pid);
                }
                if let Some(bid) = bank_account_id {
                    cq.push(" AND bank_account_id = ");
                    cq.push_bind(bid);
                }
                if let Some(st) = &status {
                    cq.push(" AND status = ");
                    cq.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    cq.push(" AND (payment_number::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR COALESCE(reference_number, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR COALESCE(notes, '') ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT p.*, u.name AS party_name FROM ");
                qb.push(cfg_copy.table);
                qb.push(" p LEFT JOIN users u ON u.id = p.");
                qb.push(cfg_copy.party_col);
                qb.push(" WHERE p.created_by = ");
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND p.creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                if let Some(pid) = party_id {
                    qb.push(" AND p.");
                    qb.push(cfg_copy.party_col);
                    qb.push(" = ");
                    qb.push_bind(pid);
                }
                if let Some(bid) = bank_account_id {
                    qb.push(" AND p.bank_account_id = ");
                    qb.push_bind(bid);
                }
                if let Some(st) = &status {
                    qb.push(" AND p.status = ");
                    qb.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    qb.push(" AND (p.payment_number::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR COALESCE(p.reference_number, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR COALESCE(p.notes, '') ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                qb.push(" ORDER BY p.payment_date DESC, p.id DESC LIMIT ");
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

async fn create_payment(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static PaymentConfig,
    body: Value,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    require(state, &actor, &format!("create-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let input = parse_payment(&body, cfg).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                validate_payment_refs(tx, &actor, cfg_copy, &input).await?;
                let now = time::OffsetDateTime::now_utc();
                let prefix = format!(
                    "{}-{:04}-{:02}-",
                    cfg_copy.number_prefix,
                    now.year(),
                    u8::from(now.month())
                );
                let next: i32 = sqlx::query_scalar(&format!(
                    "SELECT COALESCE(MAX(substring(payment_number from $2)::int), 0) + 1 \
                     FROM {table} WHERE created_by = $1 AND payment_number LIKE $3",
                    table = cfg_copy.table
                ))
                .bind(actor.company_id)
                .bind((prefix.chars().count() + 1) as i32)
                .bind(format!("{prefix}%"))
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let number = format!("{prefix}{next:03}");
                let sql = format!(
                    "INSERT INTO {table} (payment_number, payment_date, {party}, bank_account_id, \
                     reference_number, payment_amount, notes, status, creator_id, created_by, \
                     created_at, updated_at) \
                     VALUES ($1, $2::date, $3, $4, $5, $6::float8::numeric, $7, 'pending', $8, $9, \
                     now(), now()) RETURNING id",
                    table = cfg_copy.table,
                    party = cfg_copy.party_col
                );
                let id: i64 = sqlx::query_scalar(&sql)
                    .bind(&number)
                    .bind(&input.payment_date)
                    .bind(input.party_id)
                    .bind(input.bank_account_id)
                    .bind(&input.reference_number)
                    .bind(input.payment_amount)
                    .bind(&input.notes)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                for allocation in &input.allocations {
                    if cfg_copy.is_vendor {
                        sqlx::query(&format!(
                            "INSERT INTO {table} (payment_id, invoice_id, allocated_amount, created_at, updated_at) \
                             VALUES ($1, $2, $3::float8::numeric, now(), now())",
                            table = cfg_copy.allocation_table
                        ))
                        .bind(id)
                        .bind(allocation.invoice_id)
                        .bind(allocation.amount)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    } else {
                        sqlx::query(&format!(
                            "INSERT INTO {table} (payment_id, invoice_id, allocated_amount, \
                             creator_id, created_by, created_at, updated_at) \
                             VALUES ($1, $2, $3::float8::numeric, $4, $5, now(), now())",
                            table = cfg_copy.allocation_table
                        ))
                        .bind(id)
                        .bind(allocation.invoice_id)
                        .bind(allocation.amount)
                        .bind(actor.user.id)
                        .bind(actor.company_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    }
                }
                for app in &input.note_apps {
                    let sql = format!(
                        "INSERT INTO {table} ({note_col}, payment_id, applied_amount, \
                         application_date, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3::float8::numeric, $4::date, $5, $6, now(), now())",
                        table = cfg_copy.note_app_table,
                        note_col = cfg_copy.note_id_col
                    );
                    sqlx::query(&sql)
                        .bind(app.note_id)
                        .bind(id)
                        .bind(app.amount)
                        .bind(&input.payment_date)
                        .bind(actor.user.id)
                        .bind(actor.company_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                }
                let row = fetch_payment(tx, &actor, cfg_copy, id)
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

async fn show_payment(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static PaymentConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let caps = [
        format!("view-{}", cfg.permission_base),
        format!("manage-{}", cfg.permission_base),
    ];
    let refs: Vec<&str> = caps.iter().map(String::as_str).collect();
    require_any(state, &actor, &refs).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_payment(tx, &actor, cfg_copy, id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&not_found(), Some(err_uri))),
    }
}

async fn delete_payment(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static PaymentConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    require(state, &actor, &format!("delete-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_payment(tx, &actor, cfg_copy, id)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("pending") {
                    return Err(conflict("only pending payments can be deleted"));
                }
                let sql = format!(
                    "DELETE FROM {table} WHERE id = $1 AND created_by = $2",
                    table = cfg_copy.table
                );
                sqlx::query(&sql)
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

async fn update_payment_status(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static PaymentConfig,
    id: i64,
    body: Value,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let cap = if cfg.is_vendor {
        "cleared-vendor-payments"
    } else {
        "cleared-customer-payments"
    };
    require(state, &actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = body
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !matches!(status.as_str(), "cleared" | "cancelled") {
        return Err(problem_response(
            &AppError::validation("status must be cleared or cancelled"),
            Some(err_uri),
        ));
    }
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_payment(tx, &actor, cfg_copy, id)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("pending") {
                    return Err(conflict("only pending payments can change status"));
                }
                if status == "cleared" {
                    let date = existing
                        .get("payment_date")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let number = existing
                        .get("payment_number")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let amount = existing
                        .get("payment_amount")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    let bank_id = existing
                        .get("bank_account_id")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let party_id = existing
                        .get(cfg_copy.party_col)
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let bank_gl: Option<i64> = sqlx::query_scalar(
                        "SELECT gl_account_id FROM bank_accounts WHERE id = $1 AND created_by = $2",
                    )
                    .bind(bank_id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                    .flatten();
                    let mut fields = Map::new();
                    if bank_gl.is_none() {
                        fields.insert(
                            "bank_account_id".into(),
                            json!("bank account must have a GL account assigned"),
                        );
                    }
                    let control_code = if cfg_copy.is_vendor { "2000" } else { "1100" };
                    let control_id =
                        require_account(tx, &actor, control_code, &mut fields).await?;
                    if !fields.is_empty() {
                        return Err(validation_error("payment clearing validation failed", fields));
                    }
                    let bank_gl = bank_gl.unwrap_or_default();
                    let description = format!(
                        "{} Payment #{number}",
                        if cfg_copy.is_vendor { "Vendor" } else { "Customer" }
                    );
                    let lines = if cfg_copy.is_vendor {
                        vec![
                            JournalLine {
                                account_id: control_id,
                                debit: amount,
                                credit: 0.0,
                                description: format!("Payment to vendor {party_id}"),
                            },
                            JournalLine {
                                account_id: bank_gl,
                                debit: 0.0,
                                credit: amount,
                                description: format!("Bank payment - {number}"),
                            },
                        ]
                    } else {
                        vec![
                            JournalLine {
                                account_id: bank_gl,
                                debit: amount,
                                credit: 0.0,
                                description: format!("Bank receipt - {number}"),
                            },
                            JournalLine {
                                account_id: control_id,
                                debit: 0.0,
                                credit: amount,
                                description: format!("Payment from customer {party_id}"),
                            },
                        ]
                    };
                    let journal_id = create_journal(
                        tx,
                        &actor,
                        &date,
                        &description,
                        "automatic",
                        cfg_copy.resource_type,
                        id,
                        &lines,
                    )
                    .await?;
                    insert_bank_transaction(
                        tx,
                        &actor,
                        bank_id,
                        &date,
                        if cfg_copy.is_vendor { "debit" } else { "credit" },
                        &number,
                        &description,
                        amount,
                    )
                    .await?;
                    // Allocate payment against invoices.
                    let alloc_sql = format!(
                        "SELECT invoice_id, allocated_amount::float8 FROM {table} WHERE payment_id = $1",
                        table = cfg_copy.allocation_table
                    );
                    let allocations: Vec<(i64, f64)> =
                        sqlx::query_as(&alloc_sql)
                            .bind(id)
                            .fetch_all(&mut **tx)
                            .await
                            .map_err(pg)?;
                    for (invoice_id, allocated) in allocations {
                        let update_sql = format!(
                            "UPDATE {table} SET paid_amount = paid_amount + $1::float8::numeric, \
                             balance_amount = total_amount - (paid_amount + $1::float8::numeric), \
                             status = CASE WHEN total_amount - (paid_amount + $1::float8::numeric) <= 0 THEN 'paid' \
                                           WHEN paid_amount + $1::float8::numeric > 0 THEN 'partial' ELSE status END, \
                             updated_at = now() WHERE id = $2 AND created_by = $3",
                            table = cfg_copy.invoice_table
                        );
                        sqlx::query(&update_sql)
                            .bind(allocated)
                            .bind(invoice_id)
                            .bind(actor.company_id)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                    }
                    // Apply note applications.
                    let app_sql = format!(
                        "SELECT {note_col}, applied_amount::float8 FROM {table} WHERE payment_id = $1",
                        note_col = cfg_copy.note_id_col,
                        table = cfg_copy.note_app_table
                    );
                    let apps: Vec<(i64, f64)> = sqlx::query_as(&app_sql)
                        .bind(id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                    for (note_id, applied) in apps {
                        let update_sql = format!(
                            "UPDATE {table} SET applied_amount = applied_amount + $1::float8::numeric, \
                             balance_amount = total_amount - (applied_amount + $1::float8::numeric), \
                             status = CASE WHEN total_amount - (applied_amount + $1::float8::numeric) <= 0 THEN 'applied' \
                                           WHEN applied_amount + $1::float8::numeric > 0 THEN 'partial' ELSE status END, \
                             updated_at = now() WHERE id = $2 AND created_by = $3",
                            table = cfg_copy.note_table
                        );
                        sqlx::query(&update_sql)
                            .bind(applied)
                            .bind(note_id)
                            .bind(actor.company_id)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                    }
                    let sql = format!(
                        "UPDATE {table} SET status = 'cleared', updated_at = now() \
                         WHERE id = $1 AND created_by = $2",
                        table = cfg_copy.table
                    );
                    sqlx::query(&sql)
                        .bind(id)
                        .bind(actor.company_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    let _ = journal_id;
                } else {
                    let sql = format!(
                        "UPDATE {table} SET status = 'cancelled', updated_at = now() \
                         WHERE id = $1 AND created_by = $2",
                        table = cfg_copy.table
                    );
                    sqlx::query(&sql)
                        .bind(id)
                        .bind(actor.company_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                }
                let row = fetch_payment(tx, &actor, cfg_copy, id)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.status.updated", cfg_copy.resource_type),
                    cfg_copy.resource_type,
                    &id.to_string(),
                    &json!({"id": id, "status": status}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn outstanding(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static PaymentConfig,
    party_id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let cfg_copy = cfg;
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let invoice_sql = format!(
                    "SELECT row_to_json(t) AS row FROM (SELECT * FROM {table} WHERE {party} = $1 \
                     AND created_by = $2 AND balance_amount > 0 AND status IN ('posted', 'partial') \
                     ORDER BY due_date ASC, id ASC) t",
                    table = cfg_copy.invoice_table,
                    party = cfg_copy.party_col
                );
                let invoices: Vec<Value> = sqlx::query_scalar(&invoice_sql)
                    .bind(party_id)
                    .bind(actor.company_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                let party_note = if cfg_copy.is_vendor {
                    "vendor_id"
                } else {
                    "customer_id"
                };
                let note_sql = format!(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, {number} AS {number}, total_amount::float8 AS total_amount, \
                     balance_amount::float8 AS balance_amount, status FROM {table} WHERE {party} = $1 \
                     AND created_by = $2 AND balance_amount > 0 AND status IN ('approved', 'partial') \
                     ORDER BY id ASC) t",
                    number = cfg_copy.note_number_col,
                    table = cfg_copy.note_table,
                    party = party_note
                );
                let notes: Vec<Value> = sqlx::query_scalar(&note_sql)
                    .bind(party_id)
                    .bind(actor.company_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok((invoices, notes))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (invoices, notes) = outcome;
    let key = if cfg.is_vendor { "debitNotes" } else { "creditNotes" };
    let data = if cfg.is_vendor {
        json!({"invoices": invoices, "debitNotes": notes})
    } else {
        json!({"invoices": invoices, "creditNotes": notes})
    };
    let _ = key;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn list_vendor_payments(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_payments(&state, &actor, &VENDOR_PAYMENT, raw.as_deref()).await
}
async fn create_vendor_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    create_payment(&state, &actor, &VENDOR_PAYMENT, body).await
}
async fn show_vendor_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    show_payment(&state, &actor, &VENDOR_PAYMENT, id).await
}
async fn delete_vendor_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    delete_payment(&state, &actor, &VENDOR_PAYMENT, id).await
}
async fn update_vendor_payment_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    update_payment_status(&state, &actor, &VENDOR_PAYMENT, id, body).await
}
async fn vendor_outstanding(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(vendor_id): Path<i64>,
) -> Result<Response, Response> {
    outstanding(&state, &actor, &VENDOR_PAYMENT, vendor_id).await
}
async fn list_customer_payments(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_payments(&state, &actor, &CUSTOMER_PAYMENT, raw.as_deref()).await
}
async fn create_customer_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    create_payment(&state, &actor, &CUSTOMER_PAYMENT, body).await
}
async fn show_customer_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    show_payment(&state, &actor, &CUSTOMER_PAYMENT, id).await
}
async fn delete_customer_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    delete_payment(&state, &actor, &CUSTOMER_PAYMENT, id).await
}
async fn update_customer_payment_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    update_payment_status(&state, &actor, &CUSTOMER_PAYMENT, id, body).await
}
async fn customer_outstanding(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(customer_id): Path<i64>,
) -> Result<Response, Response> {
    outstanding(&state, &actor, &CUSTOMER_PAYMENT, customer_id).await
}

// Debit and credit notes

struct NoteConfig {
    table: &'static str,
    items_table: &'static str,
    party_col: &'static str,
    number_col: &'static str,
    date_col: &'static str,
    permission_base: &'static str,
    resource_type: &'static str,
    is_debit: bool,
    path: &'static str,
}

const DEBIT_NOTE: NoteConfig = NoteConfig {
    table: "debit_notes",
    items_table: "debit_note_items",
    party_col: "vendor_id",
    number_col: "debit_note_number",
    date_col: "debit_note_date",
    permission_base: "debit-notes",
    resource_type: "account.debit-note",
    is_debit: true,
    path: "/api/v1/account/debit-notes",
};

const CREDIT_NOTE: NoteConfig = NoteConfig {
    table: "credit_notes",
    items_table: "credit_note_items",
    party_col: "customer_id",
    number_col: "credit_note_number",
    date_col: "credit_note_date",
    permission_base: "credit-notes",
    resource_type: "account.credit-note",
    is_debit: false,
    path: "/api/v1/account/credit-notes",
};

async fn list_notes(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static NoteConfig,
    raw: Option<&str>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let snap = require(state, &actor, &format!("manage-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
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
    let party_id = get(cfg.party_col)
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.parse::<i64>()
                .map_err(|_| AppError::validation("party id must be an integer"))
        })
        .transpose()
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = get("status")
        .filter(|v| !v.is_empty() && *v != "all")
        .map(str::to_string);
    let search = get("search").filter(|v| !v.is_empty()).map(str::to_string);
    let cfg_copy = cfg;
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut sq = QueryBuilder::new("SELECT status, COUNT(*) FROM ");
                sq.push(cfg_copy.table);
                sq.push(" WHERE created_by = ");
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
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM ");
                cq.push(cfg_copy.table);
                cq.push(" WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    cq.push(" AND creator_id = ");
                    cq.push_bind(actor.user.id);
                }
                if let Some(pid) = party_id {
                    cq.push(" AND ");
                    cq.push(cfg_copy.party_col);
                    cq.push(" = ");
                    cq.push_bind(pid);
                }
                if let Some(st) = &status {
                    cq.push(" AND status = ");
                    cq.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    cq.push(" AND (");
                    cq.push(cfg_copy.number_col);
                    cq.push("::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(" OR reason::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                    cq.push(")");
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT n.*, u.name AS party_name FROM ");
                qb.push(cfg_copy.table);
                qb.push(" n LEFT JOIN users u ON u.id = n.");
                qb.push(cfg_copy.party_col);
                qb.push(" WHERE n.created_by = ");
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND n.creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                if let Some(pid) = party_id {
                    qb.push(" AND n.");
                    qb.push(cfg_copy.party_col);
                    qb.push(" = ");
                    qb.push_bind(pid);
                }
                if let Some(st) = &status {
                    qb.push(" AND n.status = ");
                    qb.push_bind(st.clone());
                }
                if let Some(term) = &search {
                    qb.push(" AND (n.");
                    qb.push(cfg_copy.number_col);
                    qb.push("::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(" OR n.reason::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                    qb.push(")");
                }
                qb.push(" ORDER BY n.");
                qb.push(cfg_copy.date_col);
                qb.push(" DESC, n.id DESC LIMIT ");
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

async fn fetch_note(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    cfg: &NoteConfig,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let note_sql = format!(
        "SELECT row_to_json(t) AS row FROM (SELECT n.*, u.name AS party_name FROM {table} n \
         LEFT JOIN users u ON u.id = n.{party} WHERE n.id = $1 AND n.created_by = $2) t",
        table = cfg.table,
        party = cfg.party_col
    );
    let Some(mut note): Option<Value> = sqlx::query_scalar(&note_sql)
        .bind(id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?
    else {
        return Ok(None);
    };
    let item_fk = if cfg.is_debit {
        "debit_note_id"
    } else {
        "credit_note_id"
    };
    let items_sql = format!(
        "SELECT row_to_json(t) AS row FROM (SELECT i.*, p.name AS product_name \
         FROM {items} i LEFT JOIN product_service_items p ON p.id = i.product_id \
         WHERE i.{fk} = $1 ORDER BY i.id) t",
        items = cfg.items_table,
        fk = item_fk
    );
    let items: Vec<Value> = sqlx::query_scalar(&items_sql)
        .bind(id)
        .fetch_all(&mut **tx)
        .await
        .map_err(pg)?;
    if let Some(obj) = note.as_object_mut() {
        obj.insert("items".into(), Value::Array(items));
    }
    Ok(Some(note))
}

async fn show_note(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static NoteConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    let caps = [
        format!("view-{}", cfg.permission_base),
        format!("manage-{}", cfg.permission_base),
    ];
    let refs: Vec<&str> = caps.iter().map(String::as_str).collect();
    require_any(state, &actor, &refs).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_note(tx, &actor, cfg_copy, id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&not_found(), Some(err_uri))),
    }
}

async fn approve_note(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static NoteConfig,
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
                let existing = fetch_note(tx, &actor, cfg_copy, id)
                    .await?
                    .ok_or_else(not_found)?;
                if vis == Visibility::Own
                    && existing.get("creator_id").and_then(Value::as_i64) != Some(actor.user.id)
                {
                    return Err(AppError::denied("not allowed to approve this note"));
                }
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(conflict("only draft notes can be approved"));
                }
                let date = existing
                    .get(cfg_copy.date_col)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let number = existing
                    .get(cfg_copy.number_col)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let subtotal = existing
                    .get("subtotal")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let discount = existing
                    .get("discount_amount")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let tax = existing
                    .get("tax_amount")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let total = existing
                    .get("total_amount")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let mut fields = Map::new();
                let lines = if cfg_copy.is_debit {
                    let ap = require_account(tx, &actor, "2000", &mut fields).await?;
                    let inventory = require_account(tx, &actor, "1200", &mut fields).await?;
                    let tax_id = if tax > 0.0 {
                        Some(require_account(tx, &actor, "1500", &mut fields).await?)
                    } else {
                        None
                    };
                    if !fields.is_empty() {
                        return Err(validation_error("note approval validation failed", fields));
                    }
                    let mut lines = vec![
                        JournalLine {
                            account_id: ap,
                            debit: total,
                            credit: 0.0,
                            description: format!("Debit Note - {number}"),
                        },
                        JournalLine {
                            account_id: inventory,
                            debit: 0.0,
                            credit: subtotal - discount,
                            description: "Goods returned to vendor".into(),
                        },
                    ];
                    if let Some(tax_id) = tax_id {
                        lines.push(JournalLine {
                            account_id: tax_id,
                            debit: 0.0,
                            credit: tax,
                            description: "Tax credit from debit note".into(),
                        });
                    }
                    lines
                } else {
                    let ar = require_account(tx, &actor, "1100", &mut fields).await?;
                    let sales = require_account(tx, &actor, "4100", &mut fields).await?;
                    let tax_id = if tax > 0.0 {
                        Some(require_account(tx, &actor, "2210", &mut fields).await?)
                    } else {
                        None
                    };
                    if !fields.is_empty() {
                        return Err(validation_error("note approval validation failed", fields));
                    }
                    let mut lines = vec![
                        JournalLine {
                            account_id: sales,
                            debit: subtotal - discount,
                            credit: 0.0,
                            description: "Credit Note adjustment".into(),
                        },
                    ];
                    if let Some(tax_id) = tax_id {
                        lines.push(JournalLine {
                            account_id: tax_id,
                            debit: tax,
                            credit: 0.0,
                            description: "Tax reduction from credit note".into(),
                        });
                    }
                    lines.push(JournalLine {
                        account_id: ar,
                        debit: 0.0,
                        credit: total,
                        description: format!("Credit Note - {number}"),
                    });
                    lines
                };
                let journal_id = create_journal(
                    tx,
                    &actor,
                    &date,
                    &format!(
                        "{} Note #{number}",
                        if cfg_copy.is_debit { "Debit" } else { "Credit" }
                    ),
                    "automatic",
                    if cfg_copy.is_debit {
                        "debit_note"
                    } else {
                        "credit_note"
                    },
                    id,
                    &lines,
                )
                .await?;
                sqlx::query(&format!(
                    "UPDATE {table} SET status = 'approved', approved_by = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3",
                    table = cfg_copy.table
                ))
                .bind(actor.user.id)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row = fetch_note(tx, &actor, cfg_copy, id)
                    .await?
                    .ok_or_else(not_found)?;
                emit(
                    tx,
                    &actor,
                    &format!("{}.approved", cfg_copy.resource_type),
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

async fn delete_note(
    state: &ErpState,
    actor: &AuthenticatedActor,
    cfg: &'static NoteConfig,
    id: i64,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let err_uri = cfg.path;
    require(state, &actor, &format!("delete-{}", cfg.permission_base))
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let cfg_copy = cfg;
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_note(tx, &actor, cfg_copy, id)
                    .await?
                    .ok_or_else(not_found)?;
                if existing.get("status").and_then(Value::as_str) != Some("draft") {
                    return Err(conflict("only draft notes can be deleted"));
                }
                sqlx::query(&format!(
                    "DELETE FROM {table} WHERE id = $1 AND created_by = $2",
                    table = cfg_copy.table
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

async fn list_debit_notes(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_notes(&state, &actor, &DEBIT_NOTE, raw.as_deref()).await
}
async fn show_debit_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    show_note(&state, &actor, &DEBIT_NOTE, id).await
}
async fn approve_debit_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    approve_note(&state, &actor, &DEBIT_NOTE, id).await
}
async fn delete_debit_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    delete_note(&state, &actor, &DEBIT_NOTE, id).await
}
async fn list_credit_notes(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    list_notes(&state, &actor, &CREDIT_NOTE, raw.as_deref()).await
}
async fn show_credit_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    show_note(&state, &actor, &CREDIT_NOTE, id).await
}
async fn approve_credit_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    approve_note(&state, &actor, &CREDIT_NOTE, id).await
}
async fn delete_credit_note(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    delete_note(&state, &actor, &CREDIT_NOTE, id).await
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/account/vendor-payments",
            get(list_vendor_payments).post(create_vendor_payment),
        )
        .route("/api/v1/account/vendor-payments/store", post(create_vendor_payment))
        .route(
            "/api/v1/account/vendor-payments/vendors/{vendor_id}/outstanding",
            get(vendor_outstanding),
        )
        .route(
            "/api/v1/account/vendor-payments/{id}",
            get(show_vendor_payment).delete(delete_vendor_payment),
        )
        .route(
            "/api/v1/account/vendor-payments/{id}/update-status",
            post(update_vendor_payment_status),
        )
        .route(
            "/api/v1/account/customer-payments",
            get(list_customer_payments).post(create_customer_payment),
        )
        .route(
            "/api/v1/account/customer-payments/customers/{customer_id}/outstanding",
            get(customer_outstanding),
        )
        .route(
            "/api/v1/account/customer-payments/{id}",
            get(show_customer_payment).delete(delete_customer_payment),
        )
        .route(
            "/api/v1/account/customer-payments/{id}/update-status",
            post(update_customer_payment_status),
        )
        .route(
            "/api/v1/account/debit-notes",
            get(list_debit_notes),
        )
        .route(
            "/api/v1/account/debit-notes/{id}",
            get(show_debit_note).delete(delete_debit_note),
        )
        .route(
            "/api/v1/account/debit-notes/{id}/approve",
            post(approve_debit_note),
        )
        .route(
            "/api/v1/account/credit-notes",
            get(list_credit_notes),
        )
        .route(
            "/api/v1/account/credit-notes/{id}",
            get(show_credit_note).delete(delete_credit_note),
        )
        .route(
            "/api/v1/account/credit-notes/{id}/approve",
            post(approve_credit_note),
        )
}
