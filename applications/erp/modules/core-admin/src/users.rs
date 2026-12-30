use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use sqlx::Postgres;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{emit, pg, require, require_any};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::helpers::{err_response, ok_page, parse_pagination};

fn clean_user(mut row: Value) -> Value {
    if let Some(obj) = row.as_object_mut() {
        obj.remove("password");
        obj.remove("remember_token");
    }
    row
}

async fn fetch_user(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    company_id: i64,
    id: i64,
) -> Result<Option<Value>, AppError> {
    let row: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM users WHERE id = $1 AND (created_by = $2 OR id = $2)) t",
    )
    .bind(id)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(row.map(clean_user))
}

async fn list_users(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require(&state, &actor, "manage-users").map_err(|e| err_response(&e, err_uri))?;
    let (page, per_page) = parse_pagination(&q);
    let search = q.get("search").cloned().unwrap_or_default();
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let query = q.clone();
                let search_q = query.get("search").cloned().unwrap_or_default();
                let actor2 = actor.clone();
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM users WHERE (created_by = $1 OR id = $1) \
                     AND ($2 = '' OR name ILIKE '%' || $2 || '%' OR email ILIKE '%' || $2 || '%')",
                )
                .bind(actor2.company_id)
                .bind(&search_q)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM users WHERE (created_by = $1 OR id = $1) \
                     AND ($2 = '' OR name ILIKE '%' || $2 || '%' OR email ILIKE '%' || $2 || '%') \
                     ORDER BY id DESC LIMIT $3 OFFSET $4) t",
                )
                .bind(actor2.company_id)
                .bind(&search_q)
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
    let _ = search;
    Ok(ok_page(rows.into_iter().map(clean_user).collect(), page, per_page, total))
}

async fn create_user(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require(&state, &actor, "create-users").map_err(|e| err_response(&e, err_uri))?;
    let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let email = body.get("email").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
    let password = body
        .get("password")
        .and_then(Value::as_str)
        .filter(|p| p.len() >= 4)
        .ok_or_else(|| problem_response(&AppError::validation("name, email, and password (min 4 chars) are required"), Some(err_uri)))?
        .to_string();
    if name.is_empty() || email.is_empty() || !email.contains('@') {
        return Err(problem_response(&AppError::validation("name and valid email are required"), Some(err_uri)));
    }
    let hash = bcrypt::hash(password, 4).map_err(|e| problem_response(&AppError::persistence(e.to_string()), Some(err_uri)))?;
    let user_type = body.get("type").and_then(Value::as_str).unwrap_or("company").to_string();
    let lang = body.get("lang").and_then(Value::as_str).unwrap_or("en").to_string();
    let mobile = body.get("mobile_no").and_then(Value::as_str).map(str::to_string);
    let avatar = body.get("avatar").and_then(Value::as_str).unwrap_or("").to_string();
    let active_plan = body.get("active_plan").and_then(Value::as_i64).unwrap_or(0) as i32;
    let storage_limit = body.get("storage_limit").and_then(Value::as_f64).unwrap_or(0.0);
    let total_user = body.get("total_user").and_then(Value::as_i64).unwrap_or(0) as i32;
    let is_disable = body.get("is_disable").and_then(Value::as_i64).unwrap_or(0) as i32;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO users (name, email, password, \"type\", avatar, lang, mobile_no, active_status, is_disable, \
                     is_enable_login, is_trial_done, storage_limit, active_plan, total_user, created_by, creator_id, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8, 1, '0', $9, $10, $11, $12, $13, now(), now()) RETURNING id",
                )
                .bind(&name)
                .bind(&email)
                .bind(&hash)
                .bind(&user_type)
                .bind(&avatar)
                .bind(&lang)
                .bind(&mobile)
                .bind(is_disable)
                .bind(storage_limit)
                .bind(active_plan)
                .bind(total_user)
                .bind(actor.company_id)
                .bind(actor.user.id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "core.user.created", "core.user", &id.to_string(), &json!({"id": id, "email": email})).await?;
                let row = fetch_user(tx, actor.company_id, id).await?.ok_or_else(|| AppError::persistence("inserted user missing"))?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn show_user(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require_any(&state, &actor, &["manage-users", "view-users"]).map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_user(tx, actor.company_id, id).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?
        .ok_or_else(|| problem_response(&AppError::not_found("user"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_user(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require(&state, &actor, "edit-users").map_err(|e| err_response(&e, err_uri))?;
    if body.get("email").is_some() {
        if let Some(email) = body.get("email").and_then(Value::as_str) {
            if !email.contains('@') {
                return Err(problem_response(&AppError::validation("valid email is required"), Some(err_uri)));
            }
        }
    }
    let clean = json!({
        "name": body.get("name"),
        "email": body.get("email").and_then(Value::as_str).map(|s| s.to_lowercase()),
        "mobile_no": body.get("mobile_no"),
        "type": body.get("type"),
        "lang": body.get("lang"),
        "avatar": body.get("avatar"),
        "is_disable": body.get("is_disable"),
        "is_enable_login": body.get("is_enable_login"),
        "active_status": body.get("active_status"),
        "active_plan": body.get("active_plan"),
        "plan_expire_date": body.get("plan_expire_date"),
        "storage_limit": body.get("storage_limit"),
        "total_user": body.get("total_user"),
        "is_trial_done": body.get("is_trial_done"),
    });
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let payload = clean.to_string();
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE users u SET \
                     name = COALESCE(r.name, u.name), email = COALESCE(r.email, u.email), \
                     mobile_no = COALESCE(r.mobile_no, u.mobile_no), \"type\" = COALESCE(r.\"type\", u.\"type\"), \
                     lang = COALESCE(r.lang, u.lang), avatar = COALESCE(r.avatar, u.avatar), \
                     is_disable = COALESCE(r.is_disable, u.is_disable), is_enable_login = COALESCE(r.is_enable_login, u.is_enable_login), \
                     active_status = COALESCE(r.active_status, u.active_status), active_plan = COALESCE(r.active_plan, u.active_plan), \
                     plan_expire_date = COALESCE(r.plan_expire_date, u.plan_expire_date), \
                     storage_limit = COALESCE(r.storage_limit, u.storage_limit), total_user = COALESCE(r.total_user, u.total_user), \
                     is_trial_done = COALESCE(r.is_trial_done, u.is_trial_done), updated_at = now() \
                     FROM jsonb_populate_record(NULL::users, $1::jsonb) r \
                     WHERE u.id = $2 AND (u.created_by = $3 OR u.id = $3) RETURNING row_to_json(u)",
                )
                .bind(payload)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else { return Err(AppError::not_found("user")); };
                emit(tx, &actor, "core.user.updated", "core.user", &id.to_string(), &json!({"id": id})).await?;
                Ok(clean_user(row))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_user(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require(&state, &actor, "delete-users").map_err(|e| err_response(&e, err_uri))?;
    if id == actor.user.id {
        return Err(problem_response(&AppError::validation("you cannot delete your own account"), Some(err_uri)));
    }
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM users WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() {
                    return Err(AppError::not_found("user"));
                }
                emit(tx, &actor, "core.user.deleted", "core.user", &id.to_string(), &json!({"id": id})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn change_password(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require(&state, &actor, "change-password-users").map_err(|e| err_response(&e, err_uri))?;
    let password = body
        .get("password")
        .or_else(|| body.get("new_password"))
        .and_then(Value::as_str)
        .filter(|p| p.len() >= 4)
        .ok_or_else(|| problem_response(&AppError::validation("password (min 4 chars) is required"), Some(err_uri)))?
        .to_string();
    let hash = bcrypt::hash(password, 4).map_err(|e| problem_response(&AppError::persistence(e.to_string()), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE users SET password = $1, updated_at = now() WHERE id = $2 AND (created_by = $3 OR id = $3) RETURNING row_to_json(users)",
                )
                .bind(&hash)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else { return Err(AppError::not_found("user")); };
                emit(tx, &actor, "core.user.password_changed", "core.user", &id.to_string(), &json!({"id": id})).await?;
                Ok(clean_user(row))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn login_history(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users/login/history";
    require(&state, &actor, "view-login-history").map_err(|e| err_response(&e, err_uri))?;
    let (page, per_page) = parse_pagination(&q);
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM login_histories WHERE created_by = $1")
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM login_histories WHERE created_by = $1 ORDER BY id DESC LIMIT $2 OFFSET $3) t",
                )
                .bind(actor.company_id)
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

async fn profile_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/profile";
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { fetch_user(tx, actor.company_id, actor.user.id).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?
        .ok_or_else(|| problem_response(&AppError::not_found("user"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn profile_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/profile";
    require_any(&state, &actor, &["edit-profile", "manage-profile"]).map_err(|e| err_response(&e, err_uri))?;
    let clean = json!({
        "name": body.get("name"),
        "email": body.get("email").and_then(Value::as_str).map(|s| s.to_lowercase()),
        "mobile_no": body.get("mobile_no"),
        "avatar": body.get("avatar"),
        "lang": body.get("lang"),
    });
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let payload = clean.to_string();
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE users u SET name = COALESCE(r.name, u.name), email = COALESCE(r.email, u.email), \
                     mobile_no = COALESCE(r.mobile_no, u.mobile_no), avatar = COALESCE(r.avatar, u.avatar), \
                     lang = COALESCE(r.lang, u.lang), updated_at = now() \
                     FROM jsonb_populate_record(NULL::users, $1::jsonb) r WHERE u.id = $2 RETURNING row_to_json(u)",
                )
                .bind(payload)
                .bind(actor.user.id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else { return Err(AppError::not_found("user")); };
                emit(tx, &actor, "core.profile.updated", "core.user", &actor.user.id.to_string(), &json!({"id": actor.user.id})).await?;
                Ok(clean_user(row))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn role_with_permissions(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    company_id: i64,
    role_id: i64,
) -> Result<Option<Value>, AppError> {
    let role: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM roles WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) t",
    )
    .bind(role_id)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(mut role) = role else { return Ok(None) };
    let perms: Vec<String> = sqlx::query_scalar(
        "SELECT p.name FROM permissions p JOIN role_has_permissions rp ON rp.permission_id = p.id WHERE rp.role_id = $1 ORDER BY p.name",
    )
    .bind(role_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(obj) = role.as_object_mut() {
        obj.insert("permissions".into(), json!(perms));
    }
    Ok(Some(role))
}

async fn sync_permissions(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    role_id: i64,
    perms: &[Value],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM role_has_permissions WHERE role_id = $1")
        .bind(role_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    for p in perms {
        let perm_id: Option<i64> = if let Some(name) = p.as_str() {
            sqlx::query_scalar("SELECT id FROM permissions WHERE name = $1 AND guard_name = 'web' LIMIT 1")
                .bind(name)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?
        } else {
            p.as_i64()
        };
        if let Some(pid) = perm_id {
            sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
                .bind(pid)
                .bind(role_id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
        }
    }
    Ok(())
}

fn body_permissions(body: &Value) -> Vec<Value> {
    body.get("permissions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

async fn list_roles(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/roles";
    require(&state, &actor, "manage-roles").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let roles: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM roles WHERE created_by = $1 OR created_by IS NULL ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let mut out = Vec::new();
                for role in roles {
                    if let Some(id) = role.get("id").and_then(Value::as_i64) {
                        if let Some(full) = role_with_permissions(tx, actor.company_id, id).await? {
                            out.push(full);
                        }
                    }
                }
                Ok(out)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn show_role(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/roles";
    require(&state, &actor, "manage-roles").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { role_with_permissions(tx, actor.company_id, id).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?
        .ok_or_else(|| problem_response(&AppError::not_found("role"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn create_role(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/roles";
    require(&state, &actor, "create-roles").map_err(|e| err_response(&e, err_uri))?;
    let name = body.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let label = body.get("label").and_then(Value::as_str).unwrap_or(&name).to_string();
    if name.is_empty() {
        return Err(problem_response(&AppError::validation("name is required"), Some(err_uri)));
    }
    let guard = body.get("guard_name").and_then(Value::as_str).unwrap_or("web").to_string();
    let perms = body_permissions(&body);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO roles (name, label, guard_name, editable, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, true, $4, now(), now()) RETURNING id",
                )
                .bind(&name)
                .bind(&label)
                .bind(&guard)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                sync_permissions(tx, id, &perms).await?;
                emit(tx, &actor, "core.role.created", "core.role", &id.to_string(), &json!({"id": id})).await?;
                role_with_permissions(tx, actor.company_id, id)
                    .await?
                    .ok_or_else(|| AppError::persistence("inserted role missing"))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_role(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/roles";
    require(&state, &actor, "edit-roles").map_err(|e| err_response(&e, err_uri))?;
    let name = body.get("name").and_then(Value::as_str).map(str::to_string);
    let label = body.get("label").and_then(Value::as_str).map(str::to_string);
    let perms = if body.get("permissions").is_some() { Some(body_permissions(&body)) } else { None };
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let updated: Option<i64> = sqlx::query_scalar(
                    "UPDATE roles SET name = COALESCE($1, name), label = COALESCE($2, label), updated_at = now() \
                     WHERE id = $3 AND (created_by = $4 OR created_by IS NULL) RETURNING id",
                )
                .bind(name)
                .bind(label)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if updated.is_none() { return Err(AppError::not_found("role")); }
                if let Some(perms) = perms {
                    sync_permissions(tx, id, &perms).await?;
                }
                emit(tx, &actor, "core.role.updated", "core.role", &id.to_string(), &json!({"id": id})).await?;
                role_with_permissions(tx, actor.company_id, id)
                    .await?
                    .ok_or_else(|| AppError::not_found("role"))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_role(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/roles";
    require(&state, &actor, "delete-roles").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let editable: Option<bool> = sqlx::query_scalar(
                    "SELECT editable FROM roles WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(editable) = editable else { return Err(AppError::not_found("role")); };
                if !editable {
                    return Err(AppError::validation("system roles cannot be deleted"));
                }
                sqlx::query("DELETE FROM role_has_permissions WHERE role_id = $1").bind(id).execute(&mut **tx).await.map_err(pg)?;
                sqlx::query("DELETE FROM model_has_roles WHERE role_id = $1").bind(id).execute(&mut **tx).await.map_err(pg)?;
                sqlx::query("DELETE FROM roles WHERE id = $1").bind(id).execute(&mut **tx).await.map_err(pg)?;
                emit(tx, &actor, "core.role.deleted", "core.role", &id.to_string(), &json!({"id": id})).await?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn list_permissions(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/permissions";
    require_any(&state, &actor, &["manage-roles", "manage-users"]).map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM permissions ORDER BY module, name) t")
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn impersonate(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/users";
    require(&state, &actor, "impersonate-users").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let exists: bool = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = $1 AND (created_by = $2 OR id = $2)")
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(count > 0)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    if !exists {
        return Err(problem_response(&AppError::not_found("user"), Some(err_uri)));
    }
    // Impersonation returns the target identity metadata; bearer token issuance remains with the auth module.
    Ok(Json(json!(Envelope::ok(json!({"impersonated_user_id": id, "original_user_id": actor.user.id, "success": true})))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/users", get(list_users).post(create_user))
        .route("/api/v1/users/{id}", get(show_user).put(update_user).delete(delete_user))
        .route("/api/v1/users/{id}/change-password", patch(change_password))
        .route("/api/v1/users/{id}/impersonate", post(impersonate))
        .route("/api/v1/users/leave-impersonation", post(|| async { Json(json!(Envelope::ok(json!({"success": true})))) }))
        .route("/api/v1/users/login/history", get(login_history))
        .route("/api/v1/profile", get(profile_get).patch(profile_update))
        .route("/api/v1/roles", get(list_roles).post(create_role))
        .route("/api/v1/roles/{id}", get(show_role).put(update_role).delete(delete_role))
        .route("/api/v1/permissions", get(list_permissions))
}
