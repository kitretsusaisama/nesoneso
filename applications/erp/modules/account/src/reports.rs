use std::collections::BTreeMap;

use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Map, Value};
use sqlx::{Postgres, QueryBuilder};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{pg, require};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::ledger::not_found;

fn today() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    )
}

fn parse_query(raw: Option<&str>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in raw.unwrap_or("").split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.replace("%20", " ").to_string());
        }
    }
    map
}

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

async fn dashboard(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/account/dashboard";
    require(&state, &actor, "manage-account-dashboard")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total_revenue: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(amount), 0)::float8 FROM revenues WHERE created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let total_expense: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(amount), 0)::float8 FROM expenses WHERE created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let total_vendor_payments: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(payment_amount), 0)::float8 FROM vendor_payments \
                     WHERE created_by = $1 AND status = 'cleared'",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let total_customer_payments: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(payment_amount), 0)::float8 FROM customer_payments \
                     WHERE created_by = $1 AND status = 'cleared'",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let bank_balance: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(current_balance), 0)::float8 FROM bank_accounts \
                     WHERE created_by = $1 AND is_active = true",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let recent_revenues: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, revenue_number, revenue_date, \
                     amount::float8 AS amount, description, status FROM revenues WHERE created_by = $1 \
                     ORDER BY created_at DESC NULLS LAST, id DESC LIMIT 5) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let recent_expenses: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, expense_number, expense_date, \
                     amount::float8 AS amount, description, status FROM expenses WHERE created_by = $1 \
                     ORDER BY created_at DESC NULLS LAST, id DESC LIMIT 5) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(json!({
                    "total_revenue": total_revenue,
                    "total_expense": total_expense,
                    "net_profit": total_revenue - total_expense,
                    "total_vendor_payments": total_vendor_payments,
                    "total_customer_payments": total_customer_payments,
                    "bank_balance": bank_balance,
                    "recent_revenues": recent_revenues,
                    "recent_expenses": recent_expenses,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn aging_report(
    state: &ErpState,
    actor: &AuthenticatedActor,
    is_invoice: bool,
    raw: Option<&str>,
) -> Result<Response, Response> {
    let err_uri = if is_invoice {
        "/api/v1/account/reports/invoice-aging"
    } else {
        "/api/v1/account/reports/bill-aging"
    };
    let cap = if is_invoice {
        "view-invoice-aging"
    } else {
        "view-bill-aging"
    };
    require(state, actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw);
    let as_of = params
        .get("as_of_date")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(today);
    if !valid_date(&as_of) {
        return Err(problem_response(
            &AppError::validation("as_of_date must be YYYY-MM-DD"),
            Some(err_uri),
        ));
    }
    let table = if is_invoice {
        "sales_invoices"
    } else {
        "purchase_invoices"
    };
    let party = if is_invoice {
        "customer_id"
    } else {
        "vendor_id"
    };
    let sql = format!(
        "SELECT row_to_json(t) AS row FROM (SELECT i.id, i.invoice_number, i.due_date, \
         COALESCE(i.balance_amount, 0)::float8 AS balance, u.name AS party_name, u.id AS party_id, \
         ($1::date - i.due_date) AS days_overdue FROM {table} i \
         LEFT JOIN users u ON u.id = i.{party} \
         WHERE i.created_by = $2 AND i.status IN ('posted', 'partial') \
         AND COALESCE(i.balance_amount, 0) > 0 ORDER BY i.due_date) t",
    );
    let actor_copy = actor.clone();
    let as_of_for_query = as_of.clone();
    let rows = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(&sql)
                    .bind(&as_of_for_query)
                    .bind(actor_copy.company_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let mut summary = Map::new();
    for key in [
        "current",
        "1_30_days",
        "31_60_days",
        "61_90_days",
        "over_90_days",
        "total",
    ] {
        summary.insert(key.into(), json!(0.0));
    }
    let mut parties: BTreeMap<i64, Value> = BTreeMap::new();
    for row in rows {
        let balance = row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
        let days = row.get("days_overdue").and_then(Value::as_i64).unwrap_or(0);
        let bucket = if days <= 0 {
            "current"
        } else if days <= 30 {
            "1_30_days"
        } else if days <= 60 {
            "31_60_days"
        } else if days <= 90 {
            "61_90_days"
        } else {
            "over_90_days"
        };
        for key in [bucket, "total"] {
            let current = summary.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            summary.insert(key.into(), json!(current + balance));
        }
        let party_id = row.get("party_id").and_then(Value::as_i64).unwrap_or(0);
        let name = row
            .get("party_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let entry = parties.entry(party_id).or_insert_with(|| {
            let mut map = Map::new();
            map.insert("party_id".into(), json!(party_id));
            map.insert("party_name".into(), json!(name));
            for key in [
                "current",
                "1_30_days",
                "31_60_days",
                "61_90_days",
                "over_90_days",
                "total",
            ] {
                map.insert(key.into(), json!(0.0));
            }
            Value::Object(map)
        });
        if let Some(obj) = entry.as_object_mut() {
            for key in [bucket, "total"] {
                let current = obj.get(key).and_then(Value::as_f64).unwrap_or(0.0);
                obj.insert(key.into(), json!(current + balance));
            }
        }
    }
    let data = if is_invoice {
        json!({
            "aging_summary": Value::Object(summary),
            "customers": parties.into_values().collect::<Vec<_>>(),
            "as_of_date": as_of,
        })
    } else {
        json!({
            "aging_summary": Value::Object(summary),
            "vendors": parties.into_values().collect::<Vec<_>>(),
            "as_of_date": as_of,
        })
    };
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn invoice_aging(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    aging_report(&state, &actor, true, raw.as_deref()).await
}

async fn bill_aging(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    aging_report(&state, &actor, false, raw.as_deref()).await
}

async fn tax_summary(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/account/reports/tax-summary";
    require(&state, &actor, "view-tax-summary")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw.as_deref());
    let year = time::OffsetDateTime::now_utc().year();
    let from_date = params
        .get("from_date")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("{year}-01-01"));
    let to_date = params
        .get("to_date")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("{year}-12-31"));
    if !valid_date(&from_date) || !valid_date(&to_date) {
        return Err(problem_response(
            &AppError::validation("from_date and to_date must be YYYY-MM-DD"),
            Some(err_uri),
        ));
    }
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let collected: Vec<(String, f64, f64)> = sqlx::query_as(
                    "SELECT t.tax_name, t.tax_rate::float8, \
                     SUM((i.unit_price * i.quantity - COALESCE(i.discount_amount, 0)) * t.tax_rate / 100)::float8 \
                     FROM sales_invoice_item_taxes t \
                     JOIN sales_invoice_items i ON i.id = t.item_id \
                     JOIN sales_invoices si ON si.id = i.invoice_id \
                     WHERE si.created_by = $1 AND si.status IN ('posted', 'partial', 'paid') \
                     AND si.invoice_date BETWEEN $2::date AND $3::date \
                     GROUP BY t.tax_name, t.tax_rate",
                )
                .bind(actor.company_id)
                .bind(&from_date)
                .bind(&to_date)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let paid: Vec<(String, f64, f64)> = sqlx::query_as(
                    "SELECT t.tax_name, t.tax_rate::float8, \
                     SUM((i.unit_price * i.quantity - COALESCE(i.discount_amount, 0)) * t.tax_rate / 100)::float8 \
                     FROM purchase_invoice_item_taxes t \
                     JOIN purchase_invoice_items i ON i.id = t.item_id \
                     JOIN purchase_invoices pi ON pi.id = i.invoice_id \
                     WHERE pi.created_by = $1 AND pi.status IN ('posted', 'partial', 'paid') \
                     AND pi.invoice_date BETWEEN $2::date AND $3::date \
                     GROUP BY t.tax_name, t.tax_rate",
                )
                .bind(actor.company_id)
                .bind(&from_date)
                .bind(&to_date)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let map_rows = |rows: Vec<(String, f64, f64)>| -> (Vec<Value>, f64) {
                    let mut total = 0.0;
                    let items = rows
                        .into_iter()
                        .map(|(name, rate, amount)| {
                            total += amount;
                            json!({
                                "tax_name": format!("{name} ({rate}%)"),
                                "tax_rate": rate,
                                "amount": amount,
                            })
                        })
                        .collect();
                    (items, total)
                };
                let (collected_items, collected_total) = map_rows(collected);
                let (paid_items, paid_total) = map_rows(paid);
                Ok(json!({
                    "tax_collected": {"items": collected_items, "total": collected_total},
                    "tax_paid": {"items": paid_items, "total": paid_total},
                    "net_tax_liability": collected_total - paid_total,
                    "from_date": from_date,
                    "to_date": to_date,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn balance_report(
    state: &ErpState,
    actor: &AuthenticatedActor,
    is_customer: bool,
    raw: Option<&str>,
) -> Result<Response, Response> {
    let err_uri = if is_customer {
        "/api/v1/account/reports/customer-balance"
    } else {
        "/api/v1/account/reports/vendor-balance"
    };
    let cap = if is_customer {
        "view-customer-balance"
    } else {
        "view-vendor-balance"
    };
    require(state, actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw);
    let as_of = params
        .get("as_of_date")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(today);
    if !valid_date(&as_of) {
        return Err(problem_response(
            &AppError::validation("as_of_date must be YYYY-MM-DD"),
            Some(err_uri),
        ));
    }
    let show_zero = matches!(
        params.get("show_zero_balances").map(String::as_str),
        Some("true") | Some("1")
    );
    let actor_copy = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let user = actor_copy;
                let party_type = if is_customer { "client" } else { "vendor" };
                let parties: Vec<(i64, String, Option<String>)> = sqlx::query_as(
                    "SELECT id, name, email FROM users WHERE created_by = $1 AND \"type\" = $2 ORDER BY id",
                )
                .bind(user.company_id)
                .bind(party_type)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let (invoice_table, return_table, return_venc) = if is_customer {
                    ("sales_invoices", "sales_invoice_returns", "customer_id")
                } else {
                    ("purchase_invoices", "purchase_returns", "vendor_id")
                };
                let mut items = Vec::new();
                let mut total_balance = 0.0;
                for (id, name, email) in parties {
                    let invoiced: f64 = sqlx::query_scalar(&format!(
                        "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM {invoice_table} \
                         WHERE {return_venc} = $1 AND created_by = $2 \
                         AND status IN ('posted', 'partial', 'paid') AND invoice_date <= $3::date"
                    ))
                    .bind(id)
                    .bind(user.company_id)
                    .bind(&as_of)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let balance: f64 = sqlx::query_scalar(&format!(
                        "SELECT COALESCE(SUM(balance_amount), 0)::float8 FROM {invoice_table} \
                         WHERE {return_venc} = $1 AND created_by = $2 \
                         AND status IN ('posted', 'partial', 'paid') AND invoice_date <= $3::date"
                    ))
                    .bind(id)
                    .bind(user.company_id)
                    .bind(&as_of)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let returns: f64 = sqlx::query_scalar(&format!(
                        "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM {return_table} \
                         WHERE {return_venc} = $1 AND created_by = $2 \
                         AND status IN ('approved', 'completed') AND return_date <= $3::date"
                    ))
                    .bind(id)
                    .bind(user.company_id)
                    .bind(&as_of)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if !show_zero && balance.abs() < 0.01 {
                        continue;
                    }
                    total_balance += balance;
                    if is_customer {
                        items.push(json!({
                            "customer_id": id,
                            "customer_name": name,
                            "customer_email": email,
                            "total_invoiced": invoiced,
                            "total_returns": returns,
                            "net_invoiced": invoiced - returns,
                            "total_paid": invoiced - balance,
                            "balance": balance,
                        }));
                    } else {
                        items.push(json!({
                            "vendor_id": id,
                            "vendor_name": name,
                            "vendor_email": email,
                            "total_billed": invoiced,
                            "total_returns": returns,
                            "net_billed": invoiced - returns,
                            "total_paid": invoiced - balance,
                            "balance": balance,
                        }));
                    }
                }
                items.sort_by(|a, b| {
                    let ab = a.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    let bb = b.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    bb.partial_cmp(&ab).unwrap_or(std::cmp::Ordering::Equal)
                });
                Ok(if is_customer {
                    json!({
                        "customers": items,
                        "total_balance": total_balance,
                        "as_of_date": as_of,
                    })
                } else {
                    json!({
                        "vendors": items,
                        "total_balance": total_balance,
                        "as_of_date": as_of,
                    })
                })
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn customer_balance(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    balance_report(&state, &actor, true, raw.as_deref()).await
}

async fn vendor_balance(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    balance_report(&state, &actor, false, raw.as_deref()).await
}

async fn detail_report(
    state: &ErpState,
    actor: &AuthenticatedActor,
    is_customer: bool,
    party_id: i64,
    raw: Option<&str>,
) -> Result<Response, Response> {
    let err_uri = if is_customer {
        "/api/v1/account/reports/customers"
    } else {
        "/api/v1/account/reports/vendors"
    };
    let cap = if is_customer {
        "view-customer-detail-report"
    } else {
        "view-vendor-detail-report"
    };
    require(state, actor, cap).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw);
    let start = params.get("start_date").filter(|s| !s.is_empty()).cloned();
    let end = params.get("end_date").filter(|s| !s.is_empty()).cloned();
    if start.as_deref().is_some_and(|s| !valid_date(s))
        || end.as_deref().is_some_and(|s| !valid_date(s))
    {
        return Err(problem_response(
            &AppError::validation("start_date and end_date must be YYYY-MM-DD"),
            Some(err_uri),
        ));
    }
    let actor_copy = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let user = actor_copy;
                let party_type = if is_customer { "client" } else { "vendor" };
                let party: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email, avatar FROM users \
                     WHERE id = $1 AND created_by = $2 AND \"type\" = $3) t",
                )
                .bind(party_id)
                .bind(user.company_id)
                .bind(party_type)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(party) = party else {
                    return Err(not_found());
                };
                let (invoice_table, return_table, note_table, payment_table, party_col) =
                    if is_customer {
                        (
                            "sales_invoices",
                            "sales_invoice_returns",
                            "credit_notes",
                            "customer_payments",
                            "customer_id",
                        )
                    } else {
                        (
                            "purchase_invoices",
                            "purchase_returns",
                            "debit_notes",
                            "vendor_payments",
                            "vendor_id",
                        )
                    };
                let invoices = fetch_party_rows(
                    tx,
                    party_id,
                    user.company_id,
                    invoice_table,
                    "invoice_date",
                    "id, invoice_number, invoice_date AS date, due_date, subtotal, tax_amount, \
                     total_amount, balance_amount, status",
                    party_col,
                    "'posted', 'partial', 'paid'",
                    start.clone(),
                    end.clone(),
                )
                .await?;
                let returns = fetch_party_rows(
                    tx,
                    party_id,
                    user.company_id,
                    return_table,
                    "return_date",
                    "id, return_number, return_date AS date, subtotal, tax_amount, \
                     total_amount, status",
                    party_col,
                    "'approved', 'completed'",
                    start.clone(),
                    end.clone(),
                )
                .await?;
                let note_date_col = if is_customer {
                    "credit_note_date"
                } else {
                    "debit_note_date"
                };
                let note_select = if is_customer {
                    "id, credit_note_number, credit_note_date AS date, total_amount, \
                     applied_amount, balance_amount, status"
                } else {
                    "id, debit_note_number, debit_note_date AS date, total_amount, \
                     applied_amount, balance_amount, status"
                };
                let notes = fetch_party_rows(
                    tx,
                    party_id,
                    user.company_id,
                    note_table,
                    note_date_col,
                    note_select,
                    party_col,
                    "'approved', 'completed'",
                    start.clone(),
                    end.clone(),
                )
                .await?;
                let payment_select = "p.id, p.payment_number, p.payment_date AS date, \
                     p.payment_amount AS amount, p.reference_number, p.status, \
                     b.account_name AS bank_account";
                let mut pq = QueryBuilder::new(format!(
                    "SELECT row_to_json(t) AS row FROM (SELECT {payment_select} FROM {payment_table} p \
                     LEFT JOIN bank_accounts b ON b.id = p.bank_account_id WHERE p.{party_col} = "
                ));
                pq.push_bind(party_id);
                pq.push(" AND p.created_by = ");
                pq.push_bind(user.company_id);
                if let Some(s) = start.clone() {
                    pq.push(" AND p.payment_date >= ");
                    pq.push_bind(s);
                    pq.push("::date");
                }
                if let Some(e) = end.clone() {
                    pq.push(" AND p.payment_date <= ");
                    pq.push_bind(e);
                    pq.push("::date");
                }
                pq.push(" ORDER BY p.payment_date DESC) t");
                let payments: Vec<Value> = pq
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                let sum_field = |rows: &[Value], key: &str| -> f64 {
                    rows.iter()
                        .filter_map(|r| r.get(key).and_then(Value::as_f64))
                        .sum()
                };
                let total_invoiced = sum_field(&invoices, "total_amount");
                let total_returns = sum_field(&returns, "total_amount");
                let total_notes = sum_field(&notes, "total_amount");
                let total_payments = sum_field(&payments, "amount");
                let balance = sum_field(&invoices, "balance_amount");
                if is_customer {
                    Ok(json!({
                        "customer": party,
                        "date_range": {"start_date": start, "end_date": end},
                        "invoices": invoices,
                        "returns": returns,
                        "credit_notes": notes,
                        "payments": payments,
                        "summary": {
                            "total_invoiced": total_invoiced,
                            "total_returns": total_returns,
                            "total_credit_notes": total_notes,
                            "total_payments": total_payments,
                            "balance": balance,
                        }
                    }))
                } else {
                    Ok(json!({
                        "vendor": party,
                        "date_range": {"start_date": start, "end_date": end},
                        "invoices": invoices,
                        "returns": returns,
                        "debit_notes": notes,
                        "payments": payments,
                        "summary": {
                            "total_invoiced": total_invoiced,
                            "total_returns": total_returns,
                            "total_debit_notes": total_notes,
                            "total_payments": total_payments,
                            "balance": balance,
                        }
                    }))
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn customer_detail(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    detail_report(&state, &actor, true, id, raw.as_deref()).await
}

async fn vendor_detail(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    detail_report(&state, &actor, false, id, raw.as_deref()).await
}

#[allow(clippy::too_many_arguments)]
async fn fetch_party_rows(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    party_id: i64,
    company_id: i64,
    table: &str,
    date_col: &str,
    select: &str,
    party_col: &str,
    statuses: &str,
    start: Option<String>,
    end: Option<String>,
) -> Result<Vec<Value>, AppError> {
    let mut qb = QueryBuilder::new(format!(
        "SELECT row_to_json(t) AS row FROM (SELECT {select} FROM {table} \
         WHERE {party_col} = "
    ));
    qb.push_bind(party_id);
    qb.push(" AND created_by = ");
    qb.push_bind(company_id);
    qb.push(format!(" AND status IN ({statuses})"));
    if let Some(s) = start {
        qb.push(format!(" AND {date_col} >= "));
        qb.push_bind(s);
        qb.push("::date");
    }
    if let Some(e) = end {
        qb.push(format!(" AND {date_col} <= "));
        qb.push_bind(e);
        qb.push("::date");
    }
    qb.push(format!(" ORDER BY {date_col} DESC) t"));
    qb.build_query_scalar()
        .fetch_all(&mut **tx)
        .await
        .map_err(pg)
}


async fn account_bank_accounts_api_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/account/bank-accounts/api/list";
    require(&state, &actor, "manage-bank-accounts")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM bank_accounts WHERE created_by = $1 ORDER BY id DESC) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn account_reports_index(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/account/reports";
    require(&state, &actor, "manage-account-reports")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "reports": [
            {"slug": "invoice-aging", "name": "Invoice Aging"},
            {"slug": "bill-aging", "name": "Bill Aging"},
            {"slug": "tax-summary", "name": "Tax Summary"},
            {"slug": "customer-balance", "name": "Customer Balance"},
            {"slug": "vendor-balance", "name": "Vendor Balance"}
        ]
    })))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/account/dashboard", get(dashboard))
        .route("/api/v1/account/bank-accounts/api/list", get(account_bank_accounts_api_list))
        .route("/api/v1/account/reports", get(account_reports_index))
        .route(
            "/api/v1/account/reports/invoice-aging",
            get(invoice_aging),
        )
        .route("/api/v1/account/reports/bill-aging", get(bill_aging))
        .route("/api/v1/account/reports/tax-summary", get(tax_summary))
        .route(
            "/api/v1/account/reports/customer-balance",
            get(customer_balance),
        )
        .route(
            "/api/v1/account/reports/vendor-balance",
            get(vendor_balance),
        )
        .route(
            "/api/v1/account/reports/customers/{id}",
            get(customer_detail),
        )
        .route(
            "/api/v1/account/reports/vendors/{id}",
            get(vendor_detail),
        )
        .route("/api/v1/dashboard/account", get(dashboard))
        .route("/api/v1/account/reports/invoice-aging/print", get(invoice_aging))
        .route("/api/v1/account/reports/bill-aging/print", get(bill_aging))
        .route("/api/v1/account/reports/tax-summary/print", get(tax_summary))
        .route("/api/v1/account/reports/customer-balance/print", get(customer_balance))
        .route("/api/v1/account/reports/vendor-balance/print", get(vendor_balance))
        .route("/api/v1/account/customers/{id}/print", get(customer_detail))
        .route("/api/v1/account/vendors/{id}/print", get(vendor_detail))
}
