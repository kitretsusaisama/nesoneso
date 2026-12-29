#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde_json::{json, Map, Value};
use sqlx::QueryBuilder;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, validation_error, visibility, Visibility};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

async fn fetch_form(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &AuthenticatedActor,
    id: i64,
    vis: Visibility,
) -> Result<Option<Value>, AppError> {
    let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT f.*, \
        (SELECT COUNT(*) FROM form_fields ff WHERE ff.form_id = f.id) AS fields_count, \
        (SELECT COUNT(*) FROM form_responses fr WHERE fr.form_id = f.id) AS responses_count \
        FROM forms f WHERE f.id = ");
    qb.push_bind(id);
    qb.push(" AND f.created_by = ");
    qb.push_bind(actor.company_id);
    if vis == Visibility::Own {
        qb.push(" AND f.creator_id = ");
        qb.push_bind(actor.user.id);
    }
    qb.push(") t");
    let Some(mut row): Option<Value> = qb
        .build_query_scalar()
        .fetch_optional(&mut **tx)
        .await
        .map_err(pg)?
    else {
        return Ok(None);
    };
    let fields: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT * FROM form_fields WHERE form_id = $1 \
         ORDER BY \"order\", id) t",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(obj) = row.as_object_mut() {
        obj.insert("fields".into(), Value::Array(fields));
    }
    Ok(Some(row))
}

async fn insert_fields(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &AuthenticatedActor,
    form_id: i64,
    fields: &[Value],
) -> Result<(), AppError> {
    for (index, field) in fields.iter().enumerate() {
        let Some(f) = field.as_object() else {
            continue;
        };
        let label = f.get("label").and_then(Value::as_str).unwrap_or("").trim();
        let kind = f.get("type").and_then(Value::as_str).unwrap_or("text").trim();
        if label.is_empty() || kind.is_empty() {
            let mut errors = Map::new();
            errors.insert(
                format!("fields.{index}"),
                json!("label and type are required"),
            );
            return Err(validation_error("validation failed", errors));
        }
        let required = f.get("required").and_then(Value::as_bool).unwrap_or(false);
        let placeholder = f.get("placeholder").and_then(Value::as_str);
        let options = f.get("options").filter(|v| !v.is_null());
        let order = f
            .get("order")
            .and_then(Value::as_i64)
            .unwrap_or(index as i64) as i32;
        sqlx::query(
            "INSERT INTO form_fields (form_id, label, \"type\", required, placeholder, options, \
             \"order\", creator_id, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6::jsonb, $7, $8, $9, now(), now())",
        )
        .bind(form_id)
        .bind(label)
        .bind(kind)
        .bind(required)
        .bind(placeholder)
        .bind(options)
        .bind(order)
        .bind(actor.user.id)
        .bind(actor.company_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

async fn list_forms(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    let snap = require(&state, &actor, "manage-formbuilder")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = visibility(&snap, "formbuilder-form");
    if vis == Visibility::None {
        return Ok(Json(json!(Envelope::ok(Vec::<Value>::new()))).into_response());
    }
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied()).map_err(|e| {
        let err: AppError = e.into();
        problem_response(&err, Some(err_uri))
    })?;
    let page_info = page.clone();
    let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let name = get("name").filter(|v| !v.is_empty()).map(str::to_string);
    let is_active = match get("is_active") {
        Some("1") | Some("true") => Some(true),
        Some("0") | Some("false") => Some(false),
        _ => None,
    };
    let actor = actor.clone();
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut cq = QueryBuilder::new("SELECT COUNT(*) FROM forms WHERE created_by = ");
                cq.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    cq.push(" AND creator_id = ");
                    cq.push_bind(actor.user.id);
                }
                if let Some(n) = &name {
                    cq.push(" AND name ILIKE ");
                    cq.push_bind(format!("%{n}%"));
                }
                if let Some(active) = is_active {
                    cq.push(" AND is_active = ");
                    cq.push_bind(active);
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new("SELECT row_to_json(t) AS row FROM (SELECT f.*, \
                    (SELECT COUNT(*) FROM form_fields ff WHERE ff.form_id = f.id) AS fields_count, \
                    (SELECT COUNT(*) FROM form_responses fr WHERE fr.form_id = f.id) AS responses_count \
                    FROM forms f WHERE f.created_by = ");
                qb.push_bind(actor.company_id);
                if vis == Visibility::Own {
                    qb.push(" AND f.creator_id = ");
                    qb.push_bind(actor.user.id);
                }
                if let Some(n) = &name {
                    qb.push(" AND f.name ILIKE ");
                    qb.push_bind(format!("%{n}%"));
                }
                if let Some(active) = is_active {
                    qb.push(" AND f.is_active = ");
                    qb.push_bind(active);
                }
                qb.push(" ORDER BY f.created_at DESC NULLS LAST, f.id DESC LIMIT ");
                qb.push_bind(page.limit() as i64);
                qb.push(" OFFSET ");
                qb.push_bind(page.offset() as i64);
                qb.push(") t");
                let rows: Vec<Value> = qb
                    .build_query_scalar()
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?;
                let total_fields: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM form_fields ff JOIN forms f ON f.id = ff.form_id \
                     WHERE f.created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let total_responses: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM form_responses fr JOIN forms f ON f.id = fr.form_id \
                     WHERE f.created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                Ok((rows, total, total_fields, total_responses))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (rows, total, total_fields, total_responses) = outcome;
    let p = HttpPage::new(rows, page_info.page, page_info.per_page, Some(total as u64));
    let mut meta = p.meta();
    if let Some(obj) = meta.as_object_mut() {
        obj.insert(
            "statistics".into(),
            json!({
                "total_forms": total,
                "total_fields": total_fields,
                "total_responses": total_responses,
                "avg_response": if total > 0 { total_responses as f64 / total as f64 } else { 0.0 }
            }),
        );
    }
    Ok(Json(json!(Envelope::ok(p.items).with_meta(meta))).into_response())
}

async fn create_form(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "create-formbuilder-form")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        let mut fields = Map::new();
        fields.insert("name".into(), json!("name is required"));
        return Err(problem_response(
            &validation_error("validation failed", fields),
            Some(err_uri),
        ));
    }
    let is_active = obj.get("is_active").and_then(Value::as_bool).unwrap_or(true);
    let default_layout = obj
        .get("default_layout")
        .and_then(Value::as_str)
        .unwrap_or("single")
        .to_string();
    let fields = obj
        .get("fields")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let count: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM forms WHERE created_by = $1",
                )
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let code = format!("FORM-{:06}", count + 1);
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO forms (name, code, default_layout, is_active, creator_id, \
                     created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, now(), now()) RETURNING id",
                )
                .bind(&name)
                .bind(&code)
                .bind(&default_layout)
                .bind(is_active)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                insert_fields(tx, &actor, id, &fields).await?;
                let row = fetch_form(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("form"))?;
                emit(
                    tx,
                    &actor,
                    "form-builder.form.created",
                    "form-builder.form",
                    &id.to_string(),
                    &json!({"id": id, "code": code}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn show_form(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    let snap = require(&state, &actor, "manage-formbuilder")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "formbuilder-form") {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_form(tx, &actor, id, vis).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("form"), Some(err_uri))),
    }
}

async fn update_form(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    let snap = require(&state, &actor, "edit-formbuilder-form")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "formbuilder-form") {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return Err(problem_response(
            &AppError::validation("name is required"),
            Some(err_uri),
        ));
    }
    let is_active = obj.get("is_active").and_then(Value::as_bool).unwrap_or(true);
    let default_layout = obj
        .get("default_layout")
        .and_then(Value::as_str)
        .unwrap_or("single")
        .to_string();
    let fields = obj
        .get("fields")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_form(tx, &actor, id, vis)
                    .await?
                    .ok_or_else(|| AppError::not_found("form"))?;
                let _ = existing;
                sqlx::query(
                    "UPDATE forms SET name = $1, is_active = $2, default_layout = $3, \
                     updated_at = now() WHERE id = $4 AND created_by = $5",
                )
                .bind(&name)
                .bind(is_active)
                .bind(&default_layout)
                .bind(id)
                .bind(actor.company_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                if !fields.is_empty() {
                    sqlx::query("DELETE FROM form_fields WHERE form_id = $1")
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    insert_fields(tx, &actor, id, &fields).await?;
                }
                let row = fetch_form(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("form"))?;
                emit(
                    tx,
                    &actor,
                    "form-builder.form.updated",
                    "form-builder.form",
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

async fn delete_form(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    let snap = require(&state, &actor, "delete-formbuilder-form")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let vis = match visibility(&snap, "formbuilder-form") {
        Visibility::None => Visibility::Any,
        v => v,
    };
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing = fetch_form(tx, &actor, id, vis).await?;
                if existing.is_none() {
                    return Err(AppError::not_found("form"));
                }
                sqlx::query("DELETE FROM forms WHERE id = $1 AND created_by = $2")
                    .bind(id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "form-builder.form.deleted",
                    "form-builder.form",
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

async fn update_fields(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "edit-formbuilder-form-fields")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let fields = body
        .get("fields")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| {
            problem_response(
                &AppError::validation("fields array is required"),
                Some(err_uri),
            )
        })?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM forms WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Err(AppError::not_found("form"));
                }
                sqlx::query("DELETE FROM form_fields WHERE form_id = $1")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                insert_fields(tx, &actor, id, &fields).await?;
                let row = fetch_form(tx, &actor, id, Visibility::Any)
                    .await?
                    .ok_or_else(|| AppError::not_found("form"))?;
                emit(
                    tx,
                    &actor,
                    "form-builder.form.fields_updated",
                    "form-builder.form",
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

async fn destroy_field(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((id, field_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "delete-formbuilder-form-fields")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM form_fields f USING forms fm WHERE f.id = $1 AND f.form_id = $2 \
                     AND fm.id = f.form_id AND fm.created_by = $3 RETURNING f.id",
                )
                .bind(field_id)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() {
                    return Err(AppError::not_found("form field"));
                }
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"id": field_id})))).into_response())
}

async fn list_responses(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "view-formbuilder-responses")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let pairs: Vec<(&str, &str)> = raw
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|p| p.split_once('='))
        .collect();
    let page = PageQuery::from_pairs(pairs.iter().copied()).map_err(|e| {
        let err: AppError = e.into();
        problem_response(&err, Some(err_uri))
    })?;
    let page_info = page.clone();
    let search = pairs
        .iter()
        .find(|(k, _)| *k == "search")
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty());
    let actor = actor.clone();
    let outcome = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM forms WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if exists.is_none() {
                    return Err(AppError::not_found("form"));
                }
                let mut cq = QueryBuilder::new(
                    "SELECT COUNT(*) FROM form_responses fr JOIN forms f ON f.id = fr.form_id \
                     WHERE fr.form_id = ",
                );
                cq.push_bind(id);
                cq.push(" AND f.created_by = ");
                cq.push_bind(actor.company_id);
                if let Some(term) = &search {
                    cq.push(" AND fr.response_data::text ILIKE ");
                    cq.push_bind(format!("%{term}%"));
                }
                let total: i64 = cq.build_query_scalar().fetch_one(&mut **tx).await.map_err(pg)?;
                let mut qb = QueryBuilder::new(
                    "SELECT row_to_json(t) AS row FROM (SELECT fr.* FROM form_responses fr \
                     JOIN forms f ON f.id = fr.form_id WHERE fr.form_id = ",
                );
                qb.push_bind(id);
                qb.push(" AND f.created_by = ");
                qb.push_bind(actor.company_id);
                if let Some(term) = &search {
                    qb.push(" AND fr.response_data::text ILIKE ");
                    qb.push_bind(format!("%{term}%"));
                }
                qb.push(" ORDER BY fr.created_at DESC NULLS LAST, fr.id DESC LIMIT ");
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

async fn destroy_response(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((id, response_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "delete-formbuilder-responses")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM form_responses fr USING forms f WHERE fr.id = $1 AND fr.form_id = $2 \
                     AND f.id = fr.form_id AND f.created_by = $3 RETURNING fr.id",
                )
                .bind(response_id)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() {
                    return Err(AppError::not_found("form response"));
                }
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"id": response_id})))).into_response())
}

async fn get_conversion(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "manage-formbuilder-conversions")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let conversion: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT fc.* FROM form_conversions fc \
                     JOIN forms f ON f.id = fc.form_id WHERE fc.form_id = $1 AND f.created_by = $2 LIMIT 1) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let form_fields: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM (SELECT id, label, \"type\", required \
                     FROM form_fields WHERE form_id = $1 ORDER BY \"order\", id) t",
                )
                .bind(id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(json!({
                    "conversion": conversion.unwrap_or(Value::Null),
                    "form_fields": form_fields,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn update_conversion(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder/forms";
    require(&state, &actor, "edit-formbuilder-conversions")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let module_name = obj
        .get("module_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let submodule_name = obj
        .get("submodule_name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let field_mappings = obj
        .get("field_mappings")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if module_name.is_empty() {
        return Err(problem_response(
            &AppError::validation("module_name is required"),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let form_exists: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM forms WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if form_exists.is_none() {
                    return Err(AppError::not_found("form"));
                }
                let existing: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM form_conversions WHERE form_id = $1 LIMIT 1",
                )
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(cid) = existing {
                    sqlx::query(
                        "UPDATE form_conversions SET module_name = $1, submodule_name = $2, \
                         field_mappings = $3::jsonb, updated_at = now() WHERE id = $4",
                    )
                    .bind(&module_name)
                    .bind(&submodule_name)
                    .bind(&field_mappings)
                    .bind(cid)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                } else {
                    sqlx::query(
                        "INSERT INTO form_conversions (form_id, module_name, submodule_name, \
                         field_mappings, is_active, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4::jsonb, true, $5, $6, now(), now())",
                    )
                    .bind(id)
                    .bind(&module_name)
                    .bind(&submodule_name)
                    .bind(&field_mappings)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM form_conversions WHERE form_id = $1 LIMIT 1) t",
                )
                .bind(id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(
                    tx,
                    &actor,
                    "form-builder.conversion.updated",
                    "form-builder.conversion",
                    &id.to_string(),
                    &json!({"form_id": id, "module_name": module_name}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn public_show(
    State(state): State<ErpState>,
    Path(code): Path<String>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder";
    // Public route: read the form without tenant GUC by using the raw pool.
    let form: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM forms WHERE code = $1 AND is_active = true LIMIT 1) t",
    )
    .bind(&code)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    let Some(mut form) = form else {
        return Err(problem_response(&AppError::not_found("form"), Some(err_uri)));
    };
    let Some(form_id) = form.get("id").and_then(Value::as_i64) else {
        return Err(problem_response(&AppError::not_found("form"), Some(err_uri)));
    };
    let fields: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) AS row FROM (SELECT * FROM form_fields WHERE form_id = $1 \
         ORDER BY \"order\", id) t",
    )
    .bind(form_id)
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    if let Some(obj) = form.as_object_mut() {
        obj.insert("fields".into(), Value::Array(fields));
    }
    Ok(Json(json!(Envelope::ok(form))).into_response())
}

async fn public_submit(
    State(state): State<ErpState>,
    Path(code): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/form-builder";
    let form: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM forms WHERE code = $1 AND is_active = true LIMIT 1",
    )
    .bind(&code)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    let Some((form_id,)) = form else {
        return Err(problem_response(&AppError::not_found("form"), Some(err_uri)));
    };
    let fields: Vec<(i64, String, bool)> = sqlx::query_as(
        "SELECT id, label, required FROM form_fields WHERE form_id = $1 ORDER BY \"order\", id",
    )
    .bind(form_id)
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    let Some(obj) = body.as_object() else {
        return Err(problem_response(
            &AppError::validation("request body must be a JSON object"),
            Some(err_uri),
        ));
    };
    let mut response_data = Map::new();
    let mut errors = Map::new();
    let mut has_data = false;
    for (field_id, label, required) in &fields {
        let key = format!("field_{field_id}");
        let value = obj.get(&key).cloned();
        match value {
            None | Some(Value::Null) => {
                if *required {
                    errors.insert(
                        key.clone(),
                        json!(format!("The {} field is required.", label.to_lowercase())),
                    );
                }
            }
            Some(v) => {
                if !v.is_null() && v.as_str().map(str::is_empty) != Some(true) {
                    has_data = true;
                }
                response_data.insert(field_id.to_string(), v);
            }
        }
    }
    if !errors.is_empty() {
        return Err(problem_response(
            &validation_error("validation failed", errors),
            Some(err_uri),
        ));
    }
    if !has_data {
        return Err(problem_response(
            &AppError::validation("Please fill at least one field before submitting the form."),
            Some(err_uri),
        ));
    }
    let data_value = Value::Object(response_data);
    let response_id: i64 = sqlx::query_scalar(
        "INSERT INTO form_responses (form_id, response_data, created_at, updated_at) \
         VALUES ($1, $2::jsonb, now(), now()) RETURNING id",
    )
    .bind(form_id)
    .bind(&data_value)
    .fetch_one(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "id": response_id,
        "form_id": form_id,
        "response_data": data_value,
    }))))
    .into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .route(
            "/api/v1/form-builder/forms",
            get(list_forms).post(create_form),
        )
        .route(
            "/api/v1/form-builder/forms/{id}",
            get(show_form)
                .put(update_form)
                .post(update_form)
                .delete(delete_form),
        )
        .route(
            "/api/v1/form-builder/forms/{id}/fields",
            put(update_fields).post(update_fields),
        )
        .route(
            "/api/v1/form-builder/forms/{id}/fields/{field_id}",
            delete(destroy_field),
        )
        .route(
            "/api/v1/form-builder/forms/{id}/responses",
            get(list_responses),
        )
        .route(
            "/api/v1/form-builder/forms/{id}/responses/{response_id}",
            delete(destroy_response),
        )
        .route(
            "/api/v1/form-builder/forms/{id}/conversion",
            get(get_conversion).post(update_conversion),
        )
        .route(
            "/api/v1/form-builder/forms/{id}/conversion-data",
            get(get_conversion),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    let public = Router::new()
        .route(
            "/api/v1/form-builder/{code}",
            get(public_show).post(public_submit),
        )
        .route(
            "/api/v1/public/form-builder/{code}",
            get(public_show).post(public_submit),
        );
    protected.merge(public).with_state(state)
}
