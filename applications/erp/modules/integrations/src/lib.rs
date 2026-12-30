#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::extract::{Extension, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{pg, require};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

async fn load_settings(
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

async fn get_setting(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    key: &str,
) -> Result<Option<String>, AppError> {
    sqlx::query_scalar("SELECT value FROM settings WHERE key = $1 AND created_by = $2 LIMIT 1")
        .bind(key)
        .bind(company_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)
}

async fn save_setting(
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

async fn save_settings_map(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    body: &Value,
    prefix: &str,
) -> Result<(), AppError> {
    let settings = body
        .get("settings")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (key, value) in settings {
        let text = match value {
            Value::String(s) => s,
            other => other.to_string(),
        };
        let is_public = key.ends_with("_enabled") && text == "on";
        save_setting(tx, actor, &key, &text, is_public).await?;
    }
    let _ = prefix;
    Ok(())
}

async fn ai_settings_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/ai-assistant/settings";
    let actor = actor.clone();
    let settings = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { load_settings(tx, actor.company_id, Some("ai_")).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "providers": {
            "openai": {"name": "OpenAI", "models": ["gpt-4", "gpt-4-turbo", "gpt-3.5-turbo"]},
            "anthropic": {"name": "Anthropic (Claude)", "models": ["claude-sonnet-4-5", "claude-opus-4-1", "claude-3-5-haiku-latest"]},
            "google": {"name": "Google (Gemini)", "models": ["gemini-2.5-flash", "gemini-2.5-pro", "gemini-2.5-flash-lite"]}
        },
        "settings": settings,
    })))).into_response())
}

async fn ai_settings_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/ai-assistant/settings";
    require(&state, &actor, "edit-ai-assistant-settings")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let settings = body.get("settings").and_then(Value::as_object).cloned().unwrap_or_default();
    let provider = settings.get("ai_provider").and_then(Value::as_str).unwrap_or("");
    let model = settings.get("ai_model").and_then(Value::as_str).unwrap_or("");
    let api_key = settings.get("ai_api_key").and_then(Value::as_str).unwrap_or("");
    if !matches!(provider, "openai" | "anthropic" | "google") || model.is_empty() || api_key.is_empty() {
        return Err(problem_response(
            &AppError::validation("ai_provider (openai|anthropic|google), ai_model, and ai_api_key are required"),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let settings = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                for (key, value) in settings {
                    let text = match value { Value::String(s) => s, other => other.to_string() };
                    save_setting(tx, &actor, &key, &text, false).await?;
                }
                load_settings(tx, actor.company_id, Some("ai_")).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(settings))).into_response())
}

async fn ai_generate(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/ai-assistant/generate";
    let actor = actor.clone();
    let settings = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                Ok((
                    get_setting(tx, actor.company_id, "ai_provider").await?,
                    get_setting(tx, actor.company_id, "ai_model").await?,
                    get_setting(tx, actor.company_id, "ai_api_key").await?,
                ))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (Some(provider), Some(model), Some(api_key)) = settings else {
        return Err(problem_response(
            &AppError::validation("Please configure AI settings first (Provider, Model, API Key)."),
            Some(err_uri),
        ));
    };
    let field_type = body.get("fieldType").and_then(Value::as_str).unwrap_or("text");
    let opts = body.get("settings").cloned().unwrap_or_else(|| json!({}));
    let result_count = opts.get("resultCount").and_then(Value::as_i64).unwrap_or(1).clamp(1, 10) as usize;
    let max_length = opts.get("maxLength").and_then(Value::as_i64).unwrap_or(500);
    let context = body.get("context").cloned().unwrap_or_else(|| json!({}));
    if api_key.starts_with("mock") || api_key.starts_with("test") {
        let results: Vec<String> = (1..=result_count)
            .map(|i| format!("Generated {field_type} #{i} for context {context}"))
            .collect();
        return Ok(Json(json!(Envelope::ok(json!({
            "success": true,
            "results": results,
            "message": "Content generated successfully!",
        })))).into_response());
    }
    let prompt = format!("Generate {field_type} content as JSON. Context: {context}");
    let text = call_ai_provider(&provider, &model, &api_key, &prompt, max_length, &opts).await?;
    let results: Vec<String> = if result_count > 1 {
        (0..result_count).map(|_| text.clone()).collect()
    } else {
        vec![text]
    };
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "results": results,
        "message": "Content generated successfully!",
    })))).into_response())
}

async fn call_ai_provider(
    provider: &str,
    model: &str,
    api_key: &str,
    prompt: &str,
    max_length: i64,
    opts: &Value,
) -> Result<String, Response> {
    let err_uri = "/api/v1/ai-assistant/generate";
    let temperature = match opts.get("creativity").and_then(Value::as_str) {
        Some("low") => 0.3,
        Some("high") => 1.0,
        _ => 0.7,
    };
    let client = reqwest::Client::new();
    let response = match provider {
        "openai" => client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(api_key)
            .json(&json!({
                "model": model,
                "messages": [{"role": "user", "content": prompt}],
                "max_tokens": max_length,
                "temperature": temperature,
                "n": 1,
            }))
            .send()
            .await,
        "anthropic" => client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": model,
                "max_tokens": max_length,
                "temperature": temperature,
                "messages": [{"role": "user", "content": prompt}],
            }))
            .send()
            .await,
        "google" => client
            .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"))
            .json(&json!({
                "contents": [{"parts": [{"text": prompt}]}],
                "generationConfig": {"temperature": temperature, "maxOutputTokens": max_length.max(256)},
            }))
            .send()
            .await,
        _ => {
            return Err(problem_response(
                &AppError::validation("Unsupported AI provider"),
                Some(err_uri),
            ))
        }
    };
    let response = response.map_err(|e| {
        problem_response(
            &AppError::validation(format!("Unable to connect to AI service: {e}")),
            Some(err_uri),
        )
    })?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(problem_response(
            &AppError::validation(format!("AI provider error ({status}): {body}")),
            Some(err_uri),
        ));
    }
    let data: Value = response.json().await.map_err(|e| {
        problem_response(&AppError::validation(format!("Invalid AI provider response: {e}")), Some(err_uri))
    })?;
    let text = match provider {
        "openai" => data["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string(),
        "anthropic" => data["content"][0]["text"].as_str().unwrap_or("").to_string(),
        "google" => data["candidates"][0]["content"]["parts"][0]["text"].as_str().unwrap_or("").to_string(),
        _ => String::new(),
    };
    if text.is_empty() {
        return Err(problem_response(&AppError::validation("AI provider returned no content"), Some(err_uri)));
    }
    Ok(text)
}

async fn google_captcha_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/google-captcha/settings";
    let settings = body.get("settings").and_then(Value::as_object).cloned().unwrap_or_default();
    let version = settings.get("recaptcha_version").and_then(Value::as_str).unwrap_or("");
    let enabled = settings.get("recaptcha_enabled").and_then(Value::as_str).unwrap_or("");
    if !matches!(version, "v2" | "v3") || !matches!(enabled, "on" | "off") {
        return Err(problem_response(
            &AppError::validation("recaptcha_version must be v2 or v3 and recaptcha_enabled must be on or off"),
            Some(err_uri),
        ));
    }
    if enabled == "on" {
        let has_site = settings.get("recaptcha_site_key").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
        let has_secret = settings.get("recaptcha_secret_key").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
        if !has_site || !has_secret {
            return Err(problem_response(
                &AppError::validation("Site key and secret key are required when reCAPTCHA is enabled."),
                Some(err_uri),
            ));
        }
    }
    let actor = actor.clone();
    let saved = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                for (key, value) in &settings {
                    let text = match value { Value::String(s) => s.clone(), other => other.to_string() };
                    save_setting(tx, &actor, key, &text, key == "recaptcha_enabled").await?;
                }
                load_settings(tx, actor.company_id, Some("recaptcha_")).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(saved))).into_response())
}

async fn notification_settings_get(
    state: ErpState,
    actor: AuthenticatedActor,
    kind: &'static str,
    key_name: &'static str,
    prefix: &'static str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/integrations";
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let notifications: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notifications WHERE type = $1 ORDER BY module, id) t",
                )
                .bind(kind)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let settings = load_settings(tx, actor.company_id, Some(prefix)).await?;
                Ok(json!({ key_name: notifications, "settings": settings }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn notification_settings_store(
    state: ErpState,
    actor: AuthenticatedActor,
    capability: &'static str,
    required: &[&'static str],
    prefix: &'static str,
    body: Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/integrations";
    require(&state, &actor, capability).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let settings = body.get("settings").and_then(Value::as_object).cloned().unwrap_or_default();
    for key in required {
        if settings.get(*key).and_then(Value::as_str).unwrap_or("").is_empty() {
            return Err(problem_response(
                &AppError::validation(format!("{key} is required")),
                Some(err_uri),
            ));
        }
    }
    let actor = actor.clone();
    let saved = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                for (key, value) in &settings {
                    let text = match value { Value::String(s) => s.clone(), other => other.to_string() };
                    save_setting(tx, &actor, key, &text, false).await?;
                }
                load_settings(tx, actor.company_id, Some(prefix)).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(saved))).into_response())
}

macro_rules! integration_routes {
    ($fn_get:ident, $fn_store:ident, $kind:literal, $key_name:literal, $cap:literal, $prefix:literal, $required:expr) => {
        async fn $fn_get(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
            notification_settings_get(state, actor, $kind, $key_name, $prefix).await
        }
        async fn $fn_store(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
            notification_settings_store(state, actor, $cap, $required, $prefix, body).await
        }
    };
}

integration_routes!(slack_get, slack_store, "Slack", "slackNotifications", "edit-slack-settings", "slack_", &["slack_webhook_url", "slack_notification_is"]);
integration_routes!(telegram_get, telegram_store, "Telegram", "telegramNotifications", "edit-telegram-settings", "telegram_", &["telegram_bot_token", "telegram_chat_id", "telegram_notification_is"]);
integration_routes!(twilio_get, twilio_store, "Twilio", "twilioNotifications", "edit-twilio-settings", "twilio_", &["twilio_sid", "twilio_token", "twilio_from", "twilio_notification_is"]);

async fn calendar_view(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/calendar-view";
    require(&state, &actor, "manage-calendar").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let module_filter = params.get("module_filter").cloned().unwrap_or_else(|| "all".into());
    let calendar_type = params.get("calendar_type").cloned().unwrap_or_else(|| "local".into());
    let actor = actor.clone();
    let filter = module_filter.clone();
    let events: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut events: Vec<Value> = Vec::new();
                let want = |name: &str| filter == "all" || filter == name;
                if want("event") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, title, start_date::text AS start, end_date::text AS \"end\", COALESCE(color, '#3b82f6') AS color, 'approved' AS status FROM events WHERE created_by = $1 AND status = 'approved') t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("hrm_event_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("time".into(), json!("00:00"));
                            o.insert("description".into(), json!("Event"));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("event"));
                            o.insert("raw_id".into(), r["id"].clone());
                            o.remove("status");
                        }
                        events.push(e);
                    }
                }
                if want("holiday") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, name AS title, start_date::text AS start, end_date::text AS \"end\" FROM holidays WHERE created_by = $1) t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("holiday_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("time".into(), json!("00:00"));
                            o.insert("description".into(), json!("Holiday"));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("holiday"));
                            o.insert("color".into(), json!("#f59e0b"));
                            o.insert("raw_id".into(), r["id"].clone());
                        }
                        events.push(e);
                    }
                }
                if want("leave") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT l.id, COALESCE(lt.name, 'Leave') AS title, l.start_date::text AS start, l.end_date::text AS \"end\" FROM leave_applications l LEFT JOIN leave_types lt ON lt.id = l.leave_type_id WHERE l.created_by = $1 AND l.status = 'approved') t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("leave_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("time".into(), json!("00:00"));
                            o.insert("description".into(), json!("Leave"));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("leave"));
                            o.insert("color".into(), json!("#10b981"));
                            o.insert("raw_id".into(), r["id"].clone());
                        }
                        events.push(e);
                    }
                }
                if want("lead_task") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, name AS title, date::text AS start, date::text AS \"end\" FROM lead_tasks WHERE created_by = $1) t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("lead_task_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("time".into(), json!("00:00"));
                            o.insert("description".into(), json!("Lead Task"));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("lead_task"));
                            o.insert("color".into(), json!("#8b5cf6"));
                            o.insert("raw_id".into(), r["id"].clone());
                        }
                        events.push(e);
                    }
                }
                if want("deal_task") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, name AS title, date::text AS start, date::text AS \"end\" FROM deal_tasks WHERE created_by = $1) t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("deal_task_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("time".into(), json!("00:00"));
                            o.insert("description".into(), json!("Deal Task"));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("deal_task"));
                            o.insert("color".into(), json!("#ec4899"));
                            o.insert("raw_id".into(), r["id"].clone());
                        }
                        events.push(e);
                    }
                }
                if want("contract_end") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, subject AS title, start_date::text AS start, end_date::text AS \"end\" FROM contracts WHERE created_by = $1) t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("contract_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("time".into(), json!("00:00"));
                            o.insert("description".into(), json!("Contract End"));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("contract_end"));
                            o.insert("color".into(), json!("#0ea5e9"));
                            o.insert("raw_id".into(), r["id"].clone());
                        }
                        events.push(e);
                    }
                }
                if want("zoom_meeting") {
                    let rows: Vec<Value> = sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, title, start_time::date::text AS start, start_time::date::text AS \"end\", to_char(start_time, 'HH24:MI') AS time, duration FROM zoom_meetings WHERE created_by = $1) t",
                    ).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                    for r in rows {
                        let mut e = r.clone();
                        if let Some(o) = e.as_object_mut() {
                            o.insert("id".into(), json!(format!("zoom_meeting_{}", r["id"].as_i64().unwrap_or(0))));
                            o.insert("startDate".into(), r["start"].clone());
                            o.insert("endDate".into(), r["end"].clone());
                            o.insert("description".into(), json!(format!("Zoom Meeting ({} min)", r["duration"].as_i64().unwrap_or(0))));
                            o.insert("event_type".into(), json!("local"));
                            o.insert("type".into(), json!("zoom_meeting"));
                            o.insert("color".into(), json!("#2563eb"));
                            o.insert("raw_id".into(), r["id"].clone());
                            o.remove("duration");
                        }
                        events.push(e);
                    }
                }
                Ok(events)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "events": events,
        "calendar_type": calendar_type,
        "module_filter": module_filter,
    })))).into_response())
}

async fn calendar_settings_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/calendar/settings";
    let actor = actor.clone();
    let has_tokens = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let token = get_setting(tx, actor.company_id, "google_calendar_token").await?;
                let refresh = get_setting(tx, actor.company_id, "google_calendar_refresh_token").await?;
                Ok(token.is_some_and(|v| !v.is_empty()) && refresh.is_some_and(|v| !v.is_empty()))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"hasTokens": has_tokens})))).into_response())
}

async fn calendar_settings_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/calendar/settings";
    require(&state, &actor, "edit-google-calendar-settings")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let saved = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                save_settings_map(tx, &actor, &body, "google_calendar_").await?;
                load_settings(tx, actor.company_id, Some("google_calendar_")).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(saved))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .route("/api/v1/ai-assistant/settings", get(ai_settings_get).post(ai_settings_store))
        .route("/api/v1/ai-assistant/generate", post(ai_generate))
        .route("/api/v1/google-captcha/settings/update", post(google_captcha_update))
        .route("/api/v1/slack/settings", get(slack_get))
        .route("/api/v1/slack/settings/store", post(slack_store))
        .route("/api/v1/telegram/settings", get(telegram_get))
        .route("/api/v1/telegram/settings/store", post(telegram_store))
        .route("/api/v1/twilio/settings", get(twilio_get))
        .route("/api/v1/twilio/settings/store", post(twilio_store))
        .route("/api/v1/calendar-view", get(calendar_view))
        .route("/api/v1/calendar/settings", get(calendar_settings_get))
        .route("/api/v1/calendar/settings/store", post(calendar_settings_store))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    protected.with_state(state)
}
