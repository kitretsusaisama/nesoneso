
use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use uuid::Uuid;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{emit, pg, require, require_any};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::helpers::{err_response, ok_page, parse_pagination};

async fn helpdesk_reply_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(ticket_id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/helpdesk-tickets";
    require(&state, &actor, "create-helpdesk-replies").map_err(|e| err_response(&e, err_uri))?;
    let message = body.get("message").and_then(Value::as_str).unwrap_or("").to_string();
    if message.is_empty() {
        return Err(problem_response(&AppError::validation("message is required"), Some(err_uri)));
    }
    let is_internal = body.get("is_internal").and_then(Value::as_bool).unwrap_or(false);
    let attachments = body.get("attachments").cloned().unwrap_or_else(|| json!([]));
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM helpdesk_tickets WHERE id = $1 AND created_by = $2",
                )
                .bind(ticket_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Err(AppError::not_found("helpdesk ticket"));
                }
                let row: Value = sqlx::query_scalar(
                    "INSERT INTO helpdesk_replies (ticket_id, message, is_internal, attachments, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4::jsonb, $5, now(), now()) RETURNING row_to_json(helpdesk_replies)",
                )
                .bind(ticket_id)
                .bind(&message)
                .bind(is_internal)
                .bind(attachments.to_string())
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "core.helpdesk_reply.created", "core.helpdesk_reply", &ticket_id.to_string(), &json!({"ticket_id": ticket_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn email_template_lang_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((id, lang)): Path<(i64, String)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/email-templates";
    require_any(&state, &actor, &["manage-email-templates", "edit-email-templates"]).map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let lang_value = lang.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let owner: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM email_templates WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if owner.is_none() {
                    return Err(AppError::not_found("email template"));
                }
                let exact: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM email_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1) t",
                )
                .bind(id as i32)
                .bind(&lang_value)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(row) = exact {
                    return Ok(row);
                }
                let en_vars: Option<Value> = sqlx::query_scalar::<_, Option<Value>>(
                    "SELECT variables FROM email_template_langs WHERE parent_id = $1 AND lang = 'en' LIMIT 1",
                )
                .bind(id as i32)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?
                .flatten();
                Ok(json!({"parent_id": id, "lang": lang, "subject": "", "content": "", "variables": en_vars}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn email_template_edit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/email-templates";
    require_any(&state, &actor, &["manage-email-templates", "edit-email-templates"]).map_err(|e| err_response(&e, err_uri))?;
    let lang = parse_query(raw.as_deref()).remove("lang").unwrap_or_else(|| "en".to_string());
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let template: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM email_templates WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(template) = template else { return Err(AppError::not_found("email template")); };
                let langs: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM email_template_langs WHERE parent_id = $1 ORDER BY lang) t",
                )
                .bind(id as i32)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let current: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM email_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1) t",
                )
                .bind(id as i32)
                .bind(&lang)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let current = current.unwrap_or_else(|| json!({"parent_id": id, "lang": lang, "subject": "", "content": ""}));
                let variables = current.get("variables").cloned().unwrap_or_else(|| json!({}));
                Ok(json!({
                    "email_template": template,
                    "template_langs": langs,
                    "current_lang": current,
                    "variables": variables,
                }))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn email_template_lang_put(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((id, lang)): Path<(i64, String)>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/email-templates";
    require(&state, &actor, "edit-email-templates").map_err(|e| err_response(&e, err_uri))?;
    let subject = body.get("subject").and_then(Value::as_str).map(str::to_string);
    let content = body.get("content").and_then(Value::as_str).map(str::to_string);
    if subject.as_deref().unwrap_or("").is_empty() || content.as_deref().unwrap_or("").is_empty() {
        return Err(problem_response(&AppError::validation("subject and content are required"), Some(err_uri)));
    }
    let variables = body.get("variables").cloned();
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let template: Option<(String,)> = sqlx::query_as(
                    "SELECT COALESCE(module_name, '') FROM email_templates WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((module_name,)) = template else { return Err(AppError::not_found("email template")); };
                let existing: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM email_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1",
                )
                .bind(id as i32)
                .bind(&lang)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Value = if let Some(lang_id) = existing {
                    sqlx::query_scalar(
                        "UPDATE email_template_langs SET subject = COALESCE($1, subject), content = COALESCE($2, content), \
                         variables = COALESCE($3::jsonb, variables), updated_at = now() WHERE id = $4 RETURNING row_to_json(email_template_langs)",
                    )
                    .bind(subject)
                    .bind(content)
                    .bind(variables.map(|v| v.to_string()))
                    .bind(lang_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                } else {
                    let vars = match variables {
                        Some(v) => Some(v),
                        None => sqlx::query_scalar::<_, Option<Value>>(
                            "SELECT variables FROM email_template_langs WHERE parent_id = $1 AND lang = 'en' LIMIT 1",
                        )
                        .bind(id as i32)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)?
                        .flatten(),
                    };
                    sqlx::query_scalar(
                        "INSERT INTO email_template_langs (parent_id, lang, module_name, subject, content, variables, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, $5, $6::jsonb, now(), now()) RETURNING row_to_json(email_template_langs)",
                    )
                    .bind(id as i32)
                    .bind(&lang)
                    .bind(&module_name)
                    .bind(subject)
                    .bind(content)
                    .bind(vars.map(|v| v.to_string()))
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                };
                emit(tx, &actor, "core.email_template.updated", "core.email_template", &id.to_string(), &json!({"lang": lang})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn email_template_update_meta(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/email-templates";
    require(&state, &actor, "edit-email-templates").map_err(|e| err_response(&e, err_uri))?;
    let from = body.get("from").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if from.is_empty() || from.len() > 255 {
        return Err(problem_response(&AppError::validation("from is required and must be at most 255 characters"), Some(err_uri)));
    }
    let from = from.to_string();
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE email_templates SET \"from\" = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(email_templates)",
                )
                .bind(&from)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else { return Err(AppError::not_found("email template")); };
                emit(tx, &actor, "core.email_template.meta_updated", "core.email_template", &id.to_string(), &json!({"from": from})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn notification_templates_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/notification-templates";
    require(&state, &actor, "manage-notification-templates").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT DISTINCT ON (parent_id, lang) parent_id, module, lang, variables FROM notification_template_langs ORDER BY parent_id, lang, id) t",
                )
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn notification_template_lang_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((id, lang)): Path<(i64, String)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/notification-templates";
    require_any(&state, &actor, &["manage-notification-templates", "edit-notification-templates"]).map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let lang_value = lang.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exact: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notification_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1) t",
                )
                .bind(id as i32)
                .bind(&lang_value)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(row) = exact {
                    return Ok(row);
                }
                let en: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notification_template_langs WHERE parent_id = $1 AND lang = 'en' LIMIT 1) t",
                )
                .bind(id as i32)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let module = en.as_ref().and_then(|r| r.get("module")).cloned();
                let variables = en.as_ref().and_then(|r| r.get("variables")).cloned().filter(|v| !v.is_null());
                Ok(json!({"parent_id": id, "lang": lang, "content": "", "module": module, "variables": variables}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn notification_template_edit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/notification-templates";
    require_any(&state, &actor, &["manage-notification-templates", "edit-notification-templates"]).map_err(|e| err_response(&e, err_uri))?;
    let lang = parse_query(raw.as_deref()).remove("lang").unwrap_or_else(|| "en".to_string());
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let notification: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notifications WHERE id = $1) t",
                )
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let langs: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notification_template_langs WHERE parent_id = $1 ORDER BY lang) t",
                )
                .bind(id as i32)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let current: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notification_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1) t",
                )
                .bind(id as i32)
                .bind(&lang)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let current = current.unwrap_or_else(|| json!({"parent_id": id, "lang": lang, "content": ""}));
                let variables = current.get("variables").cloned().filter(|v| !v.is_null()).unwrap_or_else(|| json!({}));
                Ok(json!({
                    "notification_template": notification,
                    "template_langs": langs,
                    "current_lang": current,
                    "variables": variables,
                }))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn notification_template_put(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/notification-templates";
    require(&state, &actor, "edit-notification-templates").map_err(|e| err_response(&e, err_uri))?;
    let lang = body.get("lang").and_then(Value::as_str).unwrap_or("").to_string();
    let content = body.get("content").and_then(Value::as_str).map(str::to_string);
    if lang.is_empty() || content.as_deref().unwrap_or("").is_empty() {
        return Err(problem_response(&AppError::validation("content and lang are required"), Some(err_uri)));
    }
    let module = body.get("module").and_then(Value::as_str).map(str::to_string);
    let variables = body.get("variables").cloned();
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM notification_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1",
                )
                .bind(id as i32)
                .bind(&lang)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Value = if let Some(lang_id) = existing {
                    sqlx::query_scalar(
                        "UPDATE notification_template_langs SET content = COALESCE($1, content), module = COALESCE($2, module), \
                         variables = COALESCE($3::jsonb, variables), updated_at = now() WHERE id = $4 RETURNING row_to_json(notification_template_langs)",
                    )
                    .bind(content)
                    .bind(module)
                    .bind(variables.map(|v| v.to_string()))
                    .bind(lang_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                } else {
                    let en_module: Option<String> = sqlx::query_scalar(
                        "SELECT module FROM notification_template_langs WHERE parent_id = $1 AND lang = 'en' LIMIT 1",
                    )
                    .bind(id as i32)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let en_vars: Option<Value> = sqlx::query_scalar::<_, Option<Value>>(
                        "SELECT variables FROM notification_template_langs WHERE parent_id = $1 AND lang = 'en' LIMIT 1",
                    )
                    .bind(id as i32)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                    .flatten();
                    let vars = variables.or(en_vars);
                    sqlx::query_scalar(
                        "INSERT INTO notification_template_langs (parent_id, lang, module, content, variables, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, $5::jsonb, now(), now()) RETURNING row_to_json(notification_template_langs)",
                    )
                    .bind(id as i32)
                    .bind(&lang)
                    .bind(module.or(en_module))
                    .bind(content)
                    .bind(vars.map(|v| v.to_string()))
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                };
                emit(tx, &actor, "core.notification_template.updated", "core.notification_template", &id.to_string(), &json!({"lang": lang})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn media_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/media";
    require(&state, &actor, "manage-media").map_err(|e| err_response(&e, err_uri))?;
    let (page, per_page) = parse_pagination(&q);
    let directory_id = q.get("directory_id").and_then(|v| v.parse::<i64>().ok());
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM media WHERE created_by = $1 AND ($2::bigint IS NULL OR directory_id = $2)",
                )
                .bind(actor.company_id)
                .bind(directory_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM media WHERE created_by = $1 \
                     AND ($2::bigint IS NULL OR directory_id = $2) ORDER BY id DESC LIMIT $3 OFFSET $4) t",
                )
                .bind(actor.company_id)
                .bind(directory_id)
                .bind(per_page)
                .bind((page - 1) * per_page)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok((rows, total))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(ok_page(rows, page, per_page, total))
}

async fn media_batch_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/media";
    require(&state, &actor, "create-media").map_err(|e| err_response(&e, err_uri))?;
    let items: Vec<Value> = if let Some(arr) = body.get("files").or_else(|| body.get("items")).and_then(Value::as_array) {
        arr.clone()
    } else if body.is_array() {
        body.as_array().cloned().unwrap_or_default()
    } else {
        vec![body]
    };
    if items.is_empty() {
        return Err(problem_response(&AppError::validation("at least one file is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let rows = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut out = Vec::new();
                for item in items {
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("file");
                    let file_name = item.get("file_name").and_then(Value::as_str).unwrap_or(name);
                    let mime = item.get("mime_type").and_then(Value::as_str).unwrap_or("application/octet-stream");
                    let size = item.get("size").and_then(Value::as_i64).unwrap_or(0);
                    let dir_id = item.get("directory_id").and_then(Value::as_i64);
                    let collection = item.get("collection_name").and_then(Value::as_str).unwrap_or("default");
                    let disk = item.get("disk").and_then(Value::as_str).unwrap_or("public");
                    let uuid = Uuid::new_v4().to_string();
                    let row: Value = sqlx::query_scalar(
                        "INSERT INTO media (uuid, name, file_name, mime_type, collection_name, disk, conversions_disk, size, \
                         custom_properties, generated_conversions, manipulations, responsive_images, model_id, model_type, \
                         directory_id, order_column, created_by, creator_id, created_at, updated_at) \
                         VALUES ($1::uuid, $2, $3, $4, $5, $6, $6, $7, '{}'::jsonb, '{}'::jsonb, '[]'::jsonb, '{}'::jsonb, \
                         $8, 'App\\Models\\User', $9, 1, $10, $8, now(), now()) RETURNING row_to_json(media)",
                    )
                    .bind(&uuid)
                    .bind(name)
                    .bind(file_name)
                    .bind(mime)
                    .bind(collection)
                    .bind(disk)
                    .bind(size)
                    .bind(actor.user.id)
                    .bind(dir_id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    out.push(row);
                }
                emit(tx, &actor, "core.media.created", "core.media", &actor.company_id.to_string(), &json!({"count": out.len()})).await?;
                Ok(out)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn media_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/media";
    require(&state, &actor, "delete-media").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM media WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() { return Err(AppError::not_found("media")); }
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn media_download(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/media";
    require(&state, &actor, "download-media").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM media WHERE id = $1 AND created_by = $2) t")
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    let row = row.ok_or_else(|| problem_response(&AppError::not_found("media"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "id": row.get("id"), "name": row.get("name"), "file_name": row.get("file_name"),
        "mime_type": row.get("mime_type"), "size": row.get("size"),
        "url": format!("/storage/{}", row.get("file_name").and_then(Value::as_str).unwrap_or("")),
    })))).into_response())
}

async fn media_move_directory(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/media";
    require(&state, &actor, "manage-media").map_err(|e| err_response(&e, err_uri))?;
    let directory_id = body.get("directory_id").and_then(Value::as_i64);
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("UPDATE media SET directory_id = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(media)")
                    .bind(directory_id)
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    let row = row.ok_or_else(|| problem_response(&AppError::not_found("media"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn messenger_contacts(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger/contacts";
    require(&state, &actor, "manage-messenger").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email, avatar FROM users \
                     WHERE (created_by = $1 OR id = $1) AND id <> $2 ORDER BY name) t",
                )
                .bind(actor.company_id)
                .bind(actor.user.id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn messenger_send(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger/send";
    require(&state, &actor, "send-messages").map_err(|e| err_response(&e, err_uri))?;
    let to_id = body.get("to_id").or_else(|| body.get("user_id")).and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("to_id is required"), Some(err_uri)))?;
    let text = body.get("body").or_else(|| body.get("message")).and_then(Value::as_str).unwrap_or("").to_string();
    if text.is_empty() {
        return Err(problem_response(&AppError::validation("body is required"), Some(err_uri)));
    }
    let attachment = body.get("attachment").and_then(Value::as_str).map(str::to_string);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Value = sqlx::query_scalar(
                    "INSERT INTO ch_messages (from_id, to_id, body, attachment, seen, deleted_by_sender, deleted_by_receiver, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, false, false, false, now(), now()) RETURNING row_to_json(ch_messages)",
                )
                .bind(actor.user.id)
                .bind(to_id)
                .bind(&text)
                .bind(attachment)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "core.messenger.sent", "core.message", &to_id.to_string(), &json!({"to_id": to_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn messenger_messages(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(user_id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger/messages";
    require(&state, &actor, "manage-messenger").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query(
                    "UPDATE ch_messages SET seen = true, updated_at = now() WHERE from_id = $1 AND to_id = $2 AND seen = false",
                )
                .bind(user_id)
                .bind(actor.user.id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM ch_messages WHERE \
                     (from_id = $1 AND to_id = $2 AND deleted_by_sender = false) OR \
                     (from_id = $2 AND to_id = $1 AND deleted_by_receiver = false) ORDER BY id) t",
                )
                .bind(actor.user.id)
                .bind(user_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn messenger_edit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger/messages";
    require(&state, &actor, "edit-messages").map_err(|e| err_response(&e, err_uri))?;
    let text = body.get("body").or_else(|| body.get("message")).and_then(Value::as_str).unwrap_or("").to_string();
    if text.is_empty() {
        return Err(problem_response(&AppError::validation("body is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("UPDATE ch_messages SET body = $1, updated_at = now() WHERE id = $2 AND from_id = $3 RETURNING row_to_json(ch_messages)")
                    .bind(text)
                    .bind(id)
                    .bind(actor.user.id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    let row = row.ok_or_else(|| problem_response(&AppError::not_found("message"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn messenger_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger/messages";
    require(&state, &actor, "delete-messages").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query(
                    "UPDATE ch_messages SET deleted_by_sender = CASE WHEN from_id = $1 THEN true ELSE deleted_by_sender END, \
                     deleted_by_receiver = CASE WHEN to_id = $1 THEN true ELSE deleted_by_receiver END, updated_at = now() \
                     WHERE id = $2 AND (from_id = $1 OR to_id = $1)",
                )
                .bind(actor.user.id)
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn toggle_flag(
    state: ErpState,
    actor: AuthenticatedActor,
    table: &'static str,
    target_col: &'static str,
    permission: &'static str,
    body: &Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger";
    require(&state, &actor, permission).map_err(|e| err_response(&e, err_uri))?;
    let message_id = body.get("message_id").or_else(|| body.get("id")).and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("message_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let active = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing: Option<i64> = sqlx::query_scalar(&format!(
                    "SELECT id FROM {table} WHERE user_id = $1 AND {target_col} = $2 LIMIT 1"
                ))
                .bind(actor.user.id)
                .bind(message_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(id) = existing {
                    sqlx::query(&format!("DELETE FROM {table} WHERE id = $1"))
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    Ok(false)
                } else {
                    sqlx::query(&format!(
                        "INSERT INTO {table} (user_id, {target_col}, created_at, updated_at) VALUES ($1, $2, now(), now())"
                    ))
                    .bind(actor.user.id)
                    .bind(message_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    Ok(true)
                }
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"message_id": message_id, "active": active})))).into_response())
}

async fn toggle_favorite(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    toggle_flag(state, actor, "ch_favorites", "favorite_id", "toggle-favorite-messages", &body).await
}
async fn toggle_pin(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    toggle_flag(state, actor, "ch_pinned", "pinned_id", "toggle-pinned-messages", &body).await
}

async fn flagged_messages(
    state: ErpState,
    actor: AuthenticatedActor,
    table: &'static str,
    target_col: &'static str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger";
    require(&state, &actor, "manage-messenger").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(&format!(
                    "SELECT row_to_json(t) FROM (SELECT m.* FROM ch_messages m JOIN {table} f ON f.{target_col} = m.id \
                     WHERE f.user_id = $1 ORDER BY m.id DESC) t"
                ))
                .bind(actor.user.id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn messenger_favorites(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    flagged_messages(state, actor, "ch_favorites", "favorite_id").await
}
async fn messenger_pinned(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    flagged_messages(state, actor, "ch_pinned", "pinned_id").await
}

async fn messenger_index(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/messenger";
    require(&state, &actor, "manage-messenger").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let contacts: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email, avatar FROM users WHERE (created_by = $1 OR id = $1) AND id <> $2 ORDER BY name) t",
                )
                .bind(actor.company_id)
                .bind(actor.user.id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let unread: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ch_messages WHERE to_id = $1 AND seen = false")
                    .bind(actor.user.id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(json!({"contacts": contacts, "favorites": [], "pinned": [], "online_users": [], "unread_count": unread}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn dashboard(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/dashboard";
    let params = parse_query(raw.as_deref());
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let superadmin = actor.user.user_type == "superadmin";
                let users: i64 = if superadmin {
                    sqlx::query_scalar("SELECT COUNT(*) FROM users")
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                } else {
                    sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE created_by = $1 OR id = $1")
                        .bind(actor.company_id)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                };
                let plans: i64 = if superadmin {
                    sqlx::query_scalar("SELECT COUNT(*) FROM plans")
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                } else {
                    sqlx::query_scalar("SELECT COUNT(*) FROM plans WHERE created_by = $1 OR created_by IS NULL")
                        .bind(actor.company_id)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                };
                let orders: i64 = if superadmin {
                    sqlx::query_scalar("SELECT COUNT(*) FROM orders")
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                } else {
                    sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE created_by = $1")
                        .bind(actor.company_id)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                };
                let order_payments: f64 = if superadmin {
                    sqlx::query_scalar("SELECT COALESCE(SUM(price), 0)::float8 FROM orders")
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                } else {
                    sqlx::query_scalar("SELECT COALESCE(SUM(price), 0)::float8 FROM orders WHERE created_by = $1")
                        .bind(actor.company_id)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?
                };
                let total_companies: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE \"type\" = 'company'")
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let helpdesk: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM helpdesk_tickets WHERE created_by = $1")
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let media: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media WHERE created_by = $1")
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let ticket_counts: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT COALESCE(status, 'open'), COUNT(*)::bigint FROM helpdesk_tickets WHERE created_by = $1 GROUP BY status",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let default_year: i32 = sqlx::query_scalar("SELECT EXTRACT(YEAR FROM CURRENT_DATE)::int")
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let revenue_year: i32 = params
                    .get("revenue_year")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(default_year);
                let ticket_year: i32 = params
                    .get("ticket_year")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(default_year);
                let order_monthly: Vec<(i32, f64)> = sqlx::query_as(
                    "SELECT EXTRACT(MONTH FROM created_at)::int, COALESCE(SUM(price), 0)::float8 FROM orders \
                     WHERE created_by = $1 AND EXTRACT(YEAR FROM created_at)::int = $2 GROUP BY 1",
                )
                .bind(actor.company_id)
                .bind(revenue_year)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let ticket_monthly: Vec<(i32, i64, i64)> = sqlx::query_as(
                    "SELECT EXTRACT(MONTH FROM created_at)::int, COUNT(*)::bigint, \
                     SUM(CASE WHEN status IN ('resolved','closed') THEN 1 ELSE 0 END)::bigint \
                     FROM helpdesk_tickets WHERE created_by = $1 AND EXTRACT(YEAR FROM created_at)::int = $2 GROUP BY 1",
                )
                .bind(actor.company_id)
                .bind(ticket_year)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
                let mut chart_data = Vec::new();
                let mut ticket_chart_data = Vec::new();
                for (idx, month) in months.iter().enumerate() {
                    let m = (idx + 1) as i32;
                    let payments = order_monthly.iter().find(|(mm, _)| *mm == m).map(|(_, p)| *p).unwrap_or(0.0);
                    chart_data.push(json!({"month": month, "payments": payments}));
                    let (tickets, resolved) = ticket_monthly
                        .iter()
                        .find(|(mm, _, _)| *mm == m)
                        .map(|(_, t, r)| (*t, *r))
                        .unwrap_or((0, 0));
                    ticket_chart_data.push(json!({"month": month, "tickets": tickets, "resolved": resolved}));
                }
                let status_value = |target: &str| -> i64 {
                    ticket_counts.iter().find(|(s, _)| s == target).map(|(_, c)| *c).unwrap_or(0)
                };
                let ticket_status_data = json!([
                    {"status": "open", "name": "Open", "value": status_value("open"), "color": "#ef4444"},
                    {"status": "in_progress", "name": "In Progress", "value": status_value("in_progress"), "color": "#f59e0b"},
                    {"status": "resolved", "name": "Resolved", "value": status_value("resolved"), "color": "#10b981"},
                    {"status": "closed", "name": "Closed", "value": status_value("closed"), "color": "#6b7280"},
                ]);
                let available_years: Vec<i32> = (0..5).map(|offset| default_year - offset).collect();
                Ok(json!({
                    "users": users,
                    "plans": plans,
                    "orders": orders,
                    "helpdesk_tickets": helpdesk,
                    "media": media,
                    "stats": {
                        "order_payments": order_payments,
                        "total_orders": orders,
                        "total_plans": plans,
                        "total_companies": total_companies,
                    },
                    "chart_data": chart_data,
                    "ticket_status_data": ticket_status_data,
                    "ticket_chart_data": ticket_chart_data,
                    "selected_revenue_year": revenue_year,
                    "selected_ticket_year": ticket_year,
                    "available_years": available_years,
                }))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.unwrap_or("").split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(k.replace("%20", " "), v.replace("%20", " "));
    }
    map
}

async fn upsert_setting_value(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    created_by: Option<i64>,
    key: &str,
    value: &str,
    is_public: bool,
) -> Result<(), AppError> {
    let existing: Option<i64> = match created_by {
        Some(owner) => sqlx::query_scalar(
            "SELECT id FROM settings WHERE key = $1 AND created_by = $2 ORDER BY id LIMIT 1",
        )
        .bind(key)
        .bind(owner)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?,
        None => sqlx::query_scalar(
            "SELECT id FROM settings WHERE key = $1 AND created_by IS NULL ORDER BY id LIMIT 1",
        )
        .bind(key)
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?,
    };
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
        .bind(created_by)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

async fn load_global_json(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    key: &str,
) -> Result<Option<Value>, AppError> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE key = $1 AND created_by IS NULL ORDER BY id DESC LIMIT 1",
    )
    .bind(key)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(raw.and_then(|v| serde_json::from_str(&v).ok()))
}

async fn load_languages_list(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    company_id: i64,
) -> Result<Vec<Value>, AppError> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE key = 'languages' AND (created_by = $1 OR created_by IS NULL) \
         ORDER BY (created_by = $1) DESC NULLS LAST, id DESC LIMIT 1",
    )
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(raw) = raw {
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) {
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }
    Ok(vec![json!({"code": "en", "name": "English", "countryCode": "US", "enabled": true, "status": true})])
}

async fn save_languages_list(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    company_id: i64,
    languages: &[Value],
) -> Result<(), AppError> {
    upsert_setting_value(tx, Some(company_id), "languages", &Value::Array(languages.to_vec()).to_string(), false).await
}

async fn load_global_json_raw(
    pool: &sqlx::PgPool,
    key: &str,
) -> Result<Option<Value>, sqlx::Error> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE key = $1 AND created_by IS NULL ORDER BY id DESC LIMIT 1",
    )
    .bind(key)
    .fetch_optional(pool)
    .await?;
    Ok(raw.and_then(|v| serde_json::from_str(&v).ok()))
}

async fn translations_get(
    State(state): State<ErpState>,
    Path(locale): Path<String>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/translations";
    let locale = locale.to_ascii_lowercase();
    let mut map = load_global_json_raw(state.pool.raw(), &format!("translations_{locale}"))
        .await
        .map_err(|e| err_response(&pg(e), err_uri))?
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let modules: Vec<String> = sqlx::query_scalar("SELECT module FROM add_ons WHERE is_enable = true")
        .fetch_all(state.pool.raw())
        .await
        .unwrap_or_default();
    for module in modules {
        if let Ok(Some(Value::Object(pkg))) = load_global_json_raw(
            state.pool.raw(),
            &format!("translations_{locale}_package_{module}"),
        )
        .await
        {
            for (k, v) in pkg {
                map.insert(k, v);
            }
        }
    }
    Ok(Json(json!(Envelope::ok(Value::Object(map)))).into_response())
}

async fn languages_manage(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/languages/manage";
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { load_languages_list(tx, actor.company_id).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn create_language(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/languages/create";
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, err_uri))?;
    let code = body.get("code").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    let name = body.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("").to_string();
    let country = body.get("countryCode").or_else(|| body.get("country_code")).and_then(Value::as_str).map(|s| s.trim().to_ascii_uppercase()).unwrap_or_default();
    let mut fields = serde_json::Map::new();
    if code.is_empty() || code.len() > 10 {
        fields.insert("code".into(), json!("code is required and must be at most 10 characters"));
    }
    if name.is_empty() || name.len() > 255 {
        fields.insert("name".into(), json!("name is required and must be at most 255 characters"));
    }
    if country.len() != 2 {
        fields.insert("countryCode".into(), json!("countryCode must be exactly 2 characters"));
    }
    if !fields.is_empty() {
        return Err(problem_response(
            &AppError::validation("language validation failed").with_details(json!({"fields": fields})),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let language = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut languages = load_languages_list(tx, actor.company_id).await?;
                if languages.iter().any(|l| l.get("code").and_then(Value::as_str).map(|c| c.eq_ignore_ascii_case(&code)).unwrap_or(false)) {
                    return Err(AppError::validation("the language code already exists"));
                }
                let language = json!({
                    "code": code, "name": name, "countryCode": country,
                    "enabled": true, "status": true,
                });
                languages.push(language.clone());
                save_languages_list(tx, actor.company_id, &languages).await?;
                if load_global_json(tx, &format!("translations_{code}")).await?.is_none() {
                    let base = load_global_json(tx, "translations_en").await?.unwrap_or_else(|| json!({}));
                    upsert_setting_value(tx, None, &format!("translations_{code}"), &base.to_string(), true).await?;
                }
                emit(tx, &actor, "core.language.created", "core.language", &code, &json!({"code": code, "name": name})).await?;
                Ok(language)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "The language has been created successfully.",
        "language": language,
    })))).into_response())
}

async fn update_translations(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(locale): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = format!("/api/v1/languages/{locale}/update");
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, &err_uri))?;
    let locale = locale.to_ascii_lowercase();
    let Some(incoming) = body.get("translations").and_then(Value::as_object) else {
        return Err(problem_response(&AppError::validation("translations object is required"), Some(&err_uri)));
    };
    let incoming = incoming.clone();
    let locale_response = locale.clone();
    let actor = actor.clone();
    let merged = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let languages = load_languages_list(tx, actor.company_id).await?;
                if !languages.iter().any(|l| l.get("code").and_then(Value::as_str).map(|c| c.eq_ignore_ascii_case(&locale)).unwrap_or(false)) {
                    return Err(AppError::validation("invalid language"));
                }
                let mut current = load_global_json(tx, &format!("translations_{locale}"))
                    .await?
                    .and_then(|v| v.as_object().cloned())
                    .unwrap_or_default();
                for (k, v) in incoming {
                    current.insert(k, v);
                }
                let merged = Value::Object(current);
                upsert_setting_value(tx, None, &format!("translations_{locale}"), &merged.to_string(), true).await?;
                emit(tx, &actor, "core.translations.updated", "core.translation", &locale, &json!({"locale": locale})).await?;
                Ok(merged)
            })
        })
        .await
        .map_err(|e| err_response(&e, &err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "The translation details are updated successfully.",
        "locale": locale_response,
        "translations": merged,
    })))).into_response())
}

async fn package_module(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    package: &str,
) -> Result<Option<String>, AppError> {
    let module: Option<String> = sqlx::query_scalar(
        "SELECT module FROM add_ons WHERE is_enable = true AND (LOWER(package_name) = LOWER($1) OR LOWER(module) = LOWER($1)) LIMIT 1",
    )
    .bind(package)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(module)
}

async fn get_package_translations(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((locale, package)): Path<(String, String)>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = format!("/api/v1/languages/{locale}/package/{package}");
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, &err_uri))?;
    let params = parse_query(raw.as_deref());
    let search = params.get("search").cloned().unwrap_or_default().to_ascii_lowercase();
    let page: i64 = params.get("page").and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
    let per_page: i64 = params.get("per_page").and_then(|v| v.parse().ok()).unwrap_or(50).clamp(1, 200);
    let locale = locale.to_ascii_lowercase();
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(module) = package_module(tx, &package).await? else {
                    return Err(AppError::not_found("package"));
                };
                let all = load_global_json(tx, &format!("translations_{locale}_package_{module}"))
                    .await?
                    .and_then(|v| v.as_object().cloned())
                    .unwrap_or_default();
                let filtered: serde_json::Map<String, Value> = all
                    .into_iter()
                    .filter(|(k, v)| {
                        search.is_empty()
                            || k.to_ascii_lowercase().contains(&search)
                            || v.as_str().map(|s| s.to_ascii_lowercase().contains(&search)).unwrap_or(false)
                    })
                    .collect();
                let total = filtered.len() as i64;
                let offset = ((page - 1) * per_page) as usize;
                let data: serde_json::Map<String, Value> = filtered.into_iter().skip(offset).take(per_page as usize).collect();
                let last_page = if total > 0 { (total + per_page - 1) / per_page } else { 1 };
                Ok(json!({
                    "translations": {
                        "current_page": page,
                        "data": Value::Object(data),
                        "from": if total > 0 { offset + 1 } else { 0 },
                        "to": (offset as i64 + per_page).min(total),
                        "per_page": per_page,
                        "last_page": last_page,
                        "total": total,
                    }
                }))
            })
        })
        .await
        .map_err(|e| err_response(&e, &err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn update_package_translations(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((locale, package)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = format!("/api/v1/languages/{locale}/package/{package}/update");
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, &err_uri))?;
    let Some(incoming) = body.get("translations").and_then(Value::as_object) else {
        return Err(problem_response(&AppError::validation("translations object is required"), Some(&err_uri)));
    };
    let incoming = incoming.clone();
    let locale = locale.to_ascii_lowercase();
    let actor = actor.clone();
    let merged = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let Some(module) = package_module(tx, &package).await? else {
                    return Err(AppError::not_found("package"));
                };
                let key = format!("translations_{locale}_package_{module}");
                let mut current = load_global_json(tx, &key).await?.and_then(|v| v.as_object().cloned()).unwrap_or_default();
                for (k, v) in incoming {
                    current.insert(k, v);
                }
                let merged = Value::Object(current);
                upsert_setting_value(tx, None, &key, &merged.to_string(), true).await?;
                emit(tx, &actor, "core.package_translations.updated", "core.translation", &package, &json!({"locale": locale, "package": package})).await?;
                Ok(merged)
            })
        })
        .await
        .map_err(|e| err_response(&e, &err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "The package translations updated successfully.",
        "translations": merged,
    })))).into_response())
}

async fn delete_language(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(locale): Path<String>,
) -> Result<Response, Response> {
    let err_uri = format!("/api/v1/languages/{locale}");
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, &err_uri))?;
    let locale = locale.to_ascii_lowercase();
    if locale == "en" {
        return Err(problem_response(&AppError::validation("cannot delete English language"), Some(&err_uri)));
    }
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let languages: Vec<Value> = load_languages_list(tx, actor.company_id)
                    .await?
                    .into_iter()
                    .filter(|l| l.get("code").and_then(Value::as_str).map(|c| !c.eq_ignore_ascii_case(&locale)).unwrap_or(true))
                    .collect();
                save_languages_list(tx, actor.company_id, &languages).await?;
                sqlx::query("DELETE FROM settings WHERE created_by IS NULL AND (key = $1 OR key LIKE $2)")
                    .bind(format!("translations_{locale}"))
                    .bind(format!("translations_{locale}_package_%"))
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                emit(tx, &actor, "core.language.deleted", "core.language", &locale, &json!({"code": locale})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, &err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "message": "The language has been deleted."})))).into_response())
}

async fn toggle_language(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(locale): Path<String>,
) -> Result<Response, Response> {
    let err_uri = format!("/api/v1/languages/{locale}/toggle");
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, &err_uri))?;
    let locale = locale.to_ascii_lowercase();
    if locale == "en" {
        return Err(problem_response(&AppError::validation("cannot disable English language"), Some(&err_uri)));
    }
    let actor = actor.clone();
    let language = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut languages = load_languages_list(tx, actor.company_id).await?;
                let mut updated = None;
                for lang in languages.iter_mut() {
                    if lang.get("code").and_then(Value::as_str).map(|c| c.eq_ignore_ascii_case(&locale)).unwrap_or(false) {
                        let current = lang.get("enabled").and_then(Value::as_bool)
                            .or_else(|| lang.get("status").and_then(Value::as_bool))
                            .unwrap_or(true);
                        let next = !current;
                        if let Some(obj) = lang.as_object_mut() {
                            obj.insert("enabled".into(), json!(next));
                            obj.insert("status".into(), json!(next));
                        }
                        updated = Some(lang.clone());
                        break;
                    }
                }
                let Some(language) = updated else { return Err(AppError::not_found("language")); };
                save_languages_list(tx, actor.company_id, &languages).await?;
                emit(tx, &actor, "core.language.toggled", "core.language", &locale, &json!({"code": locale})).await?;
                Ok(language)
            })
        })
        .await
        .map_err(|e| err_response(&e, &err_uri))?;
    Ok(Json(json!(Envelope::ok(language))).into_response())
}

async fn change_language(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/languages/change";
    let lang = body.get("lang").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if lang.is_empty() {
        return Err(problem_response(&AppError::validation("lang is required"), Some(err_uri)));
    }
    let direction = if matches!(lang.as_str(), "ar" | "he") { "rtl" } else { "ltr" };
    let lang_response = lang.clone();
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query("UPDATE users SET lang = $1, updated_at = now() WHERE id = $2")
                    .bind(&lang)
                    .bind(actor.user.id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                upsert_setting_value(tx, Some(actor.user.id), "layoutDirection", direction, false).await?;
                emit(tx, &actor, "core.language.changed", "core.user", &actor.user.id.to_string(), &json!({"lang": lang, "layout_direction": direction})).await?;
                Ok(json!({"success": true, "lang": lang, "layout_direction": direction, "layoutDirection": direction}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "lang": lang_response, "layout_direction": direction})))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/helpdesk-tickets/{id}/replies", post(helpdesk_reply_store))
        .route("/api/v1/email-templates/{id}/edit", get(email_template_edit))
        .route("/api/v1/email-templates/{id}/update-meta", put(email_template_update_meta))
        .route("/api/v1/email-templates/{id}/language/{lang}", get(email_template_lang_get).put(email_template_lang_put))
        .route("/api/v1/notification-templates", get(notification_templates_list))
        .route("/api/v1/notification-templates/{id}", put(notification_template_put))
        .route("/api/v1/notification-templates/{id}/edit", get(notification_template_edit))
        .route("/api/v1/notification-templates/{id}/language/{lang}", get(notification_template_lang_get))
        .route("/api/v1/media", get(media_list))
        .route("/api/v1/media/batch", post(media_batch_store))
        .route("/api/v1/media/{id}", delete(media_delete))
        .route("/api/v1/media/{id}/download", get(media_download))
        .route("/api/v1/media/{id}/directory", patch(media_move_directory))
        .route("/api/v1/messenger", get(messenger_index))
        .route("/api/v1/messenger/send", post(messenger_send))
        .route("/api/v1/messenger/contacts", get(messenger_contacts))
        .route("/api/v1/messenger/messages/{id}", get(messenger_messages))
        .route("/api/v1/messenger/messages/{id}/edit", put(messenger_edit))
        .route("/api/v1/messenger/messages/{id}", delete(messenger_delete))
        .route("/api/v1/messenger/toggle-favorite", post(toggle_favorite))
        .route("/api/v1/messenger/favorites", get(messenger_favorites))
        .route("/api/v1/messenger/toggle-pin", post(toggle_pin))
        .route("/api/v1/messenger/pinned", get(messenger_pinned))
        .route("/api/v1/messenger/set-offline", post(|| async { Json(json!(Envelope::ok(json!({"offline": true})))) }))
        .route("/api/v1/messenger/update-presence", post(|| async { Json(json!(Envelope::ok(json!({"updated": true})))) }))
        .route("/api/v1/messenger/online-users", get(|| async { Json(json!(Envelope::ok(Vec::<Value>::new()))) }))
        .route("/api/v1/messenger/check-new-messages", get(|| async { Json(json!(Envelope::ok(json!({"count": 0})))) }))
        .route("/api/v1/dashboard", get(dashboard))
        .route("/api/v1/languages/manage", get(languages_manage))
        .route("/api/v1/languages/create", post(create_language))
        .route("/api/v1/languages/change", post(change_language))
        .route("/api/v1/languages/{locale}", delete(delete_language))
        .route("/api/v1/languages/{locale}/toggle", patch(toggle_language))
        .route("/api/v1/languages/{locale}/update", post(update_translations))
        .route("/api/v1/languages/{locale}/package/{package}", get(get_package_translations))
        .route("/api/v1/languages/{locale}/package/{package}/update", post(update_package_translations))
}

pub fn public_routes() -> Router<ErpState> {
    Router::new().route("/api/v1/translations/{locale}", get(translations_get))
}
