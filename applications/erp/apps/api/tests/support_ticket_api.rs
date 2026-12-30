mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "create-contact", "create-faq", "create-knowledge-base", "create-support-ticket-custom-pages",
    "create-support-ticket-quick-links", "create-support-ticket-settings", "create-support-tickets",
    "create-ticket-categories", "delete-contact", "delete-faq", "delete-knowledge-base",
    "delete-support-ticket-custom-pages", "delete-support-ticket-quick-links",
    "delete-support-ticket-settings", "delete-support-tickets", "delete-ticket-categories", "edit-contact",
    "edit-faq", "edit-knowledge-base", "edit-support-ticket-brand-settings",
    "edit-support-ticket-custom-pages", "edit-support-ticket-quick-links", "edit-support-ticket-settings",
    "edit-support-tickets", "edit-ticket-categories", "manage-contact", "manage-dashboard-support-ticket",
    "manage-faq", "manage-knowledge-base", "manage-support-ticket-brand-settings",
    "manage-support-ticket-custom-pages", "manage-support-ticket-quick-links",
    "manage-support-ticket-settings", "manage-support-tickets", "manage-ticket-categories",
    "view-support-tickets",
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
fn public(method: &str, uri: &str) -> Request<Body> {
    Request::builder().method(method).uri(uri).body(Body::empty()).unwrap()
}
fn public_post(uri: &str, body: Value) -> Request<Body> {
    Request::builder().method("POST").uri(uri).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()
}

#[tokio::test]
async fn support_ticket_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let user_id = seed_user(&db.pool, "support-admin@example.test", "support-admin", PERMISSIONS).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "support-admin@example.test").await;
    let app = || app.clone();

    let category = ok(app(), authed("POST", "/api/v1/support-ticket/ticket-categories", &token, Some(json!({"name": "Technical", "color": "#112233"}))), "ticket category").await;
    let category_id = category["data"]["id"].as_i64().unwrap();
    let ticket = ok(app(), authed("POST", "/api/v1/support-tickets", &token, Some(json!({
        "ticket_id": "TKT-1001", "name": "Grace Hopper", "email": "grace@example.test",
        "user_id": user_id, "account_type": "user", "category": category_id,
        "subject": "Cannot login", "status": "open", "description": "Password reset fails"
    }))), "ticket").await;
    let ticket_id = ticket["data"]["id"].as_i64().unwrap();
    let attach_payload = json!([{"id": 11, "name": "one.png"}, {"id": 12, "name": "two.png"}]).to_string();
    let attached = ok(app(), authed("PUT", &format!("/api/v1/support-tickets/{ticket_id}"), &token, Some(json!({"attachments": attach_payload}))), "attach ticket").await;
    let attached_count = attached["data"]["attachments"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).and_then(|v| v.as_array().map(|a| a.len()));
    assert_eq!(attached_count, Some(2));
    let detached = ok(app(), authed("DELETE", &format!("/api/v1/support-tickets-attachment/{ticket_id}/destroy/11"), &token, None), "attachment destroy").await;
    let detached_count = detached["data"]["ticket"]["attachments"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).and_then(|v| v.as_array().map(|a| a.len()));
    assert_eq!(detached_count, Some(1));
    let faq = ok(app(), authed("POST", "/api/v1/support-ticket-faq", &token, Some(json!({"title": "How to reset", "description": "Use forgot password"}))), "faq").await;
    assert!(faq["data"]["id"].as_i64().unwrap() > 0);
    let kib = ok(app(), authed("POST", "/api/v1/support-ticket/knowledge-categories", &token, Some(json!({"title": "Getting Started"}))), "kb category").await;
    assert!(kib["data"]["id"].as_i64().unwrap() > 0);
    let knowledge = ok(app(), authed("POST", "/api/v1/support-ticket-knowledge", &token, Some(json!({"category": "Getting Started", "title": "Onboarding", "description": "First steps"}))), "knowledge").await;
    assert!(knowledge["data"]["id"].as_i64().unwrap() > 0);
    let contact = ok(app(), authed("POST", "/api/v1/support-ticket-contact", &token, Some(json!({"first_name": "Alan", "last_name": "Turing", "email": "alan@example.test", "subject": "Hello", "message": "Need help"}))), "contact").await;
    assert!(contact["data"]["id"].as_i64().unwrap() > 0);
    let contact_id = contact["data"]["id"].as_i64().unwrap();
    let contact_show = ok(app(), authed("GET", &format!("/api/v1/support-ticket-contact/{contact_id}/show"), &token, None), "contact show").await;
    assert_eq!(contact_show["data"]["contact"]["email"], "alan@example.test");
    let page = ok(app(), authed("POST", "/api/v1/support-ticket/custom-pages", &token, Some(json!({"title": "Privacy", "slug": "privacy", "contents": "Policy text", "enable_page_footer": "on"}))), "custom page").await;
    assert!(page["data"]["id"].as_i64().unwrap() > 0);
    let link = ok(app(), authed("POST", "/api/v1/support-ticket/quick-links", &token, Some(json!({"title": "Docs", "icon": "book", "link": "https://example.test/docs", "order": 1}))), "quick link").await;
    assert!(link["data"]["id"].as_i64().unwrap() > 0);

    let dash = ok(app(), authed("GET", "/api/v1/dashboard/support-ticket", &token, None), "dashboard").await;
    assert_eq!(dash["data"]["total_tickets"], 1);
    assert_eq!(dash["data"]["faqs"], 1);

    for role in ["client", "vendor", "staff"] {
        let role_dash = ok(app(), authed("GET", &format!("/api/v1/dashboard/support-ticket/{role}"), &token, None), "role dashboard").await;
        assert_eq!(role_dash["data"]["total_tickets"], 1);
    }
    // Split settings sections.
    let brand = ok(app(), authed("GET", "/api/v1/support-ticket/settings/brand", &token, None), "brand get").await;
    assert_eq!(brand["data"]["settings"]["titleText"], "");
    ok(app(), authed("POST", "/api/v1/support-ticket/settings/brand", &token, Some(json!({
        "settings": {"titleText": "Acme Support", "footerText": "Footer", "logo_dark": "logo.png", "favicon": "favicon.ico"}
    }))), "brand update").await;
    let brand = ok(app(), authed("GET", "/api/v1/support-ticket/settings/brand", &token, None), "brand get 2").await;
    assert_eq!(brand["data"]["settings"]["title_text"], "Acme Support");
    ok(app(), authed("POST", "/api/v1/support-ticket/seo-settings", &token, Some(json!({
        "settings": {"metaTitle": "Acme Help", "metaDescription": "Get support", "metaKeywords": "help", "metaImage": "/meta.png"}
    }))), "seo update").await;
    let seo = ok(app(), authed("GET", "/api/v1/support-ticket/seo-settings", &token, None), "seo get").await;
    assert_eq!(seo["data"]["settings"]["metaTitle"], "Acme Help");
    ok(app(), authed("POST", "/api/v1/support-ticket/custom-domain", &token, Some(json!({
        "custom_domain": "http://Support.Example.Test/"
    }))), "domain update").await;
    let domain = ok(app(), authed("GET", "/api/v1/support-ticket/custom-domain", &token, None), "domain get").await;
    assert_eq!(domain["data"]["customDomain"], "support.example.test");
    ok(app(), authed("POST", "/api/v1/support-ticket/title-sections", &token, Some(json!({"title": "How can we help?", "description": "Search or browse"}))), "title sections update").await;
    let titles = ok(app(), authed("GET", "/api/v1/support-ticket/title-sections", &token, None), "title sections get").await;
    assert_eq!(titles["data"]["titleSections"]["title"], "How can we help?");
    ok(app(), authed("POST", "/api/v1/support-ticket/cta-sections", &token, Some(json!({"title": "Still stuck?", "button_text": "Contact"}))), "cta sections update").await;
    let cta = ok(app(), authed("GET", "/api/v1/support-ticket/cta-sections", &token, None), "cta sections get").await;
    assert_eq!(cta["data"]["ctaSections"]["button_text"], "Contact");
    ok(app(), authed("POST", "/api/v1/support-ticket/support-information", &token, Some(json!({"support_hours": "9-5"}))), "support info update").await;
    let info = ok(app(), authed("GET", "/api/v1/support-ticket/support-information", &token, None), "support info get").await;
    assert_eq!(info["data"]["supportInformation"]["support_hours"], "9-5");
    ok(app(), authed("POST", "/api/v1/support-ticket/contact-information", &token, Some(json!({"email": "help@example.test", "phone": "555-0100", "address": "1 Main St"}))), "contact info update").await;
    let cinfo = ok(app(), authed("GET", "/api/v1/support-ticket/contact-information", &token, None), "contact info get").await;
    assert_eq!(cinfo["data"]["contactInformation"]["email"], "help@example.test");
    let support_cats = ok(app(), authed("GET", "/api/v1/support-ticket/support-categories", &token, None), "support categories").await;
    assert_eq!(support_cats["data"].as_array().unwrap().len(), 1);
    let user_data = ok(app(), authed("POST", "/api/v1/support-ticket/getUser", &token, Some(json!({"user_id": user_id}))), "get user").await;
    assert_eq!(user_data["data"]["email"], "support-admin@example.test");
    let attachment = ok(app(), authed("POST", "/api/v1/support-ticket/download-attachment", &token, Some(json!({"path": "tickets/file.pdf"}))), "download attachment").await;
    assert_eq!(attachment["data"]["file_url"], "/storage/media/tickets/file.pdf");
    let grid = ok(app(), authed("GET", "/api/v1/support-ticket/grid", &token, None), "grid").await;
    assert_eq!(grid["data"][0]["category_name"], "Technical");
    let grid_closed = ok(app(), authed("GET", "/api/v1/support-ticket/grid/closed", &token, None), "grid closed").await;
    assert_eq!(grid_closed["data"].as_array().unwrap().len(), 0);
    let search = ok(app(), authed("GET", "/api/v1/support-tickets/list/search/open", &token, None), "search list").await;
    assert!(!search["data"].is_null());
    let custom_fields = ok(app(), authed("POST", "/api/v1/custom-fields", &token, Some(json!({"fields": []}))), "custom fields").await;
    assert_eq!(custom_fields["data"]["success"], true);
    // Mobile staff API.
    let mobile_home = ok(app(), authed("GET", "/api/v1/support-ticket/home", &token, None), "mobile home").await;
    assert_eq!(mobile_home["data"]["total_tickets"], 1);
    let request_data = ok(app(), authed("GET", "/api/v1/support-ticket/get-request-data", &token, None), "mobile request data").await;
    assert_eq!(request_data["data"]["ticket_categories"].as_array().unwrap().len(), 1);
    let mobile_tickets = ok(app(), authed("GET", "/api/v1/support-ticket/tickets", &token, None), "mobile tickets").await;
    assert!(mobile_tickets["data"].as_array().unwrap().iter().any(|t| t["ticket_id"] == "TKT-1001"));
    let mobile_created = ok(app(), authed("POST", "/api/v1/support-ticket/ticket/store", &token, Some(json!({
        "name": "Mobile User", "email": "mobile@example.test", "category": category_id,
        "subject": "Mobile ticket", "description": "Created from mobile"
    }))), "mobile ticket store").await;
    let mobile_ticket_id = mobile_created["data"]["ticket"]["id"].as_i64().unwrap();
    let mobile_updated = ok(app(), authed("POST", &format!("/api/v1/support-ticket/ticket/update/{mobile_ticket_id}"), &token, Some(json!({"subject": "Updated mobile ticket", "status": "Closed"}))), "mobile ticket update").await;
    assert_eq!(mobile_updated["data"]["ticket"]["subject"], "Updated mobile ticket");
    let mobile_note = ok(app(), authed("POST", &format!("/api/v1/support-ticket/ticket/note/store/{mobile_ticket_id}"), &token, Some(json!({"note": "Mobile note"}))), "mobile ticket note").await;
    assert_eq!(mobile_note["data"]["note"], "Mobile note");
    let mobile_reply = ok(app(), authed("POST", &format!("/api/v1/support-ticket/ticket/add-reply/{mobile_ticket_id}"), &token, Some(json!({"description": "Mobile reply"}))), "mobile ticket reply").await;
    assert_eq!(mobile_reply["data"]["success"], true);
    let mobile_deleted = ok(app(), authed("POST", &format!("/api/v1/support-ticket/ticket/delete/{mobile_ticket_id}"), &token, None), "mobile ticket delete").await;
    assert_eq!(mobile_deleted["data"]["success"], true);
    let knowledges = ok(app(), authed("GET", "/api/v1/support-ticket/knowledges", &token, None), "mobile knowledges").await;
    assert_eq!(knowledges["data"].as_array().unwrap().len(), 1);
    let kb_created = ok(app(), authed("POST", "/api/v1/support-ticket/knowledge/store", &token, Some(json!({"category": "Mobile", "title": "Mobile KB", "description": "Help"}))), "mobile knowledge store").await;
    let kb_id = kb_created["data"]["knowledge"]["id"].as_i64().unwrap();
    let kb_updated = ok(app(), authed("POST", &format!("/api/v1/support-ticket/knowledge/update/{kb_id}"), &token, Some(json!({"title": "Updated KB"}))), "mobile knowledge update").await;
    assert_eq!(kb_updated["data"]["knowledge"]["title"], "Updated KB");
    ok(app(), authed("POST", &format!("/api/v1/support-ticket/knowledge/delete/{kb_id}"), &token, None), "mobile knowledge delete").await;
    let faqs = ok(app(), authed("GET", "/api/v1/support-ticket/faqs", &token, None), "mobile faqs").await;
    assert_eq!(faqs["data"].as_array().unwrap().len(), 1);
    let faq_created = ok(app(), authed("POST", "/api/v1/support-ticket/faqs/store", &token, Some(json!({"title": "Mobile FAQ", "description": "Answer"}))), "mobile faq store").await;
    let faq_id = faq_created["data"]["faq"]["id"].as_i64().unwrap();
    let faq_updated = ok(app(), authed("POST", &format!("/api/v1/support-ticket/faq/update/{faq_id}"), &token, Some(json!({"title": "Updated FAQ"}))), "mobile faq update").await;
    assert_eq!(faq_updated["data"]["faq"]["title"], "Updated FAQ");
    ok(app(), authed("POST", &format!("/api/v1/support-ticket/faq/delete/{faq_id}"), &token, None), "mobile faq delete").await;

    // Public support portal.
    sqlx::query("UPDATE users SET slug = 'acme' WHERE id = $1").bind(user_id).execute(&db.pool).await.unwrap();
    let portal = ok(app(), public("GET", "/api/v1/support-ticket/portal/acme"), "portal index").await;
    assert_eq!(portal["data"]["categories"].as_array().unwrap().len(), 1);
    assert_eq!(portal["data"]["faqs"].as_array().unwrap().len(), 1);
    ok(app(), public("GET", "/api/v1/support-ticket/portal/acme/create"), "portal create form").await;
    let created = ok(app(), public_post("/api/v1/support-ticket/portal/acme/store", json!({
        "name": "Katherine Johnson", "email": "katherine@example.test", "category": category_id,
        "subject": "Orbit calculation", "description": "Need trajectory help",
        "fields": {"Department": "Engineering"}
    })), "portal ticket create").await;
    let ext_ticket_id = created["data"]["ticket"]["ticket_id"].as_str().unwrap().to_string();
    let db_ticket_id = created["data"]["ticket"]["id"].as_i64().unwrap();
    assert_eq!(created["data"]["success"], true);
    let found = ok(app(), public_post("/api/v1/support-ticket/portal/acme/search", json!({
        "ticket_id": ext_ticket_id, "email": "katherine@example.test"
    })), "portal search").await;
    assert_eq!(found["data"]["ticket"]["id"], db_ticket_id);
    let reply = ok(app(), public_post(&format!("/api/v1/support-ticket/portal/acme/tickets/{db_ticket_id}/reply"), json!({"description": "Any update?"})), "portal reply").await;
    assert_eq!(reply["data"]["sender"], "customer");
    let shown = ok(app(), public("GET", &format!("/api/v1/support-ticket/portal/acme/tickets/{ext_ticket_id}")), "portal ticket show").await;
    assert_eq!(shown["data"]["conversions"].as_array().unwrap().len(), 1);
    ok(app(), public("GET", "/api/v1/support-ticket/portal/acme/knowledge"), "portal knowledge").await;
    let article_id = knowledge["data"]["id"].as_i64().unwrap();
    ok(app(), public("GET", &format!("/api/v1/support-ticket/portal/acme/knowledge/{article_id}")), "portal knowledge article").await;
    let faqs = ok(app(), public("GET", "/api/v1/support-ticket/portal/acme/faq"), "portal faq").await;
    assert_eq!(faqs["data"].as_array().unwrap().len(), 1);
    ok(app(), public("GET", "/api/v1/support-ticket/portal/acme/contact"), "portal contact info").await;
    let contact_saved = ok(app(), public_post("/api/v1/support-ticket/portal/acme/contact", json!({
        "first_name": "Dorothy", "last_name": "Vaughan", "email": "dorothy@example.test", "subject": "Hi", "message": "Question"
    })), "portal contact store").await;
    assert_eq!(contact_saved["data"]["success"], true);
    let custom = ok(app(), public("GET", "/api/v1/support-ticket/portal/acme/support-page/privacy"), "portal custom page").await;
    assert_eq!(custom["data"]["slug"], "privacy");
    let (not_found_status, _) = send(app(), public("GET", "/api/v1/support-ticket/portal/acme/tickets/DOES-NOT-EXIST")).await;
    assert_eq!(not_found_status, StatusCode::NOT_FOUND);

    let kb_export = ok(app(), authed("GET", "/api/v1/knowledge/import/export", &token, None), "knowledge export").await;
    assert_eq!(kb_export["data"]["columns"][0], "title");
    let modal = ok(app(), authed("GET", "/api/v1/knowledge/import/modal", &token, None), "knowledge modal").await;
    assert_eq!(modal["data"]["kind"], "knowledge");
    let preview = ok(app(), authed("POST", "/api/v1/knowledge/import", &token, Some(json!({"csv": "title,description,category\nImported KB,Imported body,General"}))), "knowledge preview").await;
    assert_eq!(preview["data"]["status"], true);
    assert!(preview["data"]["html"].as_str().unwrap().contains("<th>title</th>"));
    let imported_kb = ok(app(), authed("POST", "/api/v1/knowledge/data/import", &token, Some(json!({"csv": "title,description,category\nImported KB,Imported body,General"}))), "knowledge import").await;
    assert_eq!(imported_kb["data"]["imported"], 1);
    let faq_preview = ok(app(), authed("POST", "/api/v1/faq/import", &token, Some(json!({"rows": [{"title": "Imported FAQ", "description": "Answer"}]}))), "faq preview").await;
    assert_eq!(faq_preview["data"]["row_count"], 1);
    let imported_faq = ok(app(), authed("POST", "/api/v1/faq/data/import", &token, Some(json!({"rows": [{"title": "Imported FAQ", "description": "Answer"}]}))), "faq import").await;
    assert_eq!(imported_faq["data"]["imported"], 1);
    let cat_export = ok(app(), authed("GET", "/api/v1/knowledge-category/import", &token, None), "category export").await;
    assert_eq!(cat_export["data"]["kind"], "knowledge-category");
    let cat_import = ok(app(), authed("POST", "/api/v1/knowledge-category/data/import", &token, Some(json!({"rows": [{"title": "Imported Category"}]}))), "category import").await;
    assert_eq!(cat_import["data"]["imported"], 1);
    let setting_alias = ok(app(), authed("POST", "/api/v1/support-ticket/setting/store", &token, Some(json!({"settings": {"supportTitle": "Alias Support"}}))), "setting alias").await;
    assert!(setting_alias["data"].as_array().unwrap().iter().any(|row| row["key"] == "supportTitle"));
    let noted = ok(app(), authed("POST", &format!("/api/v1/support-ticket/{ticket_id}/note"), &token, Some(json!({"note": "Escalated to L2"}))), "ticket note").await;
    assert_eq!(noted["data"]["note"], "Escalated to L2");
    let conv = ok(app(), authed("POST", &format!("/api/v1/support-ticket/{ticket_id}/send-conversion"), &token, Some(json!({"sender": "agent", "description": "Please try reset link"}))), "conversion").await;
    let conv_id = conv["data"]["id"].as_i64().unwrap();
    let reply_edit = ok(app(), authed("GET", &format!("/api/v1/support-ticket/{ticket_id}/reply/{conv_id}/edit"), &token, None), "reply edit").await;
    assert_eq!(reply_edit["data"]["id"], conv_id);
    let updated = ok(app(), authed("PUT", &format!("/api/v1/support-ticket/{ticket_id}/reply/{conv_id}"), &token, Some(json!({"description": "Updated guidance"}))), "reply update").await;
    assert_eq!(updated["data"]["description"], "Updated guidance");
    ok(app(), authed("DELETE", &format!("/api/v1/support-ticket/{ticket_id}/reply/{conv_id}"), &token, None), "reply delete").await;

    let field = ok(app(), authed("POST", "/api/v1/support-ticket-fields", &token, Some(json!({"name": "Department", "type": "text", "placeholder": "Dept", "width": "6", "order": 1, "status": 1, "is_required": false}))), "ticket field").await;
    assert!(field["data"]["id"].as_i64().unwrap() > 0);
    let fields = ok(app(), authed("GET", "/api/v1/support-ticket/fields/get", &token, None), "fields get").await;
    assert_eq!(fields["data"].as_array().unwrap().len(), 1);

    let settings = ok(app(), authed("POST", "/api/v1/support-ticket/settings/update", &token, Some(json!({"settings": {"support_prefix": "SUP", "support_portal_enabled": "on"}}))), "settings").await;
    assert!(settings["data"].as_array().unwrap().len() >= 2);


    db.cleanup().await;
}
