mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "create-deal-calls", "create-deal-clients", "create-deal-products", "create-deal-sources",
    "create-deal-stages", "create-deal-tasks", "create-deal-users", "create-deals", "create-labels",
    "create-lead-calls", "create-lead-products", "create-lead-sources", "create-lead-stages",
    "create-lead-tasks", "create-lead-users", "create-leads", "create-pipelines", "create-sources",
    "delete-deal-calls", "delete-deal-clients", "delete-deal-products", "delete-deal-sources",
    "delete-deal-stages", "delete-deal-tasks", "delete-deal-users", "delete-deals", "delete-labels",
    "delete-lead-calls", "delete-lead-products", "delete-lead-sources", "delete-lead-stages",
    "delete-lead-tasks", "delete-lead-users", "delete-leads", "delete-pipelines", "delete-sources",
    "edit-deal-calls", "edit-deal-stages", "edit-deal-tasks", "edit-deals", "edit-labels", "edit-lead-calls",
    "edit-lead-stages", "edit-lead-tasks", "edit-leads", "edit-pipelines", "edit-sources",
    "manage-crm-dashboard", "manage-deal-calls", "manage-deal-stages", "manage-deal-tasks", "manage-deals",
    "manage-labels", "manage-lead-calls", "manage-lead-stages", "manage-lead-tasks", "manage-leads",
    "manage-pipelines", "manage-sources", "view-reports",
    "create-lead-files", "delete-lead-files", "create-deal-files", "delete-deal-files",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") VALUES ($1, $2, $3, 'company') RETURNING id",
    ).bind(email).bind(email).bind(hash).fetch_one(pool).await.unwrap();
    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) VALUES ($1, $1, 'web', true) RETURNING id",
    ).bind(role).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ($1, 'App\\Models\\User', $2)")
        .bind(role_id).bind(user_id).execute(pool).await.unwrap();
    for perm in perms {
        let perm_id: i64 = sqlx::query_scalar(
            "INSERT INTO permissions (add_on, module, label, name, guard_name) VALUES ('Test', 'test', $1, $1, 'web') \
             ON CONFLICT (name, guard_name) DO UPDATE SET label = EXCLUDED.label RETURNING id",
        ).bind(perm).fetch_one(pool).await.unwrap();
        sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(perm_id).bind(role_id).execute(pool).await.unwrap();
    }
    user_id
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn login(app: &Router, email: &str) -> String {
    let req = Request::builder().method("POST").uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(json!({"email": email, "password": "password123"}).to_string())).unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    body["data"]["token"].as_str().unwrap().to_string()
}

fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri).header("authorization", format!("Bearer {token}"));
    if body.is_some() { b = b.header("content-type", "application/json"); }
    b.body(body.map_or_else(Body::empty, |v| Body::from(v.to_string()))).unwrap()
}

async fn ok(app: Router, req: Request<Body>, label: &str) -> Value {
    let (status, body) = send(app, req).await;
    assert_eq!(status, StatusCode::OK, "{label}: {body}");
    body
}

#[tokio::test]
async fn lead_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "lead-admin@example.test", "lead-admin", PERMISSIONS).await;
    let teammate_id = seed_user(&db.pool, "lead-teammate@example.test", "lead-teammate", &[]).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "lead-admin@example.test").await;
    let app = || app.clone();

    let pipeline = ok(app(), authed("POST", "/api/v1/crm/pipelines", &token, Some(json!({"name": "Sales Pipeline"}))), "pipeline").await;
    let pipeline_id = pipeline["data"]["id"].as_i64().unwrap();
    let stage1 = ok(app(), authed("POST", "/api/v1/crm/lead-stages", &token, Some(json!({"name": "New", "pipeline_id": pipeline_id, "order": 1}))), "lead stage 1").await;
    let stage1_id = stage1["data"]["id"].as_i64().unwrap();
    let stage2 = ok(app(), authed("POST", "/api/v1/crm/lead-stages", &token, Some(json!({"name": "Qualified", "pipeline_id": pipeline_id, "order": 2}))), "lead stage 2").await;
    let stage2_id = stage2["data"]["id"].as_i64().unwrap();
    let ordered = ok(app(), authed("POST", "/api/v1/crm/lead-stages/update-order", &token, Some(json!({"pipeline_id": pipeline_id, "stage_ids": [stage2_id, stage1_id]}))), "lead stage order").await;
    assert_eq!(ordered["data"]["stage_ids"].as_array().unwrap().len(), 2);
    let dstage = ok(app(), authed("POST", "/api/v1/crm/deal-stages", &token, Some(json!({"name": "Proposal", "pipeline_id": pipeline_id, "order": 1}))), "deal stage").await;
    let dstage_id = dstage["data"]["id"].as_i64().unwrap();
    let label = ok(app(), authed("POST", "/api/v1/crm/labels", &token, Some(json!({"name": "Hot", "color": "#ff0000", "pipeline_id": pipeline_id}))), "label").await;
    let _label_id = label["data"]["id"].as_i64().unwrap();
    let source = ok(app(), authed("POST", "/api/v1/crm/sources", &token, Some(json!({"name": "Referral"}))), "source").await;
    let source_id = source["data"]["id"].as_i64().unwrap();
    let product_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_service_items (name, sku, tax_ids, category_id, sale_price, purchase_price, unit, \"type\", is_active, created_by, creator_id, created_at, updated_at) \
         VALUES ('Widget', 'CRM-SKU-1', '[]'::jsonb, NULL, 100, 60, '1', 'product', true, $1, $1, now(), now()) RETURNING id",
    ).bind(admin_id).fetch_one(&db.pool).await.unwrap();

    let lead = ok(app(), authed("POST", "/api/v1/crm/leads", &token, Some(json!({
        "name": "Ada Lovelace", "email": "ada@example.test", "subject": "Interested in ERP",
        "phone": "555-0101", "pipeline_id": pipeline_id, "stage_id": stage1_id,
        "date": "2026-12-15", "is_active": true, "is_converted": 0, "user_id": admin_id
    }))), "lead").await;
    let lead_id = lead["data"]["id"].as_i64().unwrap();
    let labelled = ok(app(), authed("PATCH", &format!("/api/v1/crm/leads/{lead_id}/labels"), &token, Some(json!({"labels": ["Hot", "VIP"]}))), "lead labels").await;
    assert_eq!(labelled["data"]["labels"], "Hot,VIP");
    ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/assign-users"), &token, Some(json!({"user_ids": [teammate_id]}))), "assign lead user").await;
    ok(app(), authed("DELETE", &format!("/api/v1/crm/leads/{lead_id}/users/{teammate_id}"), &token, None), "remove lead user").await;
    let lp = ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/assign-products"), &token, Some(json!({"product_ids": [product_id]}))), "assign lead product").await;
    assert_eq!(lp["data"]["products"], product_id.to_string());
    ok(app(), authed("DELETE", &format!("/api/v1/crm/leads/{lead_id}/products/{product_id}"), &token, None), "remove lead product").await;
    let ls = ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/assign-sources"), &token, Some(json!({"source_ids": [source_id]}))), "assign lead source").await;
    assert_eq!(ls["data"]["sources"], source_id.to_string());
    ok(app(), authed("DELETE", &format!("/api/v1/crm/leads/{lead_id}/sources/{source_id}"), &token, None), "remove lead source").await;
    let existing_clients = ok(app(), authed("GET", "/api/v1/crm/leads/existing-clients", &token, None), "existing clients").await;
    assert_eq!(existing_clients["data"].as_array().unwrap().len(), 0);
    let available_users = ok(app(), authed("GET", &format!("/api/v1/crm/leads/{lead_id}/available-users"), &token, None), "lead available users").await;
    assert!(available_users["data"].is_array());
    let available_products = ok(app(), authed("GET", &format!("/api/v1/crm/leads/{lead_id}/available-products"), &token, None), "lead available products").await;
    assert!(available_products["data"].as_array().unwrap().iter().any(|p| p["id"] == product_id));
    let available_sources = ok(app(), authed("GET", &format!("/api/v1/crm/leads/{lead_id}/available-sources"), &token, None), "lead available sources").await;
    assert!(available_sources["data"].as_array().unwrap().iter().any(|s| s["id"] == source_id));
    let moved_lead = ok(app(), authed("POST", "/api/v1/crm/leads/order", &token, Some(json!({"lead_id": lead_id, "stage_id": stage2_id}))), "lead order").await;
    assert_eq!(moved_lead["data"]["stage_id"], stage2_id);

    ok(app(), authed("POST", "/api/v1/crm/tasks", &token, Some(json!({"lead_id": lead_id, "name": "Follow up", "date": "2026-12-16", "priority": "high", "status": "pending"}))), "lead task").await;
    ok(app(), authed("POST", "/api/v1/crm/calls", &token, Some(json!({"lead_id": lead_id, "subject": "Intro", "call_type": "outbound", "duration": "10", "user_id": admin_id}))), "lead call").await;
    ok(app(), authed("POST", "/api/v1/crm/lead-emails", &token, Some(json!({"lead_id": lead_id, "subject": "Hello", "to": "ada@example.test", "description": "Intro email"}))), "lead email").await;
    ok(app(), authed("POST", "/api/v1/crm/lead-discussions", &token, Some(json!({"lead_id": lead_id, "comment": "Called customer"}))), "lead discussion").await;
    ok(app(), authed("POST", "/api/v1/crm/lead-files", &token, Some(json!({"lead_id": lead_id, "file_name": "brief.pdf", "file_path": "/storage/brief.pdf"}))), "lead file").await;
    ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/emails"), &token, Some(json!({"subject": "Nested", "to": "ada@example.test", "description": "Nested email"}))), "lead nested email").await;
    ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/discussions"), &token, Some(json!({"comment": "Nested discussion"}))), "lead nested discussion").await;
    let nested_file = ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/files"), &token, Some(json!({"file_name": "nested.pdf", "file_path": "/storage/nested.pdf"}))), "lead nested file").await;
    let nested_file_id = nested_file["data"]["id"].as_i64().unwrap();
    ok(app(), authed("DELETE", &format!("/api/v1/crm/leads/{lead_id}/files/{nested_file_id}"), &token, None), "lead nested file delete").await;
    let stage_show = ok(app(), authed("GET", &format!("/api/v1/crm/stages/{stage1_id}"), &token, None), "crm stage show").await;
    assert_eq!(stage_show["data"]["id"], stage1_id);

    let converted = ok(app(), authed("POST", &format!("/api/v1/crm/leads/{lead_id}/convert-to-deal"), &token, Some(json!({
        "pipeline_id": pipeline_id, "stage_id": dstage_id, "price": 5000,
        "client_name": "Ada Client", "client_email": "ada.client@example.test", "client_password": "secret123"
    }))), "convert lead").await;
    let deal_id = converted["data"]["deal"]["id"].as_i64().unwrap();
    let lead_state: i64 = sqlx::query_scalar("SELECT is_converted::bigint FROM leads WHERE id = $1").bind(lead_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(lead_state, 1);

    let changed = ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/change-status"), &token, Some(json!({"deal_status": "won"}))), "deal status").await;
    assert_eq!(changed["data"]["status"], "won");
    let dl = ok(app(), authed("PATCH", &format!("/api/v1/crm/deals/{deal_id}/labels"), &token, Some(json!({"labels": ["Big"]}))), "deal labels").await;
    assert_eq!(dl["data"]["labels"][0], "Big");
    let client_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'ada.client@example.test'").fetch_one(&db.pool).await.unwrap();
    ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/assign-users"), &token, Some(json!({"user_ids": [teammate_id]}))), "deal users").await;
    ok(app(), authed("DELETE", &format!("/api/v1/crm/deals/{deal_id}/users/{teammate_id}"), &token, None), "deal remove user").await;
    ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/assign-clients"), &token, Some(json!({"client_ids": [client_id]}))), "deal clients").await;
    ok(app(), authed("DELETE", &format!("/api/v1/crm/deals/{deal_id}/clients/{client_id}"), &token, None), "deal remove client").await;
    let dp = ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/assign-products"), &token, Some(json!({"product_ids": [product_id]}))), "deal products").await;
    assert_eq!(dp["data"]["products"][0], product_id);
    ok(app(), authed("DELETE", &format!("/api/v1/crm/deals/{deal_id}/products/{product_id}"), &token, None), "deal remove product").await;
    let ds = ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/assign-sources"), &token, Some(json!({"source_ids": [source_id]}))), "deal sources").await;
    assert_eq!(ds["data"]["sources"][0], source_id);
    ok(app(), authed("DELETE", &format!("/api/v1/crm/deals/{deal_id}/sources/{source_id}"), &token, None), "deal remove source").await;
    let deal_users = ok(app(), authed("GET", &format!("/api/v1/crm/deals/{deal_id}/available-users"), &token, None), "deal available users").await;
    assert!(deal_users["data"].is_array());
    let deal_products = ok(app(), authed("GET", &format!("/api/v1/crm/deals/{deal_id}/available-products"), &token, None), "deal available products").await;
    assert!(deal_products["data"].as_array().unwrap().iter().any(|p| p["id"] == product_id));
    let deal_sources = ok(app(), authed("GET", &format!("/api/v1/crm/deals/{deal_id}/available-sources"), &token, None), "deal available sources").await;
    assert!(deal_sources["data"].as_array().unwrap().iter().any(|s| s["id"] == source_id));
    let moved_deal = ok(app(), authed("POST", "/api/v1/crm/deals/order", &token, Some(json!({"deal_id": deal_id, "stage_id": dstage_id}))), "deal order").await;
    assert_eq!(moved_deal["data"]["stage_id"], dstage_id);
    let existing_clients = ok(app(), authed("GET", "/api/v1/crm/leads/existing-clients", &token, None), "existing clients after conversion").await;
    assert!(existing_clients["data"].as_array().unwrap().iter().any(|c| c["email"] == "ada.client@example.test"));
    ok(app(), authed("POST", "/api/v1/deal/tasks", &token, Some(json!({"deal_id": deal_id, "name": "Send proposal", "date": "2026-12-20", "priority": "medium", "status": "pending"}))), "deal task").await;
    ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/emails"), &token, Some(json!({"subject": "Deal", "to": "ada.client@example.test", "description": "Deal email"}))), "deal nested email").await;
    ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/discussions"), &token, Some(json!({"comment": "Deal nested discussion"}))), "deal nested discussion").await;
    let deal_file = ok(app(), authed("POST", &format!("/api/v1/crm/deals/{deal_id}/files"), &token, Some(json!({"file_name": "deal.pdf", "file_path": "/storage/deal.pdf"}))), "deal nested file").await;
    let deal_file_id = deal_file["data"]["id"].as_i64().unwrap();
    ok(app(), authed("DELETE", &format!("/api/v1/crm/deals/{deal_id}/files/{deal_file_id}"), &token, None), "deal nested file delete").await;
    ok(app(), authed("POST", "/api/v1/deal/calls", &token, Some(json!({"deal_id": deal_id, "subject": "Pricing", "call_type": "outbound", "duration": "15", "user_id": admin_id}))), "deal call").await;

    let dash = ok(app(), authed("GET", "/api/v1/dashboard/crm", &token, None), "crm dashboard").await;
    assert_eq!(dash["data"]["leads"], 1);
    assert_eq!(dash["data"]["deals"], 1);
    let ri = ok(app(), authed("GET", "/api/v1/crm/reports", &token, None), "reports index").await;
    assert_eq!(ri["data"]["reports"].as_array().unwrap().len(), 2);
    let lr = ok(app(), authed("GET", "/api/v1/crm/reports/leads", &token, None), "lead reports").await;
    assert_eq!(lr["data"]["total_leads"], 1);
    assert_eq!(lr["data"]["converted_leads"], 1);
    let dr = ok(app(), authed("GET", "/api/v1/crm/reports/deals", &token, None), "deal reports").await;
    assert_eq!(dr["data"]["total_deals"], 1);

    // Mobile Lead API.
    let m_home = ok(app(), authed("POST", "/api/v1/lead/home", &token, Some(json!({}))), "lead mobile home").await;
    assert_eq!(m_home["data"]["leads"], 1);
    let m_pipelines = ok(app(), authed("GET", "/api/v1/lead/pipelines", &token, None), "lead mobile pipelines").await;
    assert!(m_pipelines["data"].as_array().unwrap().iter().any(|p| p["id"] == pipeline_id));
    let m_pipeline = ok(app(), authed("POST", "/api/v1/lead/pipeline-create-update", &token, Some(json!({"name": "Mobile Pipeline"}))), "lead mobile pipeline create").await;
    let m_pipeline_id = m_pipeline["data"]["id"].as_i64().unwrap();
    let m_pipeline = ok(app(), authed("POST", "/api/v1/lead/pipeline-create-update", &token, Some(json!({"id": m_pipeline_id, "name": "Mobile Pipeline Updated"}))), "lead mobile pipeline update").await;
    assert_eq!(m_pipeline["data"]["name"], "Mobile Pipeline Updated");
    let m_stages = ok(app(), authed("POST", "/api/v1/lead/lead-stages", &token, Some(json!({"pipeline_id": pipeline_id}))), "lead mobile stages").await;
    assert!(m_stages["data"].as_array().unwrap().len() >= 2);
    let m_stage = ok(app(), authed("POST", "/api/v1/lead/lead-stage-create-update", &token, Some(json!({"name": "Mobile Stage", "pipeline_id": m_pipeline_id, "order": 1}))), "lead mobile stage create").await;
    let m_stage_id = m_stage["data"]["id"].as_i64().unwrap();
    let m_stage = ok(app(), authed("POST", "/api/v1/lead/lead-stage-create-update", &token, Some(json!({"id": m_stage_id, "name": "Mobile Stage 2"}))), "lead mobile stage update").await;
    assert_eq!(m_stage["data"]["name"], "Mobile Stage 2");
    let m_board = ok(app(), authed("POST", "/api/v1/lead/leadboard", &token, Some(json!({"pipeline_id": pipeline_id}))), "lead mobile board").await;
    assert!(m_board["data"].as_array().unwrap().iter().any(|l| l["id"] == lead_id));
    let m_details = ok(app(), authed("POST", "/api/v1/lead/lead-details", &token, Some(json!({"lead_id": lead_id}))), "lead mobile details").await;
    assert_eq!(m_details["data"]["id"], lead_id);
    assert!(m_details["data"]["tasks"].is_array());
    let m_users = ok(app(), authed("GET", "/api/v1/lead/get-users", &token, None), "lead mobile users").await;
    assert!(m_users["data"].is_array());
    let m_request_data = ok(app(), authed("GET", "/api/v1/lead/get-request-data", &token, None), "lead mobile request data").await;
    assert!(m_request_data["data"]["pipelines"].is_array());
    let m_lead = ok(app(), authed("POST", "/api/v1/lead/lead-create-update", &token, Some(json!({
        "name": "Mobile Lead", "email": "mobile.lead@example.test", "subject": "Mobile inquiry",
        "phone": "555-0199", "pipeline_id": pipeline_id, "stage_id": stage1_id, "date": "2026-12-20"
    }))), "lead mobile create").await;
    let m_lead_id = m_lead["data"]["id"].as_i64().unwrap();
    let m_stage_update = ok(app(), authed("POST", "/api/v1/lead/lead-stage-update", &token, Some(json!({"lead_id": m_lead_id, "stage_id": stage2_id}))), "lead mobile stage update").await;
    assert_eq!(m_stage_update["data"]["stage_id"], stage2_id);
    let m_lead_update = ok(app(), authed("POST", "/api/v1/lead/lead-create-update", &token, Some(json!({"lead_id": m_lead_id, "name": "Mobile Lead Updated", "email": "mobile.lead@example.test", "subject": "Updated"}))), "lead mobile update").await;
    assert_eq!(m_lead_update["data"]["name"], "Mobile Lead Updated");
    let m_delete = ok(app(), authed("POST", "/api/v1/lead/lead-delete", &token, Some(json!({"lead_id": m_lead_id}))), "lead mobile delete").await;
    assert_eq!(m_delete["data"]["success"], true);

    db.cleanup().await;
}
