use axum::extract::{Extension, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use sqlx::QueryBuilder;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{pg, require_any};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::balance::account_balances_as_of;
use crate::{current_year, date_range, param_i64, parse_query, valid_date};

fn code_num(code: &str) -> i32 {
    code.parse::<i32>().unwrap_or(0)
}

async fn period_balances(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    company_id: i64,
    from: &str,
    to: &str,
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
                AND je.journal_date BETWEEN $1::date AND $2::date \
            WHERE c.is_active = true AND c.created_by = $3 \
            GROUP BY c.id, c.account_code, c.account_name, c.normal_balance, c.opening_balance \
            ORDER BY c.account_code \
        ) t",
    )
    .bind(from)
    .bind(to)
    .bind(company_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)
}

async fn profit_loss_data(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
) -> Result<Value, Response> {
    let err_uri = "/api/v1/double-entry/profit-loss";
    require_any(
        state,
        actor,
        &["manage-profit-loss", "print-profit-loss", "manage-double-entry"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw);
    let (from_date, to_date) =
        date_range(&params, "from_date", "to_date").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows = period_balances(tx, actor.company_id, &from_date, &to_date).await?;
                let mut revenue = Vec::new();
                let mut expenses = Vec::new();
                let mut total_revenue = 0.0_f64;
                let mut total_expenses = 0.0_f64;
                for row in rows {
                    let code = row
                        .get("account_code")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let balance = row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    if balance.abs() <= 0.01 {
                        continue;
                    }
                    let num = code_num(code);
                    if (4000..=4999).contains(&num) {
                        total_revenue += balance;
                        revenue.push(row);
                    } else if (5000..=5999).contains(&num) {
                        total_expenses += balance;
                        expenses.push(row);
                    }
                }
                Ok(json!({
                    "revenue": revenue,
                    "expenses": expenses,
                    "total_revenue": total_revenue,
                    "total_expenses": total_expenses,
                    "net_profit": total_revenue - total_expenses,
                    "from_date": from_date,
                    "to_date": to_date,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))
}

async fn profit_loss(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let data = profit_loss_data(&state, &actor, raw.as_deref()).await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn trial_balance_data(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
) -> Result<Value, Response> {
    let err_uri = "/api/v1/double-entry/trial-balance";
    require_any(
        state,
        actor,
        &["manage-trial-balance", "print-trial-balance", "manage-double-entry"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw);
    let (from_date, to_date) =
        date_range(&params, "from_date", "to_date").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows = period_balances(tx, actor.company_id, &from_date, &to_date).await?;
                let mut accounts = Vec::new();
                let mut total_debit = 0.0_f64;
                let mut total_credit = 0.0_f64;
                for row in rows {
                    let balance = row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    if balance.abs() <= 0.01 {
                        continue;
                    }
                    let normal = row
                        .get("normal_balance")
                        .and_then(Value::as_str)
                        .unwrap_or("debit");
                    let (debit, credit) = if balance > 0.0 {
                        if normal == "debit" {
                            (balance, 0.0)
                        } else {
                            (0.0, balance)
                        }
                    } else if normal == "debit" {
                        (0.0, balance.abs())
                    } else {
                        (balance.abs(), 0.0)
                    };
                    total_debit += debit;
                    total_credit += credit;
                    accounts.push(json!({
                        "id": row.get("id").cloned().unwrap_or(Value::Null),
                        "account_code": row.get("account_code").cloned().unwrap_or(Value::Null),
                        "account_name": row.get("account_name").cloned().unwrap_or(Value::Null),
                        "debit": debit,
                        "credit": credit,
                    }));
                }
                Ok(json!({
                    "accounts": accounts,
                    "total_debit": (total_debit * 100.0).round() / 100.0,
                    "total_credit": (total_credit * 100.0).round() / 100.0,
                    "is_balanced": (total_debit - total_credit).abs() < 0.01,
                    "from_date": from_date,
                    "to_date": to_date,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))
}

async fn trial_balance(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let data = trial_balance_data(&state, &actor, raw.as_deref()).await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn general_ledger_data(
    state: &ErpState,
    actor: &AuthenticatedActor,
    raw: Option<&str>,
) -> Result<Value, Response> {
    let err_uri = "/api/v1/double-entry/reports/general-ledger";
    require_any(
        state,
        actor,
        &[
            "manage-double-entry-reports",
            "view-general-ledger",
            "print-general-ledger",
            "manage-double-entry",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw);
    let (from_date, to_date) =
        date_range(&params, "from_date", "to_date").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let requested_account = param_i64(&params, "account_id")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let accounts: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, account_code, account_name \
                     FROM chart_of_accounts WHERE created_by = $1 ORDER BY account_code) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let account_id = match requested_account {
                    Some(id) => Some(id),
                    None => accounts
                        .first()
                        .and_then(|a| a.get("id"))
                        .and_then(Value::as_i64),
                };
                let year = current_year();
                let financial_year = json!({
                    "year_start_date": format!("{year}-01-01"),
                    "year_end_date": format!("{year}-12-31"),
                });
                let Some(account_id) = account_id else {
                    return Ok(json!({
                        "data": Value::Null,
                        "accounts": accounts,
                        "selectedAccount": Value::Null,
                        "financialYear": financial_year,
                    }));
                };
                let selected: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM chart_of_accounts \
                     WHERE id = $1 AND created_by = $2) t",
                )
                .bind(account_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let opening: f64 = sqlx::query_scalar(
                    "SELECT (COALESCE((SELECT CASE WHEN balance_type = 'debit' THEN opening_balance \
                     ELSE -opening_balance END::float8 FROM opening_balances \
                     WHERE account_id = $1 AND created_by = $2 ORDER BY id DESC LIMIT 1), 0) \
                     + COALESCE((SELECT SUM(ji.debit_amount - ji.credit_amount)::float8 \
                     FROM journal_entry_items ji JOIN journal_entries je ON je.id = ji.journal_entry_id \
                     WHERE ji.account_id = $1 AND je.created_by = $2 AND je.status = 'posted' \
                     AND je.journal_date < $3::date), 0))::float8",
                )
                .bind(account_id)
                .bind(actor.company_id)
                .bind(&from_date)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT ji.id, je.journal_date, \
                     je.reference_type, je.reference_id, ji.description, \
                     ji.debit_amount::float8 AS debit, ji.credit_amount::float8 AS credit, \
                     c.account_code, c.account_name FROM journal_entry_items ji \
                     JOIN journal_entries je ON je.id = ji.journal_entry_id \
                     JOIN chart_of_accounts c ON c.id = ji.account_id \
                     WHERE ji.account_id = $1 AND je.created_by = $2 AND je.status = 'posted' \
                     AND je.journal_date BETWEEN $3::date AND $4::date \
                     ORDER BY je.journal_date ASC, ji.id ASC) t",
                )
                .bind(account_id)
                .bind(actor.company_id)
                .bind(&from_date)
                .bind(&to_date)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let mut running = opening;
                let mut transactions = Vec::new();
                for row in rows {
                    let debit = row.get("debit").and_then(Value::as_f64).unwrap_or(0.0);
                    let credit = row.get("credit").and_then(Value::as_f64).unwrap_or(0.0);
                    running += debit - credit;
                    transactions.push(json!({
                        "id": row.get("id").cloned().unwrap_or(Value::Null),
                        "date": row.get("journal_date").cloned().unwrap_or(Value::Null),
                        "account_code": row.get("account_code").cloned().unwrap_or(Value::Null),
                        "account_name": row.get("account_name").cloned().unwrap_or(Value::Null),
                        "description": row.get("description").cloned().unwrap_or(Value::Null),
                        "reference_type": row.get("reference_type").cloned().unwrap_or(Value::Null),
                        "reference_id": row.get("reference_id").cloned().unwrap_or(Value::Null),
                        "debit": debit,
                        "credit": credit,
                        "balance": running,
                    }));
                }
                Ok(json!({
                    "data": {
                        "opening_balance": opening,
                        "transactions": transactions,
                        "closing_balance": running,
                    },
                    "accounts": accounts,
                    "selectedAccount": selected.unwrap_or(Value::Null),
                    "financialYear": financial_year,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))
}

async fn general_ledger(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let data = general_ledger_data(&state, &actor, raw.as_deref()).await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn journal_entries_report(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/reports/journal-entry";
    require_any(
        &state,
        &actor,
        &[
            "manage-double-entry-reports",
            "view-journal-entry",
            "print-journal-entry",
            "manage-double-entry",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw.as_deref());
    let (from_date, to_date) =
        date_range(&params, "from_date", "to_date").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = params
        .get("status")
        .filter(|s| !s.is_empty() && s.as_str() != "all")
        .cloned();
    let actor = actor.clone();
    let rows = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT je.* FROM journal_entries je \
                     WHERE je.created_by = ",
                );
                qb.push_bind(actor.company_id);
                qb.push(" AND je.journal_date BETWEEN ");
                qb.push_bind(from_date.clone());
                qb.push("::date AND ");
                qb.push_bind(to_date.clone());
                qb.push("::date");
                if let Some(st) = &status {
                    qb.push(" AND je.status = ");
                    qb.push_bind(st.clone());
                }
                qb.push(" ORDER BY je.journal_date DESC, je.id DESC) t");
                let mut rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                for row in &mut rows {
                    if let Some(entry_id) = row.get("id").and_then(Value::as_i64) {
                        let items: Vec<Value> = sqlx::query_scalar(
                            "SELECT row_to_json(t) AS row FROM (SELECT i.*, \
                             COALESCE(c.account_code, '') AS account_code, \
                             COALESCE(c.account_name, '') AS account_name, \
                             i.debit_amount::float8 AS debit_amount, \
                             i.credit_amount::float8 AS credit_amount FROM journal_entry_items i \
                             LEFT JOIN chart_of_accounts c ON c.id = i.account_id \
                             WHERE i.journal_entry_id = $1 ORDER BY i.id) t",
                        )
                        .bind(entry_id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        let total_debit: f64 = items
                            .iter()
                            .filter_map(|i| i.get("debit_amount").and_then(Value::as_f64))
                            .sum();
                        let total_credit: f64 = items
                            .iter()
                            .filter_map(|i| i.get("credit_amount").and_then(Value::as_f64))
                            .sum();
                        if let Some(obj) = row.as_object_mut() {
                            obj.insert(
                                "journal_number".into(),
                                json!(obj
                                    .get("journal_number")
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                                    .unwrap_or_else(|| format!("JE-{entry_id}"))),
                            );
                            obj.insert("total_debit".into(), json!(total_debit));
                            obj.insert("total_credit".into(), json!(total_credit));
                            obj.insert(
                                "is_balanced".into(),
                                json!((total_debit - total_credit).abs() < 0.01),
                            );
                            obj.insert("items".into(), Value::Array(items));
                        }
                    }
                }
                Ok(rows)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

fn account_type_label(code: &str) -> &'static str {
    let code = code_num(code);
    match code {
        1000..=1999 => "Assets",
        2000..=2999 => "Liabilities",
        3000..=3999 => "Equity",
        4000..=4999 => "Revenue",
        5000..=5999 => "Expenses",
        _ => "Other",
    }
}

async fn account_balance_report(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/reports/account-balance";
    require_any(
        &state,
        &actor,
        &[
            "manage-double-entry-reports",
            "view-account-balance",
            "print-account-balance",
            "manage-double-entry",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw.as_deref());
    let year = current_year();
    let as_of = params
        .get("as_of_date")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("{year}-12-31"));
    if !valid_date(&as_of) {
        return Err(problem_response(
            &AppError::validation("as_of_date must be YYYY-MM-DD"),
            Some(err_uri),
        ));
    }
    let account_type = params
        .get("account_type")
        .filter(|s| !s.is_empty() && s.as_str() != "all")
        .cloned();
    let show_zero = matches!(
        params.get("show_zero_balances").map(String::as_str),
        Some("true") | Some("1")
    );
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows = account_balances_as_of(tx, actor.company_id, &as_of).await?;
                let mut grouped: serde_json::Map<String, Value> = serde_json::Map::new();
                let mut total_debit = 0.0_f64;
                let mut total_credit = 0.0_f64;
                let mut total_net = 0.0_f64;
                for row in rows {
                    let code = row
                        .get("account_code")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let label = account_type_label(code);
                    if let Some(filter) = &account_type {
                        if !filter.eq_ignore_ascii_case(label) {
                            continue;
                        }
                    }
                    let balance = row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    if !show_zero && balance.abs() < 0.01 {
                        continue;
                    }
                    let normal = row
                        .get("normal_balance")
                        .and_then(Value::as_str)
                        .unwrap_or("debit");
                    let (debit, credit) = if balance > 0.0 {
                        if normal == "debit" { (balance, 0.0) } else { (0.0, balance) }
                    } else if normal == "debit" {
                        (0.0, balance.abs())
                    } else {
                        (balance.abs(), 0.0)
                    };
                    let group = grouped
                        .entry(label.to_string())
                        .or_insert_with(|| {
                            json!({
                                "accounts": [],
                                "subtotal_debit": 0.0,
                                "subtotal_credit": 0.0,
                                "subtotal_net": 0.0,
                            })
                        });
                    if let Some(obj) = group.as_object_mut() {
                        if let Some(Value::Array(accounts)) = obj.get_mut("accounts") {
                            accounts.push(json!({
                                "account_code": code,
                                "account_name": row.get("account_name").cloned().unwrap_or(Value::Null),
                                "account_type": label,
                                "debit": debit,
                                "credit": credit,
                                "net_balance": balance,
                            }));
                        }
                        for (key, delta) in [
                            ("subtotal_debit", debit),
                            ("subtotal_credit", credit),
                            ("subtotal_net", balance),
                        ] {
                            let current = obj.get(key).and_then(Value::as_f64).unwrap_or(0.0);
                            obj.insert(key.into(), json!(current + delta));
                        }
                    }
                    total_debit += debit;
                    total_credit += credit;
                    total_net += balance;
                }
                Ok(json!({
                    "grouped": Value::Object(grouped),
                    "totals": {
                        "debit": total_debit,
                        "credit": total_credit,
                        "net": total_net,
                    },
                    "as_of_date": as_of,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn cash_flow_report(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/reports/cash-flow";
    require_any(
        &state,
        &actor,
        &[
            "manage-double-entry-reports",
            "view-cash-flow",
            "print-cash-flow",
            "manage-double-entry",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw.as_deref());
    let (from_date, to_date) =
        date_range(&params, "from_date", "to_date").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let as_of = account_balances_as_of(tx, actor.company_id, &from_date).await?;
                let mut beginning_cash = 0.0_f64;
                for row in &as_of {
                    let code = row
                        .get("account_code")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let num = code_num(code);
                    if (1000..=1099).contains(&num) {
                        beginning_cash += row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    }
                }
                let period_rows = period_balances(tx, actor.company_id, &from_date, &to_date).await?;
                let raw_net = |start: i32, end: i32| -> f64 {
                    let mut total = 0.0;
                    for row in &period_rows {
                        let code = row
                            .get("account_code")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let num = code_num(code);
                        if (start..=end).contains(&num) {
                            let balance =
                                row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                            let normal = row
                                .get("normal_balance")
                                .and_then(Value::as_str)
                                .unwrap_or("debit");
                            total += if normal == "credit" { balance } else { -balance };
                        }
                    }
                    total
                };
                let operating = raw_net(4000, 5999);
                let investing = raw_net(1100, 1999);
                let financing = raw_net(2000, 3999);
                let net_cash_flow = operating + investing + financing;
                Ok(json!({
                    "beginning_cash": beginning_cash,
                    "operating": operating,
                    "investing": investing,
                    "financing": financing,
                    "net_cash_flow": net_cash_flow,
                    "ending_cash": beginning_cash + net_cash_flow,
                    "from_date": from_date,
                    "to_date": to_date,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn expense_report(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/reports/expense-report";
    require_any(
        &state,
        &actor,
        &[
            "manage-double-entry-reports",
            "view-expense-report",
            "print-expense-report",
            "manage-double-entry",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let params = parse_query(raw.as_deref());
    let (from_date, to_date) =
        date_range(&params, "from_date", "to_date").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows = period_balances(tx, actor.company_id, &from_date, &to_date).await?;
                let mut expenses = Vec::new();
                let mut total_expenses = 0.0_f64;
                for row in rows {
                    let code = row
                        .get("account_code")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let num = code_num(code);
                    if !(5000..=5999).contains(&num) {
                        continue;
                    }
                    let balance = row.get("balance").and_then(Value::as_f64).unwrap_or(0.0);
                    if balance.abs() < 0.01 {
                        continue;
                    }
                    let amount = balance.abs();
                    total_expenses += amount;
                    expenses.push(json!({
                        "account_code": code,
                        "account_name": row.get("account_name").cloned().unwrap_or(Value::Null),
                        "amount": amount,
                    }));
                }
                expenses.sort_by(|a, b| {
                    let ab = a.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
                    let bb = b.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
                    bb.partial_cmp(&ab).unwrap_or(std::cmp::Ordering::Equal)
                });
                Ok(json!({
                    "expenses": expenses,
                    "total_expenses": total_expenses,
                    "from_date": from_date,
                    "to_date": to_date,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn reports_index(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/double-entry/reports";
    require_any(&state, &actor, &["manage-double-entry-reports", "manage-double-entry"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let year = current_year();
    let data = json!({
        "financialYear": {
            "year_start_date": format!("{year}-01-01"),
            "year_end_date": format!("{year}-12-31"),
        },
        "reports": [
            "general-ledger",
            "account-statement",
            "journal-entry",
            "account-balance",
            "cash-flow",
            "expense-report",
        ],
    });
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route(
            "/api/v1/double-entry/profit-loss",
            get(profit_loss),
        )
        .route(
            "/api/v1/double-entry/profit-loss/print",
            get(profit_loss),
        )
        .route(
            "/api/v1/double-entry/trial-balance",
            get(trial_balance),
        )
        .route(
            "/api/v1/double-entry/trial-balance/print",
            get(trial_balance),
        )
        .route(
            "/api/v1/double-entry/reports",
            get(reports_index),
        )
        .route(
            "/api/v1/double-entry/reports/general-ledger",
            get(general_ledger),
        )
        .route(
            "/api/v1/double-entry/reports/general-ledger/print",
            get(general_ledger),
        )
        .route(
            "/api/v1/double-entry/reports/account-statement",
            get(general_ledger),
        )
        .route(
            "/api/v1/double-entry/reports/account-statement/print",
            get(general_ledger),
        )
        .route(
            "/api/v1/double-entry/reports/journal-entry",
            get(journal_entries_report),
        )
        .route(
            "/api/v1/double-entry/reports/journal-entry/print",
            get(journal_entries_report),
        )
        .route(
            "/api/v1/double-entry/reports/account-balance",
            get(account_balance_report),
        )
        .route(
            "/api/v1/double-entry/reports/account-balance/print",
            get(account_balance_report),
        )
        .route(
            "/api/v1/double-entry/reports/cash-flow",
            get(cash_flow_report),
        )
        .route(
            "/api/v1/double-entry/reports/cash-flow/print",
            get(cash_flow_report),
        )
        .route(
            "/api/v1/double-entry/reports/expense-report",
            get(expense_report),
        )
        .route(
            "/api/v1/double-entry/reports/expense-report/print",
            get(expense_report),
        )
}
