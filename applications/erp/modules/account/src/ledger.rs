use eghil_framework::AppError;
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::pg;

pub struct JournalLine {
    pub account_id: i64,
    pub debit: f64,
    pub credit: f64,
    pub description: String,
}

#[allow(clippy::too_many_arguments)]
pub async fn create_journal(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    journal_date: &str,
    description: &str,
    entry_type: &str,
    reference_type: &str,
    reference_id: i64,
    lines: &[JournalLine],
) -> Result<i64, AppError> {
    let total_debit: f64 = lines.iter().map(|l| l.debit).sum();
    let total_credit: f64 = lines.iter().map(|l| l.credit).sum();
    if !total_debit.is_finite()
        || !total_credit.is_finite()
        || (total_debit - total_credit).abs() > 0.0001
        || total_debit <= 0.0
    {
        return Err(AppError::validation(
            "journal entry debit and credit totals must balance and be positive",
        ));
    }
    for line in lines {
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM chart_of_accounts WHERE id = $1 AND created_by = $2",
        )
        .bind(line.account_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        if exists.is_none() {
            let mut fields = serde_json::Map::new();
            fields.insert(
                "account_id".into(),
                json!("chart of account does not exist in this company"),
            );
            return Err(erp_core_platform::crud::validation_error(
                "validation failed",
                fields,
            ));
        }
    }
    let journal_number = format!("JE-{}", &Uuid::now_v7().simple().to_string()[..20]);
    let journal_id: i64 = sqlx::query_scalar(
        "INSERT INTO journal_entries (journal_number, journal_date, entry_type, reference_type, \
         reference_id, description, total_debit, total_credit, status, creator_id, created_by, \
         created_at, updated_at) \
         VALUES ($1, $2::date, $3, $4, $5, $6, $7::float8::numeric, $8::float8::numeric, \
         'posted', $9, $10, now(), now()) RETURNING id",
    )
    .bind(&journal_number)
    .bind(journal_date)
    .bind(entry_type)
    .bind(reference_type)
    .bind(reference_id)
    .bind(description)
    .bind(total_debit)
    .bind(total_credit)
    .bind(actor.user.id)
    .bind(actor.company_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(pg)?;
    for line in lines {
        sqlx::query(
            "INSERT INTO journal_entry_items (journal_entry_id, account_id, description, \
             debit_amount, credit_amount, creator_id, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4::float8::numeric, $5::float8::numeric, $6, $7, now(), now())",
        )
        .bind(journal_id)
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
    // Update account balances respecting normal balance direction.
    for line in lines {
        let normal: Option<String> = sqlx::query_scalar(
            "SELECT normal_balance FROM chart_of_accounts WHERE id = $1 AND created_by = $2",
        )
        .bind(line.account_id)
        .bind(actor.company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?;
        let delta = if normal.as_deref() == Some("credit") {
            line.credit - line.debit
        } else {
            line.debit - line.credit
        };
        sqlx::query(
            "UPDATE chart_of_accounts SET current_balance = current_balance + $1::float8::numeric, \
             updated_at = now() WHERE id = $2 AND created_by = $3",
        )
        .bind(delta)
        .bind(line.account_id)
        .bind(actor.company_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(journal_id)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_bank_transaction(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    bank_account_id: i64,
    transaction_date: &str,
    transaction_type: &str,
    reference_number: &str,
    description: &str,
    amount: f64,
) -> Result<(), AppError> {
    let account: Option<(f64,)> = sqlx::query_as(
        "SELECT COALESCE(current_balance, 0)::float8 FROM bank_accounts \
         WHERE id = $1 AND created_by = $2 AND is_active = true",
    )
    .bind(bank_account_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some((balance,)) = account else {
        let mut fields = serde_json::Map::new();
        fields.insert(
            "bank_account_id".into(),
            json!("active bank account does not exist in this company"),
        );
        return Err(erp_core_platform::crud::validation_error(
            "validation failed",
            fields,
        ));
    };
    let signed = if transaction_type == "debit" {
        -amount
    } else {
        amount
    };
    let running = balance + signed;
    sqlx::query(
        "INSERT INTO bank_transactions (bank_account_id, transaction_date, transaction_type, \
         reference_number, description, amount, running_balance, transaction_status, \
         reconciliation_status, created_by, created_at, updated_at) \
         VALUES ($1, $2::date, $3, $4, $5, $6::float8::numeric, $7::float8::numeric, \
         'cleared', 'unreconciled', $8, now(), now())",
    )
    .bind(bank_account_id)
    .bind(transaction_date)
    .bind(transaction_type)
    .bind(reference_number)
    .bind(description)
    .bind(amount)
    .bind(running)
    .bind(actor.company_id)
    .execute(&mut **tx)
    .await
    .map_err(pg)?;
    sqlx::query(
        "UPDATE bank_accounts SET current_balance = COALESCE(current_balance, 0) + $1::float8::numeric, \
         updated_at = now() WHERE id = $2 AND created_by = $3",
    )
    .bind(signed)
    .bind(bank_account_id)
    .bind(actor.company_id)
    .execute(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(())
}

pub fn bad_request(message: impl Into<String>) -> AppError {
    AppError::validation(message)
}

pub fn not_found() -> AppError {
    AppError::not_found("record")
}

pub fn conflict(message: impl Into<String>) -> AppError {
    AppError::conflict(message)
}

pub fn json_row(row: Value) -> Value {
    row
}
