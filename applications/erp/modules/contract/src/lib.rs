#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{
    emit, pg, require, validation_error, routes as crud_routes, CrudSpec, Field, FieldKind,
};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/contract-types",
    table: "contract_types",
    permission_base: "contract-types",
    resource_type: "contract.type",
    fields: &[f("name", Text { max: 255 }), f("is_active", OptBool)],
    filterable: &["is_active"],
    sortable: &["name", "created_at", "id"],
    searchable: &["name"],
    default_sort: "created_at",
    auto_code: None,
};

static CONTRACTS: CrudSpec = CrudSpec {
    path: "/api/v1/contract",
    table: "contracts",
    permission_base: "contracts",
    resource_type: "contract.contract",
    fields: &[
        f("subject", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("type_id", OptInt),
        f("user_id", OptInt),
        f("value", OptFloat),
        f("start_date", OptDate),
        f("end_date", OptDate),
        f("status", OptText { max: 20 }),
        f("source_type", OptText { max: 50 }),
        f("contract_number", OptText { max: 255 }),
        f("template_number", OptText { max: 255 }),
    ],
    filterable: &["type_id", "user_id", "status", "source_type"],
    sortable: &["subject", "start_date", "end_date", "created_at", "id"],
    searchable: &["subject", "description", "contract_number"],
    default_sort: "created_at",
    auto_code: None,
};

static ATTACHMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/contract-attachments",
    table: "contract_attachments",
    permission_base: "contract-attachments",
    resource_type: "contract.attachment",
    fields: &[
        f("contract_id", Int),
        f("file_name", Text { max: 255 }),
        f("file_path", Text { max: 1000 }),
        f("uploaded_by", OptInt),
    ],
    filterable: &["contract_id", "uploaded_by"],
    sortable: &["file_name", "created_at", "id"],
    searchable: &["file_name", "file_path"],
    default_sort: "created_at",
    auto_code: None,
};

static COMMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/contract-comments",
    table: "contract_comments",
    permission_base: "contract-comments",
    resource_type: "contract.comment",
    fields: &[
        f("contract_id", Int),
        f("user_id", OptInt),
        f("comment", Text { max: 100000 }),
        f("is_edited", OptBool),
    ],
    filterable: &["contract_id", "user_id"],
    sortable: &["created_at", "id"],
    searchable: &["comment"],
    default_sort: "created_at",
    auto_code: None,
};

static NOTES: CrudSpec = CrudSpec {
    path: "/api/v1/contract-notes",
    table: "contract_notes",
    permission_base: "contract-notes",
    resource_type: "contract.note",
    fields: &[
        f("contract_id", Int),
        f("user_id", OptInt),
        f("note", Text { max: 100000 }),
        f("is_edited", OptBool),
    ],
    filterable: &["contract_id", "user_id"],
    sortable: &["created_at", "id"],
    searchable: &["note"],
    default_sort: "created_at",
    auto_code: None,
};

static RENEWALS: CrudSpec = CrudSpec {
    path: "/api/v1/contract-renewals",
    table: "contract_renewals",
    permission_base: "contract-renewals",
    resource_type: "contract.renewal",
    fields: &[
        f("contract_id", Int),
        f("start_date", Date),
        f("end_date", Date),
        f("value", OptFloat),
        f("notes", OptText { max: 100000 }),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["contract_id", "status"],
    sortable: &["start_date", "end_date", "created_at", "id"],
    searchable: &["notes"],
    default_sort: "created_at",
    auto_code: None,
};

static SIGNATURES: CrudSpec = CrudSpec {
    path: "/api/v1/contract-signatures",
    table: "contract_signatures",
    permission_base: "contracts",
    resource_type: "contract.signature",
    fields: &[
        f("contract_id", Int),
        f("user_id", OptInt),
        f("signature_type", Text { max: 50 }),
        f("signature_data", Text { max: 1000000 }),
        f("signed_at", Timestamp),
    ],
    filterable: &["contract_id", "user_id", "signature_type"],
    sortable: &["signed_at", "created_at", "id"],
    searchable: &["signature_type"],
    default_sort: "created_at",
    auto_code: None,
};

async fn update_contract_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/contract";
    require(&state, &actor, "edit-contracts").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = body
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if status.is_empty() {
        let mut fields = serde_json::Map::new();
        fields.insert("status".into(), json!("status is required"));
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
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE contracts SET status = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING id",
                )
                .bind(&status)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if updated.is_none() {
                    return Err(AppError::not_found("contract"));
                }
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM contracts WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "contract.contract.status.updated",
                    "contract.contract",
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

async fn duplicate_contract(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/contract";
    require(&state, &actor, "duplicate-contracts")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let new_id: Option<i64> = sqlx::query_scalar(
                    "INSERT INTO contracts (subject, description, type_id, user_id, value, \
                     start_date, end_date, status, source_type, contract_number, template_number, \
                     creator_id, created_by, created_at, updated_at) \
                     SELECT subject, description, type_id, user_id, value, start_date, end_date, \
                     'draft', source_type, NULL, template_number, $1, $2, now(), now() \
                     FROM contracts WHERE id = $3 AND created_by = $2 RETURNING id",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(new_id) = new_id else {
                    return Err(AppError::not_found("contract"));
                };
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM contracts WHERE id = $1 AND created_by = $2) t",
                )
                .bind(new_id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "contract.contract.duplicated",
                    "contract.contract",
                    &new_id.to_string(),
                    &json!({"id": new_id, "source_id": id}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn get_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/contract/settings";
    require(&state, &actor, "manage-contract-settings")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT key, value, is_public FROM settings \
                     WHERE created_by = $1 AND key LIKE 'contract_%' ORDER BY key) t",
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

async fn store_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/contract/settings";
    require(&state, &actor, "manage-contract-settings")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let settings = body
        .get("settings")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| problem_response(&AppError::validation("settings object is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let rows = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                for (key, value) in settings {
                    let value_text = match value {
                        Value::String(s) => s,
                        other => other.to_string(),
                    };
                    let existing: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM settings WHERE key = $1 AND created_by = $2 LIMIT 1",
                    )
                    .bind(&key)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if let Some(id) = existing {
                        sqlx::query(
                            "UPDATE settings SET value = $1, updated_at = now() WHERE id = $2",
                        )
                        .bind(&value_text)
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    } else {
                        sqlx::query(
                            "INSERT INTO settings (key, value, is_public, created_by, created_at, updated_at) \
                             VALUES ($1, $2, false, $3, now(), now())",
                        )
                        .bind(&key)
                        .bind(&value_text)
                        .bind(actor.company_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    }
                }
                emit(
                    tx,
                    &actor,
                    "contract.settings.updated",
                    "contract.settings",
                    &actor.company_id.to_string(),
                    &json!({"updated": true}),
                )
                .await?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT key, value FROM settings \
                     WHERE created_by = $1 AND key LIKE 'contract_%' ORDER BY key) t",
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

async fn preview_contract(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/contract";
    require(&state, &actor, "preview-contracts")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT c.*, ct.name AS type_name FROM contracts c \
                     LEFT JOIN contract_types ct ON ct.id = c.type_id \
                     WHERE c.id = $1 AND c.created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                match row {
                    Some(mut row) => {
                        let comments: Vec<Value> = sqlx::query_scalar(
                            "SELECT row_to_json(t) AS row FROM (SELECT * FROM contract_comments \
                             WHERE contract_id = $1 ORDER BY id) t",
                        )
                        .bind(id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        let attachments: Vec<Value> = sqlx::query_scalar(
                            "SELECT row_to_json(t) AS row FROM (SELECT * FROM contract_attachments \
                             WHERE contract_id = $1 ORDER BY id) t",
                        )
                        .bind(id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        let notes: Vec<Value> = sqlx::query_scalar(
                            "SELECT row_to_json(t) AS row FROM (SELECT * FROM contract_notes \
                             WHERE contract_id = $1 ORDER BY id) t",
                        )
                        .bind(id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        if let Some(obj) = row.as_object_mut() {
                            obj.insert("comments".into(), Value::Array(comments));
                            obj.insert("attachments".into(), Value::Array(attachments));
                            obj.insert("notes".into(), Value::Array(notes));
                        }
                        Ok(row)
                    }
                    None => Err(AppError::not_found("contract")),
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn contract_child_create(
    state: ErpState,
    actor: AuthenticatedActor,
    contract_id: i64,
    table: &'static str,
    columns_sql: &'static str,
    perm: &'static str,
    mut body: Value,
    err_uri: &'static str,
) -> Result<Response, Response> {
    require(&state, &actor, perm).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM contracts WHERE id = $1 AND created_by = $2",
                )
                .bind(contract_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Err(AppError::not_found("contract"));
                }
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("contract_id".into(), json!(contract_id));
                    obj.entry("creator_id".to_string()).or_insert(json!(actor.user.id));
                    obj.insert("created_by".into(), json!(actor.company_id));
                    match table {
                        "contract_attachments" => {
                            obj.entry("uploaded_by".to_string()).or_insert(json!(actor.user.id));
                        }
                        "contract_comments" | "contract_notes" => {
                            obj.entry("user_id".to_string()).or_insert(json!(actor.user.id));
                            obj.entry("is_edited".to_string()).or_insert(json!(false));
                        }
                        "contract_renewals" => {
                            obj.entry("status".to_string()).or_insert(json!("pending"));
                        }
                        "contract_signatures" => {
                            obj.entry("user_id".to_string()).or_insert(json!(actor.user.id));
                            obj.entry("signature_type".to_string()).or_insert(json!("digital"));
                        }
                        _ => {}
                    }
                }
                let sql = format!(
                    "INSERT INTO {table} ({columns_sql}, created_at, updated_at) \
                     SELECT {columns_sql}, now(), now() FROM jsonb_populate_record(NULL::{table}, $1::jsonb) \
                     RETURNING row_to_json({table})"
                );
                let row: Value = sqlx::query_scalar(&sql)
                    .bind(body.to_string())
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let id = row.get("id").and_then(Value::as_i64).unwrap_or(0);
                emit(tx, &actor, &format!("contract.{table}.created"), table, &id.to_string(), &json!({"contract_id": contract_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn contract_attachment_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(contract_id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_create(
        state,
        actor,
        contract_id,
        "contract_attachments",
        "contract_id, file_name, file_path, uploaded_by, creator_id, created_by",
        "create-contract-attachments",
        body,
        "/api/v1/contract/{id}/attachments",
    )
    .await
}

async fn contract_comment_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(contract_id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_create(
        state,
        actor,
        contract_id,
        "contract_comments",
        "contract_id, user_id, comment, is_edited, creator_id, created_by",
        "create-contract-comments",
        body,
        "/api/v1/contract/{id}/comments",
    )
    .await
}

async fn contract_note_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(contract_id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_create(
        state,
        actor,
        contract_id,
        "contract_notes",
        "contract_id, user_id, note, is_edited, creator_id, created_by",
        "create-contract-notes",
        body,
        "/api/v1/contract/{id}/notes",
    )
    .await
}

async fn contract_renewal_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(contract_id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_create(
        state,
        actor,
        contract_id,
        "contract_renewals",
        "contract_id, start_date, end_date, value, notes, status, creator_id, created_by",
        "create-contract-renewals",
        body,
        "/api/v1/contract/{id}/renewals",
    )
    .await
}

async fn contract_signature_create(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(contract_id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_create(
        state,
        actor,
        contract_id,
        "contract_signatures",
        "contract_id, user_id, signature_type, signature_data, signed_at, creator_id, created_by",
        "create-contracts",
        body,
        "/api/v1/contract/{id}/signatures",
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn contract_child_update(
    state: ErpState,
    actor: AuthenticatedActor,
    _table: &'static str,
    field: &'static str,
    perm: &'static str,
    id: i64,
    body: Value,
    err_uri: &'static str,
) -> Result<Response, Response> {
    require(&state, &actor, perm).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let value = if field == "renewals" {
        body
    } else {
        body.get("comment")
            .or_else(|| body.get("note"))
            .cloned()
            .unwrap_or(body)
    };
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let payload = value.get("value").or_else(|| value.get("text")).cloned().unwrap_or(value.clone());
                let sql = match field {
                    "comments" => "UPDATE contract_comments t SET comment = COALESCE($1, t.comment), is_edited = true, updated_at = now() \
                        WHERE t.id = $2 AND EXISTS (SELECT 1 FROM contracts c WHERE c.id = t.contract_id AND c.created_by = $3) \
                        RETURNING row_to_json(t)",
                    "notes" => "UPDATE contract_notes t SET note = COALESCE($1, t.note), is_edited = true, updated_at = now() \
                        WHERE t.id = $2 AND EXISTS (SELECT 1 FROM contracts c WHERE c.id = t.contract_id AND c.created_by = $3) \
                        RETURNING row_to_json(t)",
                    _ => "UPDATE contract_renewals t SET start_date = COALESCE(NULLIF($1::text, '')::date, t.start_date), \
                        end_date = COALESCE(NULLIF($2::text, '')::date, t.end_date), \
                        value = COALESCE($3::numeric, t.value), notes = COALESCE($4, t.notes), \
                        status = COALESCE($5, t.status), updated_at = now() \
                        WHERE t.id = $6 AND EXISTS (SELECT 1 FROM contracts c WHERE c.id = t.contract_id AND c.created_by = $7) \
                        RETURNING row_to_json(t)",
                };
                let text_value = match &payload {
                    Value::String(s) => Some(s.clone()),
                    Value::Null => None,
                    other => Some(other.to_string()),
                };
                if field == "renewals" {
                    sqlx::query_scalar(sql)
                        .bind(value.get("start_date").and_then(Value::as_str).unwrap_or(""))
                        .bind(value.get("end_date").and_then(Value::as_str).unwrap_or(""))
                        .bind(value.get("value").and_then(Value::as_f64))
                        .bind(value.get("notes").and_then(Value::as_str))
                        .bind(value.get("status").and_then(Value::as_str))
                        .bind(id)
                        .bind(actor.company_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)
                } else {
                    sqlx::query_scalar(sql)
                        .bind(text_value)
                        .bind(id)
                        .bind(actor.company_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("contract record"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn contract_comment_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_update(state, actor, "contract_comments", "comments", "edit-contract-comments", id, body, "/api/v1/contract/comments/{id}").await
}

async fn contract_note_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_update(state, actor, "contract_notes", "notes", "edit-contract-notes", id, body, "/api/v1/contract/notes/{id}").await
}

async fn contract_renewal_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    contract_child_update(state, actor, "contract_renewals", "renewals", "edit-contract-renewals", id, body, "/api/v1/contract/renewals/{id}").await
}

async fn contract_child_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    table: &'static str,
    perm: &'static str,
    err_uri: &'static str,
) -> Result<Response, Response> {
    require(&state, &actor, perm).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(&format!(
                    "DELETE FROM {table} t WHERE t.id = $1 AND EXISTS \
                     (SELECT 1 FROM contracts c WHERE c.id = t.contract_id AND c.created_by = $2) RETURNING t.id"
                ))
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("contract record"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"deleted": true, "id": id})))).into_response())
}

async fn contract_attachment_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    contract_child_delete(State(state), Extension(actor), Path(id), "contract_attachments", "delete-contract-attachments", "/api/v1/contract/attachments/{id}").await
}

async fn contract_comment_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    contract_child_delete(State(state), Extension(actor), Path(id), "contract_comments", "delete-contract-comments", "/api/v1/contract/comments/{id}").await
}

async fn contract_note_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    contract_child_delete(State(state), Extension(actor), Path(id), "contract_notes", "delete-contract-notes", "/api/v1/contract/notes/{id}").await
}

async fn contract_renewal_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    contract_child_delete(State(state), Extension(actor), Path(id), "contract_renewals", "delete-contract-renewals", "/api/v1/contract/renewals/{id}").await
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&TYPES))
        .merge(crud_routes(&CONTRACTS))
        .merge(crud_routes(&ATTACHMENTS))
        .merge(crud_routes(&COMMENTS))
        .merge(crud_routes(&NOTES))
        .merge(crud_routes(&RENEWALS))
        .merge(crud_routes(&SIGNATURES))
        .route(
            "/api/v1/contract/{id}/status",
            axum::routing::patch(update_contract_status),
        )
        .route(
            "/api/v1/contract/{id}/duplicate",
            post(duplicate_contract),
        )
        .route(
            "/api/v1/contract/{id}/preview",
            get(preview_contract),
        )
        .route(
            "/api/v1/contract/settings",
            get(get_settings).post(store_settings),
        )
        .route("/api/v1/contract/{id}/attachments", post(contract_attachment_create))
        .route("/api/v1/contract/{id}/comments", post(contract_comment_create))
        .route("/api/v1/contract/{id}/notes", post(contract_note_create))
        .route("/api/v1/contract/{id}/renewals", post(contract_renewal_create))
        .route("/api/v1/contract/{id}/signatures", post(contract_signature_create))
        .route("/api/v1/contract/attachments/{id}", delete(contract_attachment_delete))
        .route("/api/v1/contract/comments/{id}", put(contract_comment_update).delete(contract_comment_delete))
        .route("/api/v1/contract/notes/{id}", put(contract_note_update).delete(contract_note_delete))
        .route("/api/v1/contract/renewals/{id}", put(contract_renewal_update).delete(contract_renewal_delete))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
