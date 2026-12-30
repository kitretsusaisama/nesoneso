
use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use uuid::Uuid;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{emit, pg, require};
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
    require(&state, &actor, "manage-email-templates").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let lang_value = lang.clone();
    let row: Option<Value> = state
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
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM email_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1) t",
                )
                .bind(id)
                .bind(&lang_value)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row.unwrap_or_else(|| json!({"parent_id": id, "lang": lang, "subject": "", "content": ""}))))).into_response())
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
                .bind(id)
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
                    sqlx::query_scalar(
                        "INSERT INTO email_template_langs (parent_id, lang, module_name, subject, content, variables, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, $5, $6::jsonb, now(), now()) RETURNING row_to_json(email_template_langs)",
                    )
                    .bind(id as i32)
                    .bind(&lang)
                    .bind(&module_name)
                    .bind(subject)
                    .bind(content)
                    .bind(variables.map(|v| v.to_string()))
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                };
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
    require(&state, &actor, "manage-notification-templates").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let lang_value = lang.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM notification_template_langs WHERE parent_id = $1 AND lang = $2 LIMIT 1) t",
                )
                .bind(id as i32)
                .bind(&lang_value)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row.unwrap_or_else(|| json!({"parent_id": id, "lang": lang, "content": ""}))))).into_response())
}

async fn notification_template_put(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/notification-templates";
    require(&state, &actor, "edit-notification-templates").map_err(|e| err_response(&e, err_uri))?;
    let lang = body.get("lang").and_then(Value::as_str).unwrap_or("en").to_string();
    let module = body.get("module").and_then(Value::as_str).map(str::to_string);
    let content = body.get("content").and_then(Value::as_str).map(str::to_string);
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
                    sqlx::query_scalar(
                        "INSERT INTO notification_template_langs (parent_id, lang, module, content, variables, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, $5::jsonb, now(), now()) RETURNING row_to_json(notification_template_langs)",
                    )
                    .bind(id as i32)
                    .bind(&lang)
                    .bind(module)
                    .bind(content)
                    .bind(variables.map(|v| v.to_string()))
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                };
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
) -> Result<Response, Response> {
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE created_by = $1 OR id = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let plans: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plans WHERE created_by = $1 OR created_by IS NULL")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let orders: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE created_by = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let helpdesk: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM helpdesk_tickets WHERE created_by = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let media: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media WHERE created_by = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                Ok(json!({"users": users, "plans": plans, "orders": orders, "helpdesk_tickets": helpdesk, "media": media}))
            })
        })
        .await
        .map_err(|e| err_response(&e, "/api/v1/dashboard"))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn translations_get(
    State(state): State<ErpState>,
    Path(locale): Path<String>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/translations";
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE key = $1 AND created_by IS NULL LIMIT 1",
    )
    .bind(format!("translations_{locale}"))
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| err_response(&pg(e), err_uri))?;
    let map: Value = raw.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| json!({}));
    Ok(Json(json!(Envelope::ok(map))).into_response())
}

async fn languages_manage(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/languages/manage";
    require(&state, &actor, "manage-languages").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let raw: Option<String> = sqlx::query_scalar(
                    "SELECT value FROM settings WHERE key = 'languages' AND created_by = $1 LIMIT 1",
                )
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let langs: Value = raw
                    .and_then(|v| serde_json::from_str(&v).ok())
                    .unwrap_or_else(|| json!([{"code":"en","name":"English","status":true}]));
                Ok(langs)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/helpdesk-tickets/{id}/replies", post(helpdesk_reply_store))
        .route("/api/v1/email-templates/{id}/language/{lang}", get(email_template_lang_get).put(email_template_lang_put))
        .route("/api/v1/notification-templates", get(notification_templates_list))
        .route("/api/v1/notification-templates/{id}", put(notification_template_put))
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
}

pub fn public_routes() -> Router<ErpState> {
    Router::new().route("/api/v1/translations/{locale}", get(translations_get))
}
