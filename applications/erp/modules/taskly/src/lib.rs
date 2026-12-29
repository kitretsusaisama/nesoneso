#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::extract::{Extension, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use std::collections::HashMap;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, require_any, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static PROJECTS: CrudSpec = CrudSpec {
    path: "/api/v1/taskly/project",
    table: "projects",
    permission_base: "project",
    resource_type: "taskly.project",
    fields: &[
        f("budget", OptFloat),
        f("description", OptText { max: 100000 }),
        f("end_date", OptDate),
        f("name", Text { max: 100000 }),
        f("start_date", OptDate),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["budget", "end_date", "start_date", "status"],
    sortable: &["budget", "end_date", "name", "start_date", "status", "created_at", "id"],
    searchable: &["description", "name", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static TASK_STAGES: CrudSpec = CrudSpec {
    path: "/api/v1/taskly/project-setup/task-stages",
    table: "task_stages",
    permission_base: "task-stages",
    resource_type: "taskly.task_stage",
    fields: &[
        f("color", OptText { max: 100000 }),
        f("complete", Bool),
        f("name", Text { max: 100000 }),
        f("order", Int),
    ],
    filterable: &["complete", "order"],
    sortable: &["color", "complete", "name", "order", "created_at", "id"],
    searchable: &["color", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static BUG_STAGES: CrudSpec = CrudSpec {
    path: "/api/v1/taskly/project-setup/bug-stages",
    table: "bug_stages",
    permission_base: "bug-stages",
    resource_type: "taskly.bug_stage",
    fields: &[
        f("color", OptText { max: 100000 }),
        f("complete", Bool),
        f("name", Text { max: 100000 }),
        f("order", Int),
    ],
    filterable: &["complete", "order"],
    sortable: &["color", "complete", "name", "order", "created_at", "id"],
    searchable: &["color", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static PROJECT_TASKS: CrudSpec = CrudSpec {
    path: "/api/v1/taskly/project/tasks",
    table: "project_tasks",
    permission_base: "project-task",
    resource_type: "taskly.project_task",
    fields: &[
        f("assigned_to", OptJson),
        f("description", OptText { max: 100000 }),
        f("duration", OptText { max: 100000 }),
        f("milestone_id", OptInt),
        f("priority", OptText { max: 100000 }),
        f("project_id", Int),
        f("stage_id", OptInt),
        f("title", Text { max: 100000 }),
    ],
    filterable: &["milestone_id", "priority", "project_id", "stage_id"],
    sortable: &["duration", "milestone_id", "priority", "project_id", "stage_id", "title", "created_at", "id"],
    searchable: &["description", "duration", "priority", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static PROJECT_BUGS: CrudSpec = CrudSpec {
    path: "/api/v1/taskly/project/bugs",
    table: "project_bugs",
    permission_base: "project-bug",
    resource_type: "taskly.project_bug",
    fields: &[
        f("assigned_to", OptJson),
        f("description", OptText { max: 100000 }),
        f("priority", OptText { max: 100000 }),
        f("project_id", Int),
        f("stage_id", OptInt),
        f("title", Text { max: 100000 }),
    ],
    filterable: &["priority", "project_id", "stage_id"],
    sortable: &["priority", "project_id", "stage_id", "title", "created_at", "id"],
    searchable: &["description", "priority", "title"],
    default_sort: "created_at",
    auto_code: None,
};

async fn project_dashboard(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/dashboard/project";
    require_any(&state, &actor, &["manage-project-dashboard", "manage-project"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let projects: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let tasks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM project_tasks WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let bugs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM project_bugs WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let active: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects WHERE created_by = $1 AND status = 'Ongoing'").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            Ok(json!({"projects": projects, "active_projects": active, "tasks": tasks, "bugs": bugs}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn project_report(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project-report";
    require_any(&state, &actor, &["view-project-report", "manage-project"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT p.*, \
                (SELECT COUNT(*)::bigint FROM project_tasks t WHERE t.project_id = p.id) AS tasks_count, \
                (SELECT COUNT(*)::bigint FROM project_tasks t WHERE t.project_id = p.id AND t.stage_id IN (SELECT id FROM task_stages WHERE complete = true)) AS completed_tasks, \
                (SELECT COUNT(*)::bigint FROM project_bugs b WHERE b.project_id = p.id) AS bugs_count \
                FROM projects p WHERE p.created_by = $1 ORDER BY p.id DESC) t")
                .bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn project_report_show(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project-report";
    require_any(&state, &actor, &["view-project-report", "manage-project"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let project: Option<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM projects WHERE id = $1 AND created_by = $2) t")
                .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(project) = project else { return Err(AppError::not_found("project")); };
            let tasks: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM project_tasks WHERE project_id = $1 ORDER BY id) t")
                .bind(id).fetch_all(&mut **tx).await.map_err(pg)?;
            let bugs: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM project_bugs WHERE project_id = $1 ORDER BY id) t")
                .bind(id).fetch_all(&mut **tx).await.map_err(pg)?;
            Ok(json!({"project": project, "tasks": tasks, "bugs": bugs}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn invite_member(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project";
    require(&state, &actor, "invite-project-member").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let user_id = body.get("user_id").and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("user_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM projects WHERE id = $1 AND created_by = $2").bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() { return Err(AppError::not_found("project")); }
            sqlx::query("INSERT INTO project_users (project_id, user_id) SELECT $1, $2 WHERE NOT EXISTS (SELECT 1 FROM project_users WHERE project_id = $1 AND user_id = $2)")
                .bind(id).bind(user_id).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"project_id": id, "user_id": user_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn delete_member(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project";
    require(&state, &actor, "delete-project-member").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let user_id = q.get("user_id").and_then(|v| v.parse::<i64>().ok()).ok_or_else(|| problem_response(&AppError::validation("user_id query parameter is required"), Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query("DELETE FROM project_users pu USING projects p WHERE pu.project_id = p.id AND pu.project_id = $1 AND pu.user_id = $2 AND p.created_by = $3")
                .bind(id).bind(user_id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"project_id": id, "removed_user": user_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}

async fn invite_client(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project";
    require(&state, &actor, "invite-project-client").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let client_id = body.get("client_id").and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("client_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM projects WHERE id = $1 AND created_by = $2").bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() { return Err(AppError::not_found("project")); }
            sqlx::query("INSERT INTO project_clients (project_id, client_id) SELECT $1, $2 WHERE NOT EXISTS (SELECT 1 FROM project_clients WHERE project_id = $1 AND client_id = $2)")
                .bind(id).bind(client_id).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"project_id": id, "client_id": client_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn delete_client(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project";
    require(&state, &actor, "delete-project-client").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let client_id = q.get("client_id").and_then(|v| v.parse::<i64>().ok()).ok_or_else(|| problem_response(&AppError::validation("client_id query parameter is required"), Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query("DELETE FROM project_clients pc USING projects p WHERE pc.project_id = p.id AND pc.project_id = $1 AND pc.client_id = $2 AND p.created_by = $3")
                .bind(id).bind(client_id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
            Ok(json!({"project_id": id, "removed_client": client_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}

async fn duplicate_project(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project";
    require(&state, &actor, "duplicate-project").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar(
                "INSERT INTO projects (name, description, start_date, end_date, budget, status, creator_id, created_by, created_at, updated_at) \
                 SELECT name || ' Copy', description, start_date, end_date, budget, status, $1, $2, now(), now() \
                 FROM projects WHERE id = $3 AND created_by = $2 RETURNING row_to_json(projects)")
                .bind(actor.user.id).bind(actor.company_id).bind(id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("project"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn move_task(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project/tasks";
    require(&state, &actor, "edit-project-task").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let stage_id = body.get("stage_id").and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("stage_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE project_tasks SET stage_id = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(project_tasks)")
                .bind(stage_id).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("task"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn move_bug(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project/bugs";
    require(&state, &actor, "edit-project-bug").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let stage_id = body.get("stage_id").and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("stage_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE project_bugs SET stage_id = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(project_bugs)")
                .bind(stage_id).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("bug"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn toggle_subtask(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project/tasks";
    require(&state, &actor, "manage-project-subtask").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar(
                "UPDATE task_subtasks s SET is_completed = NOT s.is_completed, updated_at = now() FROM project_tasks t \
                 WHERE s.id = $1 AND t.id = s.task_id AND t.created_by = $2 RETURNING row_to_json(s)")
                .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("subtask"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn reorder_stages(state: ErpState, actor: AuthenticatedActor, table: &'static str, perm: &'static str, body: &Value) -> Result<Response, Response> {
    let err_uri = "/api/v1/taskly/project-setup";
    require(&state, &actor, perm).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let ids: Vec<i64> = body.get("stage_ids").or_else(|| body.get("ids")).or_else(|| body.get("stages"))
        .and_then(Value::as_array).map(|arr| arr.iter().filter_map(|v| v.as_i64().or_else(|| v.get("id").and_then(Value::as_i64))).collect()).unwrap_or_default();
    if ids.is_empty() { return Err(problem_response(&AppError::validation("stage_ids is required"), Some(err_uri))); }
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            for (i, id) in ids.iter().enumerate() {
                sqlx::query(&format!("UPDATE {table} SET \"order\" = $1, updated_at = now() WHERE id = $2 AND created_by = $3"))
                    .bind((i + 1) as i32).bind(id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
            }
            Ok(json!({"stage_ids": ids}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}
async fn reorder_task_stages(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    reorder_stages(state, actor, "task_stages", "edit-task-stages", &body).await
}
async fn reorder_bug_stages(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    reorder_stages(state, actor, "bug_stages", "edit-bug-stages", &body).await
}

async fn child_list(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, parent_id: Option<i64>, permission: &'static str,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(&format!(
                "SELECT row_to_json(c) AS row FROM {table} c JOIN {parent_table} p ON p.id = c.{parent_col} \
                 WHERE p.created_by = $1 AND ($2::bigint IS NULL OR c.{parent_col} = $2) ORDER BY c.id DESC"
            ))
            .bind(actor.company_id).bind(parent_id).fetch_all(&mut **tx).await.map_err(pg)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn child_create(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, columns: &'static str, permission: &'static str, body: Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let parent_id = body.get(parent_col).and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation(format!("{parent_col} is required")), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar(&format!("SELECT id FROM {parent_table} WHERE id = $1 AND created_by = $2"))
                .bind(parent_id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() { return Err(AppError::not_found("crm record")); }
            let payload = body.to_string();
            let row: Value = sqlx::query_scalar(&format!(
                "INSERT INTO {table} ({columns}, created_at, updated_at) \
                 SELECT {columns}, now(), now() FROM jsonb_populate_record(NULL::{table}, $1::jsonb) \
                 RETURNING row_to_json({table})"
            ))
            .bind(payload).fetch_one(&mut **tx).await.map_err(pg)?;
            let id = row.get("id").and_then(Value::as_i64).unwrap_or(0);
            emit(tx, &actor, &format!("{table}.created"), table, &id.to_string(), &json!({"id": id})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn child_update(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, columns: &'static str, permission: &'static str, id: i64, body: Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let set_clause = columns.split(',').map(|c| { let c=c.trim(); format!("{c} = COALESCE(r.{c}, t.{c})") }).collect::<Vec<_>>().join(", ");
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let payload = body.to_string();
            let sql = format!(
                "UPDATE {table} t SET {set_clause}, updated_at = now() \
                 FROM jsonb_populate_record(NULL::{table}, $1::jsonb) r \
                 WHERE t.id = $2 AND EXISTS (SELECT 1 FROM {parent_table} p WHERE p.id = t.{parent_col} AND p.created_by = $3) \
                 RETURNING row_to_json(t)"
            );
            let row: Option<Value> = sqlx::query_scalar(&sql).bind(payload).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("crm record"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

#[allow(clippy::too_many_arguments)]
async fn child_delete(
    state: ErpState, actor: AuthenticatedActor, table: &'static str, parent_table: &'static str,
    parent_col: &'static str, permission: &'static str, id: i64,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/crm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let deleted: Option<i64> = sqlx::query_scalar(&format!(
                "DELETE FROM {table} t WHERE t.id = $1 AND EXISTS \
                 (SELECT 1 FROM {parent_table} p WHERE p.id = t.{parent_col} AND p.created_by = $2) RETURNING t.id"
            ))
            .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if deleted.is_none() { return Err(AppError::not_found("crm record")); }
            Ok(json!({"deleted": true, "id": id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}


const MS_COLS: &str = "project_id, title, summary, start_date, end_date, cost, progress, status";
const PU_COLS: &str = "project_id, user_id";
const PC_COLS: &str = "project_id, client_id";
const TCOM_COLS: &str = "task_id, user_id, comment";
const TSUB_COLS: &str = "task_id, user_id, name, due_date, is_completed";
const BCOM_COLS: &str = "bug_id, user_id, comment";
const PFILE_COLS: &str = "project_id, file_name, file_path";
const PALOG_COLS: &str = "project_id, user_id, log_type, remark, user_type";

macro_rules! child_routes {
    ($fn_list:ident, $fn_create:ident, $fn_update:ident, $fn_delete:ident, $table:literal, $parent_table:literal, $parent_col:literal, $cols:expr, $perm_create:literal, $perm_update:literal, $perm_delete:literal, $perm_list:literal) => {
        async fn $fn_list(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Query(q): Query<HashMap<String, String>>) -> Result<Response, Response> {
            let pid = q.get($parent_col).and_then(|v| v.parse::<i64>().ok());
            child_list(state, actor, $table, $parent_table, $parent_col, pid, $perm_list).await
        }
        async fn $fn_create(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
            child_create(state, actor, $table, $parent_table, $parent_col, $cols, $perm_create, body).await
        }
        async fn $fn_update(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
            child_update(state, actor, $table, $parent_table, $parent_col, $cols, $perm_update, id, body).await
        }
        async fn $fn_delete(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
            child_delete(state, actor, $table, $parent_table, $parent_col, $perm_delete, id).await
        }
    };
}

child_routes!(milestones_list, milestones_create, milestones_update, milestones_delete, "project_milestones", "projects", "project_id", MS_COLS, "create-project-milestone", "edit-project-milestone", "delete-project-milestone", "manage-project");
child_routes!(pusers_list, pusers_create, pusers_update, pusers_delete, "project_users", "projects", "project_id", PU_COLS, "invite-project-member", "invite-project-member", "delete-project-member", "manage-project");
child_routes!(pclients_list, pclients_create, pclients_update, pclients_delete, "project_clients", "projects", "project_id", PC_COLS, "invite-project-client", "invite-project-client", "delete-project-client", "manage-project");
child_routes!(tcomments_list, tcomments_create, tcomments_update, tcomments_delete, "task_comments", "project_tasks", "task_id", TCOM_COLS, "create-project-task-comments", "create-project-task-comments", "delete-project-task-comments", "manage-project-task-comments");
child_routes!(tsubtasks_list, tsubtasks_create, tsubtasks_update, tsubtasks_delete, "task_subtasks", "project_tasks", "task_id", TSUB_COLS, "create-project-subtask", "manage-project-subtask", "manage-project-subtask", "manage-project-subtask");
child_routes!(bcomments_list, bcomments_create, bcomments_update, bcomments_delete, "bug_comments", "project_bugs", "bug_id", BCOM_COLS, "create-project-bug-comments", "create-project-bug-comments", "delete-project-bug-comments", "manage-project-bug-comments");
child_routes!(pfiles_list, pfiles_create, pfiles_update, pfiles_delete, "project_files", "projects", "project_id", PFILE_COLS, "edit-project", "edit-project", "edit-project", "manage-project");
child_routes!(palogs_list, palogs_create, palogs_update, palogs_delete, "project_activity_logs", "projects", "project_id", PALOG_COLS, "edit-project", "edit-project", "edit-project", "manage-project");

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&PROJECTS))
        .merge(crud_routes(&TASK_STAGES))
        .merge(crud_routes(&BUG_STAGES))
        .merge(crud_routes(&PROJECT_TASKS))
        .merge(crud_routes(&PROJECT_BUGS))
        .route("/api/v1/dashboard/project", get(project_dashboard))
        .route("/api/v1/taskly/project-report", get(project_report))
        .route("/api/v1/taskly/project-report/{id}", get(project_report_show))
        .route("/api/v1/taskly/project/{id}/invite", post(invite_member))
        .route("/api/v1/taskly/project/{id}/delete-member", delete(delete_member))
        .route("/api/v1/taskly/project/{id}/invite-client", post(invite_client))
        .route("/api/v1/taskly/project/{id}/delete-client", delete(delete_client))
        .route("/api/v1/taskly/project/{id}/duplicate", post(duplicate_project))
        .route("/api/v1/taskly/project/tasks/{id}/move", patch(move_task))
        .route("/api/v1/taskly/project/bugs/{id}/move", patch(move_bug))
        .route("/api/v1/taskly/project/tasks/subtasks/{id}/toggle", patch(toggle_subtask))
        .route("/api/v1/taskly/project-setup/task-stages/reorder", put(reorder_task_stages))
        .route("/api/v1/taskly/project-setup/bug-stages/reorder", put(reorder_bug_stages))
        .route("/api/v1/taskly/project-milestones", get(milestones_list).post(milestones_create))
        .route("/api/v1/taskly/project-milestones/{id}", put(milestones_update).delete(milestones_delete))
        .route("/api/v1/taskly/project-users", get(pusers_list).post(pusers_create))
        .route("/api/v1/taskly/project-users/{id}", put(pusers_update).delete(pusers_delete))
        .route("/api/v1/taskly/project-clients", get(pclients_list).post(pclients_create))
        .route("/api/v1/taskly/project-clients/{id}", put(pclients_update).delete(pclients_delete))
        .route("/api/v1/taskly/task-comments", get(tcomments_list).post(tcomments_create))
        .route("/api/v1/taskly/task-comments/{id}", put(tcomments_update).delete(tcomments_delete))
        .route("/api/v1/taskly/task-subtasks", get(tsubtasks_list).post(tsubtasks_create))
        .route("/api/v1/taskly/task-subtasks/{id}", put(tsubtasks_update).delete(tsubtasks_delete))
        .route("/api/v1/taskly/bug-comments", get(bcomments_list).post(bcomments_create))
        .route("/api/v1/taskly/bug-comments/{id}", put(bcomments_update).delete(bcomments_delete))
        .route("/api/v1/taskly/project-files", get(pfiles_list).post(pfiles_create))
        .route("/api/v1/taskly/project-files/{id}", put(pfiles_update).delete(pfiles_delete))
        .route("/api/v1/taskly/project-activity-logs", get(palogs_list).post(palogs_create))
        .route("/api/v1/taskly/project-activity-logs/{id}", put(palogs_update).delete(palogs_delete))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    protected.with_state(state)
}
