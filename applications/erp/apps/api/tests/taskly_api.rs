mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "manage-project", "create-project", "edit-project", "delete-project", "duplicate-project", "invite-project-member", "delete-project-member", "invite-project-client", "delete-project-client", "view-project", "create-project-milestone", "edit-project-milestone", "delete-project-milestone", "manage-project-task", "create-project-task", "edit-project-task", "delete-project-task", "view-project-task", "create-project-task-comments", "delete-project-task-comments", "manage-project-task-comments", "create-project-subtask", "manage-project-subtask", "manage-project-bug", "create-project-bug", "edit-project-bug", "delete-project-bug", "view-project-bug", "create-project-bug-comments", "delete-project-bug-comments", "manage-project-bug-comments", "manage-task-stages", "create-task-stages", "edit-task-stages", "delete-task-stages", "manage-bug-stages", "create-bug-stages", "edit-bug-stages", "delete-bug-stages", "manage-project-dashboard", "view-project-report"
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar("INSERT INTO users (name, email, password, \"type\") VALUES ($1, $2, $3, 'company') RETURNING id")
        .bind(email).bind(email).bind(hash).fetch_one(pool).await.unwrap();
    let role_id: i64 = sqlx::query_scalar("INSERT INTO roles (name, label, guard_name, editable) VALUES ($1, $1, 'web', true) RETURNING id")
        .bind(role).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ($1, 'App\\Models\\User', $2)").bind(role_id).bind(user_id).execute(pool).await.unwrap();
    for perm in perms {
        let perm_id: i64 = sqlx::query_scalar("INSERT INTO permissions (add_on, module, label, name, guard_name) VALUES ('Test', 'test', $1, $1, 'web') ON CONFLICT (name, guard_name) DO UPDATE SET label = EXCLUDED.label RETURNING id").bind(perm).fetch_one(pool).await.unwrap();
        sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING").bind(perm_id).bind(role_id).execute(pool).await.unwrap();
    }
    user_id
}
async fn send(app: Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(req).await.unwrap(); let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}
async fn login(app: &Router, email: &str) -> String {
    let req = Request::builder().method("POST").uri("/api/v1/auth/login").header("content-type", "application/json")
        .body(Body::from(json!({"email": email, "password": "password123"}).to_string())).unwrap();
    let response = app.clone().oneshot(req).await.unwrap(); assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    body["data"]["token"].as_str().unwrap().to_string()
}
fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri).header("authorization", format!("Bearer {token}"));
    if body.is_some() { b = b.header("content-type", "application/json"); }
    b.body(body.map_or_else(Body::empty, |v| Body::from(v.to_string()))).unwrap()
}
async fn ok(app: Router, req: Request<Body>, label: &str) -> Value {
    let (status, body) = send(app, req).await; assert_eq!(status, StatusCode::OK, "{label}: {body}"); body
}

#[tokio::test]
async fn taskly_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "task-admin@example.test", "task-admin", PERMISSIONS).await;
    let member_id = seed_user(&db.pool, "task-member@example.test", "task-member", &[]).await;
    let client_id: i64 = sqlx::query_scalar("INSERT INTO users (name, email, password, \"type\", created_by) VALUES ('Task Client', 'task-client@example.test', 'x', 'client', $1) RETURNING id")
        .bind(admin_id).fetch_one(&db.pool).await.unwrap();
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "task-admin@example.test").await;
    let app = || app.clone();

    let dashboard = ok(app(), authed("GET", "/api/v1/dashboard/project", &token, None), "dashboard").await;
    assert_eq!(dashboard["data"]["projects"], 0);

    let project = ok(app(), authed("POST", "/api/v1/taskly/project", &token, Some(json!({
        "name": "ERP Rollout", "description": "Company rollout", "start_date": "2026-12-01",
        "end_date": "2027-03-31", "budget": 50000, "status": "Ongoing"
    }))), "project").await;
    let project_id = project["data"]["id"].as_i64().unwrap();
    let api_projects = ok(app(), authed("GET", "/api/v1/taskly/projects", &token, None), "taskly projects api").await;
    assert!(api_projects["data"].as_array().unwrap().iter().any(|p| p["id"] == project_id));
    let dup = ok(app(), authed("POST", &format!("/api/v1/taskly/project/{project_id}/duplicate"), &token, None), "duplicate project").await;
    assert_eq!(dup["data"]["name"], "ERP Rollout Copy");

    let stage1 = ok(app(), authed("POST", "/api/v1/taskly/project-setup/task-stages", &token, Some(json!({"name": "Todo", "color": "#aaaaaa", "complete": false, "order": 1}))), "task stage 1").await;
    let stage1_id = stage1["data"]["id"].as_i64().unwrap();
    let stage2 = ok(app(), authed("POST", "/api/v1/taskly/project-setup/task-stages", &token, Some(json!({"name": "Done", "color": "#00aa00", "complete": true, "order": 2}))), "task stage 2").await;
    let stage2_id = stage2["data"]["id"].as_i64().unwrap();
    ok(app(), authed("PUT", "/api/v1/taskly/project-setup/task-stages/reorder", &token, Some(json!({"stage_ids": [stage2_id, stage1_id]}))), "reorder task stages").await;
    let bstage = ok(app(), authed("POST", "/api/v1/taskly/project-setup/bug-stages", &token, Some(json!({"name": "Open", "color": "#ff0000", "complete": false, "order": 1}))), "bug stage").await;
    let bstage_id = bstage["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/taskly/project-setup/bug-stages", &token, Some(json!({"name": "Fixed", "color": "#00ff00", "complete": true, "order": 2}))), "bug stage 2").await;
    ok(app(), authed("PUT", "/api/v1/taskly/project-setup/bug-stages/reorder", &token, Some(json!({"stage_ids": [bstage_id]}))), "reorder bug stages").await;

    ok(app(), authed("POST", &format!("/api/v1/taskly/project/{project_id}/invite"), &token, Some(json!({"user_id": member_id}))), "invite member").await;
    ok(app(), authed("DELETE", &format!("/api/v1/taskly/project/{project_id}/delete-member?user_id={member_id}"), &token, None), "delete member").await;
    ok(app(), authed("POST", &format!("/api/v1/taskly/project/{project_id}/invite-client"), &token, Some(json!({"client_id": client_id}))), "invite client").await;
    ok(app(), authed("DELETE", &format!("/api/v1/taskly/project/{project_id}/delete-client?client_id={client_id}"), &token, None), "delete client").await;

    let ms = ok(app(), authed("POST", "/api/v1/taskly/project-milestones", &token, Some(json!({
        "project_id": project_id, "title": "Phase 1", "summary": "Discovery",
        "start_date": "2026-12-01", "end_date": "2026-12-31", "cost": 10000, "progress": 0, "status": "pending"
    }))), "milestone").await;
    let ms_id = ms["data"]["id"].as_i64().unwrap();
    assert_eq!(ms["data"]["title"], "Phase 1");
    ok(app(), authed("PUT", &format!("/api/v1/taskly/project-milestones/{ms_id}"), &token, Some(json!({"progress": 50}))), "milestone update").await;

    let task = ok(app(), authed("POST", "/api/v1/taskly/project/tasks", &token, Some(json!({
        "project_id": project_id, "title": "Install ERP", "description": "Install and configure",
        "priority": "High", "stage_id": stage1_id, "milestone_id": ms_id, "assigned_to": [admin_id], "duration": "5"
    }))), "task").await;
    let task_id = task["data"]["id"].as_i64().unwrap();
    let api_tasks = ok(app(), authed("GET", &format!("/api/v1/taskly/projects/{project_id}/tasks"), &token, None), "taskly project tasks api").await;
    assert!(api_tasks["data"]["tasks"].as_array().unwrap().iter().any(|t| t["id"] == task_id));
    let moved = ok(app(), authed("PATCH", &format!("/api/v1/taskly/project/tasks/{task_id}/move"), &token, Some(json!({"stage_id": stage2_id}))), "move task").await;
    assert_eq!(moved["data"]["stage_id"], stage2_id);

    let comment = ok(app(), authed("POST", "/api/v1/taskly/task-comments", &token, Some(json!({"task_id": task_id, "user_id": admin_id, "comment": "Started"}))), "task comment").await;
    let comment_id = comment["data"]["id"].as_i64().unwrap();
    let listed = ok(app(), authed("GET", &format!("/api/v1/taskly/task-comments?task_id={task_id}"), &token, None), "task comments list").await;
    assert_eq!(listed["data"].as_array().unwrap().len(), 1);
    ok(app(), authed("DELETE", &format!("/api/v1/taskly/task-comments/{comment_id}"), &token, None), "delete task comment").await;

    let subtask = ok(app(), authed("POST", "/api/v1/taskly/task-subtasks", &token, Some(json!({"task_id": task_id, "user_id": admin_id, "name": "Backup DB", "is_completed": false, "due_date": "2026-12-10"}))), "subtask").await;
    let subtask_id = subtask["data"]["id"].as_i64().unwrap();
    let toggled = ok(app(), authed("PATCH", &format!("/api/v1/taskly/project/tasks/subtasks/{subtask_id}/toggle"), &token, None), "toggle subtask").await;
    assert_eq!(toggled["data"]["is_completed"], true);

    let bug = ok(app(), authed("POST", "/api/v1/taskly/project/bugs", &token, Some(json!({"project_id": project_id, "title": "Login fails", "description": "500 error", "priority": "High", "stage_id": bstage_id, "assigned_to": [admin_id]}))), "bug").await;
    let bug_id = bug["data"]["id"].as_i64().unwrap();
    ok(app(), authed("PATCH", &format!("/api/v1/taskly/project/bugs/{bug_id}/move"), &token, Some(json!({"stage_id": bstage_id}))), "move bug").await;
    let bcomment = ok(app(), authed("POST", "/api/v1/taskly/bug-comments", &token, Some(json!({"bug_id": bug_id, "user_id": admin_id, "comment": "Investigating"}))), "bug comment").await;
    let bcomment_id = bcomment["data"]["id"].as_i64().unwrap();
    ok(app(), authed("DELETE", &format!("/api/v1/taskly/bug-comments/{bcomment_id}"), &token, None), "delete bug comment").await;

    ok(app(), authed("POST", "/api/v1/taskly/project-files", &token, Some(json!({"project_id": project_id, "file_name": "plan.pdf", "file_path": "/storage/plan.pdf"}))), "project file").await;
    ok(app(), authed("POST", "/api/v1/taskly/project-activity-logs", &token, Some(json!({"project_id": project_id, "user_id": admin_id, "log_type": "created", "remark": "Project created", "user_type": "user"}))), "project log").await;

    let report = ok(app(), authed("GET", "/api/v1/taskly/project-report", &token, None), "project report").await;
    assert_eq!(report["data"].as_array().unwrap().len(), 2);
    let detail = ok(app(), authed("GET", &format!("/api/v1/taskly/project-report/{project_id}"), &token, None), "project report detail").await;
    assert_eq!(detail["data"]["tasks"].as_array().unwrap().len(), 1);
    let dash2 = ok(app(), authed("GET", "/api/v1/dashboard/project", &token, None), "dashboard 2").await;
    assert_eq!(dash2["data"]["projects"], 2);

    // Mobile Taskly API.
    let m_home = ok(app(), authed("GET", "/api/v1/taskly/home", &token, None), "taskly mobile home").await;
    assert_eq!(m_home["data"]["projects"], 2);
    let m_users = ok(app(), authed("GET", "/api/v1/taskly/users", &token, None), "taskly mobile users").await;
    assert!(m_users["data"].is_array());
    let m_projects = ok(app(), authed("POST", "/api/v1/taskly/project-list", &token, Some(json!({}))), "taskly mobile project list").await;
    assert_eq!(m_projects["data"].as_array().unwrap().len(), 2);
    let m_details = ok(app(), authed("POST", "/api/v1/taskly/project-details", &token, Some(json!({"project_id": project_id}))), "taskly mobile project details").await;
    assert_eq!(m_details["data"]["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(m_details["data"]["bugs"].as_array().unwrap().len(), 1);
    let m_activity = ok(app(), authed("POST", "/api/v1/taskly/project-activity", &token, Some(json!({"project_id": project_id}))), "taskly mobile project activity").await;
    assert_eq!(m_activity["data"].as_array().unwrap().len(), 1);
    let m_file = ok(app(), authed("POST", "/api/v1/taskly/project-file-upload", &token, Some(json!({"project_id": project_id, "file_name": "mobile.pdf", "file_path": "/storage/mobile.pdf"}))), "taskly mobile file upload").await;
    assert_eq!(m_file["data"]["file_name"], "mobile.pdf");
    let m_tasks = ok(app(), authed("POST", "/api/v1/taskly/task-list", &token, Some(json!({"project_id": project_id}))), "taskly mobile task list").await;
    assert!(m_tasks["data"].as_array().unwrap().iter().any(|t| t["id"] == task_id));
    let m_task = ok(app(), authed("POST", "/api/v1/taskly/task-details", &token, Some(json!({"task_id": task_id}))), "taskly mobile task details").await;
    assert_eq!(m_task["data"]["id"], task_id);
    assert!(m_task["data"]["comments"].is_array());
    let m_board = ok(app(), authed("POST", "/api/v1/taskly/taskboard", &token, Some(json!({"project_id": project_id}))), "taskly mobile taskboard").await;
    assert!(m_board["data"]["stages"].is_array());
    let m_status = ok(app(), authed("POST", "/api/v1/taskly/project-status-update", &token, Some(json!({"project_id": project_id, "status": "Onhold"}))), "taskly mobile project status").await;
    assert_eq!(m_status["data"]["status"], "Onhold");
    ok(app(), authed("POST", "/api/v1/taskly/project-status-update", &token, Some(json!({"project_id": project_id, "status": "Ongoing"}))), "taskly mobile project status restore").await;
    let m_project = ok(app(), authed("POST", "/api/v1/taskly/project-create-update", &token, Some(json!({"name": "Mobile Project", "description": "Mobile", "status": "Ongoing"}))), "taskly mobile project create").await;
    let m_project_id = m_project["data"]["id"].as_i64().unwrap();
    let m_project = ok(app(), authed("POST", "/api/v1/taskly/project-create-update", &token, Some(json!({"id": m_project_id, "name": "Mobile Project Updated"}))), "taskly mobile project update").await;
    assert_eq!(m_project["data"]["name"], "Mobile Project Updated");
    let m_project_delete = ok(app(), authed("POST", "/api/v1/taskly/project-delete", &token, Some(json!({"project_id": m_project_id}))), "taskly mobile project delete").await;
    assert_eq!(m_project_delete["data"]["success"], true);
    let m_task = ok(app(), authed("POST", "/api/v1/taskly/task-create-update", &token, Some(json!({"project_id": project_id, "title": "Mobile Task", "priority": "High", "assigned_to": [admin_id]}))), "taskly mobile task create").await;
    let m_task_id = m_task["data"]["id"].as_i64().unwrap();
    let m_task = ok(app(), authed("POST", "/api/v1/taskly/task-create-update", &token, Some(json!({"id": m_task_id, "title": "Mobile Task Updated", "project_id": project_id}))), "taskly mobile task update").await;
    assert_eq!(m_task["data"]["title"], "Mobile Task Updated");
    let m_stage = ok(app(), authed("POST", "/api/v1/taskly/task-stage-update", &token, Some(json!({"task_id": m_task_id, "stage_id": stage2_id}))), "taskly mobile task stage update").await;
    assert_eq!(m_stage["data"]["stage_id"], stage2_id);
    let m_task_delete = ok(app(), authed("POST", "/api/v1/taskly/task-delete", &token, Some(json!({"task_id": m_task_id}))), "taskly mobile task delete").await;
    assert_eq!(m_task_delete["data"]["success"], true);

    db.cleanup().await;
}
