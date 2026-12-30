use axum::response::Response;
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::pg;
use erp_core_platform::error::problem_response;

pub async fn load_settings(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    prefix: Option<&str>,
) -> Result<Value, AppError> {
    let rows: Vec<(String, Option<String>)> = if let Some(prefix) = prefix {
        sqlx::query_as("SELECT key, value FROM settings WHERE created_by = $1 AND key LIKE $2 ORDER BY key")
            .bind(company_id)
            .bind(format!("{prefix}%"))
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?
    } else {
        sqlx::query_as("SELECT key, value FROM settings WHERE created_by = $1 ORDER BY key")
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?
    };
    let mut map = serde_json::Map::new();
    for (k, v) in rows {
        map.insert(k, json!(v.unwrap_or_default()));
    }
    Ok(Value::Object(map))
}

pub async fn save_setting(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    key: &str,
    value: &str,
    is_public: bool,
) -> Result<(), AppError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM settings WHERE key = $1 AND created_by = $2 LIMIT 1",
    )
    .bind(key)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(id) = existing {
        sqlx::query("UPDATE settings SET value = $1, is_public = $2, updated_at = now() WHERE id = $3")
            .bind(value)
            .bind(is_public)
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
    } else {
        sqlx::query(
            "INSERT INTO settings (key, value, is_public, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(key)
        .bind(value)
        .bind(is_public)
        .bind(actor.company_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

pub async fn save_settings_body(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    body: &Value,
) -> Result<Value, AppError> {
    let source = body.get("settings").and_then(Value::as_object);
    let owned;
    let settings = if let Some(obj) = source {
        obj
    } else {
        owned = body.as_object().cloned().unwrap_or_default();
        &owned
    };
    for (key, value) in settings {
        if key == "settings" {
            continue;
        }
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Null => continue,
            other => other.to_string(),
        };
        let is_public = key.ends_with("_enabled") && text == "on";
        save_setting(tx, actor, key, &text, is_public).await?;
    }
    load_settings(tx, actor.company_id, None).await
}

pub async fn load_filtered_settings(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    prefix: &str,
) -> Result<Value, AppError> {
    load_settings(tx, company_id, Some(prefix)).await
}

pub fn parse_pagination(q: &std::collections::HashMap<String, String>) -> (i64, i64) {
    let page = q.get("page").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1);
    let per_page = q
        .get("per_page")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(15)
        .clamp(1, 200);
    (page, per_page)
}

pub fn err_response(e: &AppError, uri: &str) -> Response {
    problem_response(e, Some(uri))
}

pub fn ok_page(items: Vec<Value>, page: i64, per_page: i64, total: i64) -> Response {
    use axum::response::IntoResponse;
    let p = eghil_http::HttpPage::new(items, page as u64, per_page as u64, Some(total as u64));
    let meta = p.meta();
    let envelope = Envelope::ok(p.items).with_meta(meta);
    axum::Json(json!(envelope)).into_response()
}
