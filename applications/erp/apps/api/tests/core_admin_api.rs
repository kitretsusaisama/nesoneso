mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "approve-bank-transfer-requests", "change-password-users", "clear-cache", "create-coupons",
    "create-email-templates", "create-helpdesk-categories", "create-helpdesk-replies",
    "create-helpdesk-tickets", "create-media", "create-media-directories", "create-plans", "create-roles",
    "create-users", "delete-bank-transfer-requests", "delete-coupons", "delete-email-templates",
    "delete-helpdesk-categories", "delete-helpdesk-replies", "delete-helpdesk-tickets", "delete-media",
    "delete-media-directories", "delete-messages", "delete-plans", "delete-roles", "delete-users",
    "download-media", "edit-bank-transfer-settings", "edit-brand-settings", "edit-company-settings",
    "edit-cookie-settings", "edit-coupons", "edit-email-settings", "edit-email-templates",
    "edit-helpdesk-categories", "edit-helpdesk-replies", "edit-helpdesk-tickets", "edit-media-directories",
    "edit-messages", "edit-notification-templates", "edit-plans", "edit-profile", "edit-pusher-settings",
    "edit-roles", "edit-seo-settings", "edit-storage-settings", "edit-system-settings", "edit-users",
    "impersonate-users", "manage-add-on", "manage-bank-transfer-requests", "manage-cookie-settings",
    "manage-coupons", "manage-email-templates", "manage-helpdesk-categories", "manage-helpdesk-replies",
    "manage-helpdesk-tickets", "manage-languages", "manage-media", "manage-media-directories",
    "manage-messenger", "manage-notification-templates", "manage-orders", "manage-plans", "manage-profile",
    "manage-roles", "manage-settings", "manage-users", "reject-bank-transfer-requests", "send-messages",
    "toggle-favorite-messages", "toggle-pinned-messages", "view-login-history", "view-users",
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
async fn login(app: &Router, email: &str, password: &str) -> String {
    let req = Request::builder().method("POST").uri("/api/v1/auth/login").header("content-type", "application/json")
        .body(Body::from(json!({"email": email, "password": password}).to_string())).unwrap();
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
async fn core_admin_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "core-admin@example.test", "core-admin", PERMISSIONS).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "core-admin@example.test", "password123").await;
    let app_router = app.clone();
    let app = || app.clone();

    // Users CRUD + profile.
    let user = ok(app(), authed("POST", "/api/v1/users", &token, Some(json!({
        "name": "Jane User", "email": "jane@example.test", "password": "secret123", "type": "company"
    }))), "create user").await;
    let user_id = user["data"]["id"].as_i64().unwrap();
    assert!(user["data"].get("password").is_none());
    let users = ok(app(), authed("GET", "/api/v1/users?search=jane", &token, None), "list users").await;
    assert_eq!(users["data"].as_array().unwrap().len(), 1);
    let updated = ok(app(), authed("PUT", &format!("/api/v1/users/{user_id}"), &token, Some(json!({"name": "Jane Updated", "mobile_no": "555-0100"}))), "update user").await;
    assert_eq!(updated["data"]["name"], "Jane Updated");
    ok(app(), authed("PATCH", &format!("/api/v1/users/{user_id}/change-password"), &token, Some(json!({"password": "newpass123"}))), "change password").await;
    let new_token = login(&app_router, "jane@example.test", "newpass123").await;
    assert!(!new_token.is_empty());
    let profile = ok(app(), authed("GET", "/api/v1/profile", &token, None), "profile get").await;
    assert_eq!(profile["data"]["id"], admin_id);
    let profile_up = ok(app(), authed("PATCH", "/api/v1/profile", &token, Some(json!({"name": "Core Admin", "mobile_no": "555-0199"}))), "profile update").await;
    assert_eq!(profile_up["data"]["name"], "Core Admin");
    let hist = ok(app(), authed("GET", "/api/v1/users/login/history", &token, None), "login history").await;
    assert!(hist["data"].is_array());
    ok(app(), authed("POST", &format!("/api/v1/users/{user_id}/impersonate"), &token, None), "impersonate").await;

    // Roles.
    let role_created = ok(app(), authed("POST", "/api/v1/roles", &token, Some(json!({"name": "ops-role", "label": "Ops Role", "permissions": ["manage-users", "manage-plans"]}))), "create role").await;
    let role_id = role_created["data"]["id"].as_i64().unwrap();
    assert_eq!(role_created["data"]["permissions"].as_array().unwrap().len(), 2);
    let roles = ok(app(), authed("GET", "/api/v1/roles", &token, None), "roles list").await;
    assert!(roles["data"].as_array().unwrap().iter().any(|r| r["id"] == role_id));
    let role_up = ok(app(), authed("PUT", &format!("/api/v1/roles/{role_id}"), &token, Some(json!({"label": "Operations", "permissions": ["manage-users"]}))), "update role").await;
    assert_eq!(role_up["data"]["label"], "Operations");
    let perms = ok(app(), authed("GET", "/api/v1/permissions", &token, None), "permissions").await;
    assert!(!perms["data"].as_array().unwrap().is_empty());

    // Settings.
    let settings = ok(app(), authed("POST", "/api/v1/settings/brand", &token, Some(json!({"settings": {"brand_name": "EGHIL ERP", "defaultCurrency": "USD"}}))), "brand settings").await;
    assert_eq!(settings["data"]["brand_name"], "EGHIL ERP");
    let settings_get = ok(app(), authed("GET", "/api/v1/settings", &token, None), "settings get").await;
    assert_eq!(settings_get["data"]["brand_name"], "EGHIL ERP");
    ok(app(), authed("POST", "/api/v1/settings/company", &token, Some(json!({"settings": {"company_name": "Acme"}}))), "company settings").await;
    ok(app(), authed("POST", "/api/v1/settings/email/test", &token, None), "test email").await;

    // Plans, coupons, subscriptions, orders.
    let plan = ok(app(), authed("POST", "/api/v1/plans", &token, Some(json!({
        "name": "Basic", "description": "Starter", "free_plan": false, "number_of_users": 5,
        "package_price_monthly": 10, "package_price_yearly": 100, "status": true,
        "storage_limit": 1024, "trial": true, "trial_days": 7, "modules": ["ProductService"]
    }))), "plan").await;
    let plan_id = plan["data"]["id"].as_i64().unwrap();
    let plans = ok(app(), authed("GET", "/api/v1/plans", &token, None), "plans list").await;
    assert_eq!(plans["data"].as_array().unwrap().len(), 1);
    let coupon = ok(app(), authed("POST", "/api/v1/coupons", &token, Some(json!({
        "code": "SAVE10", "name": "Ten Percent", "description": "10% off", "type": "percentage",
        "discount": 10, "status": true, "expiry_date": "2027-12-31 23:59:59",
        "limit": 100, "limit_per_user": 1, "minimum_spend": 0, "maximum_spend": null
    }))), "coupon").await;
    assert!(coupon["data"]["id"].as_i64().unwrap() > 0);
    let applied = ok(app(), authed("POST", "/api/v1/plans/apply-coupon", &token, Some(json!({"coupon_code": "SAVE10", "price": 100}))), "apply coupon").await;
    assert_eq!(applied["data"]["valid"], true);
    assert_eq!(applied["data"]["final_amount"], 90.0);
    let info = ok(app(), authed("GET", &format!("/api/v1/plans/{plan_id}/subscribe"), &token, None), "plan subscribe info").await;
    assert_eq!(info["data"]["plan"]["name"], "Basic");
    let trial = ok(app(), authed("POST", &format!("/api/v1/plans/{plan_id}/start-trial"), &token, Some(json!({"user_id": user_id}))), "start trial").await;
    assert_eq!(trial["data"]["trial_days"], 7);
    let sub = ok(app(), authed("POST", "/api/v1/subscriptions", &token, Some(json!({
        "plan_id": plan_id, "user_id": user_id, "time_period": "Month", "coupon_code": "SAVE10"
    }))), "subscription").await;
    let order_id = sub["data"]["order"]["order_id"].as_str().unwrap().to_string();
    assert_eq!(sub["data"]["price"], 9.0);
    let orders = ok(app(), authed("GET", "/api/v1/orders?search=ORD", &token, None), "orders list").await;
    assert_eq!(orders["data"].as_array().unwrap().len(), 1);
    let order_db_id = orders["data"][0]["id"].as_i64().unwrap();
    ok(app(), authed("GET", &format!("/api/v1/orders/{order_db_id}"), &token, None), "order show").await;

    // Bank transfer payment flow.
    let payment = ok(app(), authed("POST", "/api/v1/bank-transfer", &token, Some(json!({
        "order_id": order_id, "price": 9.0, "price_currency": "USD", "user_id": user_id,
        "attachment": "/storage/receipt.pdf", "request": "Paid via wire"
    }))), "bank transfer").await;
    let payment_id = payment["data"]["id"].as_i64().unwrap();
    let payments = ok(app(), authed("GET", "/api/v1/bank-transfer", &token, None), "bank transfers list").await;
    assert_eq!(payments["data"].as_array().unwrap().len(), 1);
    let approved = ok(app(), authed("POST", &format!("/api/v1/bank-transfer/{payment_id}/approve"), &token, None), "approve bank transfer").await;
    assert_eq!(approved["data"]["payment"]["status"], "approved");
    assert_eq!(approved["data"]["order"]["payment_status"], "succeeded");

    // Add-ons and active modules.
    let addon = ok(app(), authed("POST", "/api/v1/add-ons/install", &token, Some(json!({
        "module": "ProductService", "name": "Product Service", "package_name": "ProductService",
        "monthly_price": 5, "yearly_price": 50
    }))), "install addon").await;
    assert_eq!(addon["data"][0]["module"], "ProductService");
    let addons = ok(app(), authed("GET", "/api/v1/add-ons", &token, None), "addons list").await;
    assert_eq!(addons["data"].as_array().unwrap().len(), 1);
    ok(app(), authed("POST", "/api/v1/add-on/ProductService/enable", &token, Some(json!({"enabled": false}))), "disable addon").await;
    let modules = ok(app(), authed("GET", "/api/v1/user/active-modules", &token, None), "active modules").await;
    assert!(modules["data"].is_array());

    // Helpdesk.
    let hcat = ok(app(), authed("POST", "/api/v1/helpdesk-categories", &token, Some(json!({"name": "Billing", "color": "#112233", "is_active": true, "description": "Billing issues"}))), "helpdesk category").await;
    let hcat_id = hcat["data"]["id"].as_i64().unwrap();
    let hticket = ok(app(), authed("POST", "/api/v1/helpdesk-tickets", &token, Some(json!({
        "ticket_id": "HD-00001", "title": "Invoice question", "description": "Need copy", "priority": "medium", "status": "open", "category_id": hcat_id
    }))), "helpdesk ticket").await;
    let hticket_id = hticket["data"]["id"].as_i64().unwrap();
    let hreply = ok(app(), authed("POST", &format!("/api/v1/helpdesk-tickets/{hticket_id}/replies"), &token, Some(json!({"message": "Sent copy", "is_internal": false}))), "helpdesk reply").await;
    let hreply_id = hreply["data"]["id"].as_i64().unwrap();
    ok(app(), authed("DELETE", &format!("/api/v1/helpdesk-replies/{hreply_id}"), &token, None), "delete reply").await;

    // Email templates.
    let et = ok(app(), authed("POST", "/api/v1/email-templates", &token, Some(json!({"name": "Welcome Email", "from": "noreply@example.test", "module_name": "Core"}))), "email template").await;
    let et_id = et["data"]["id"].as_i64().unwrap();
    let et_lang = ok(app(), authed("PUT", &format!("/api/v1/email-templates/{et_id}/language/en"), &token, Some(json!({"subject": "Welcome", "content": "<p>Hello</p>"}))), "email template lang").await;
    assert_eq!(et_lang["data"]["subject"], "Welcome");
    let et_lang_get = ok(app(), authed("GET", &format!("/api/v1/email-templates/{et_id}/language/en"), &token, None), "email template lang get").await;
    assert_eq!(et_lang_get["data"]["content"], "<p>Hello</p>");

    ok(app(), authed("PUT", &format!("/api/v1/email-templates/{et_id}/update-meta"), &token, Some(json!({"from": "hello@example.test"}))), "email template update meta").await;
    let et_meta_get = ok(app(), authed("GET", &format!("/api/v1/email-templates/{et_id}"), &token, None), "email template show").await;
    assert_eq!(et_meta_get["data"]["from"], "hello@example.test");
    let et_edit = ok(app(), authed("GET", &format!("/api/v1/email-templates/{et_id}/edit?lang=fr"), &token, None), "email template edit").await;
    assert_eq!(et_edit["data"]["current_lang"]["lang"], "fr");

    // Notification templates.
    let nt = ok(app(), authed("PUT", "/api/v1/notification-templates/1", &token, Some(json!({"lang": "en", "module": "Core", "content": "Alert"}))), "notification template put").await;
    assert_eq!(nt["data"]["content"], "Alert");
    let nt_fr = ok(app(), authed("PUT", "/api/v1/notification-templates/1", &token, Some(json!({"lang": "fr", "content": "Alerte"}))), "notification template fr").await;
    assert_eq!(nt_fr["data"]["content"], "Alerte");
    let nt_edit = ok(app(), authed("GET", "/api/v1/notification-templates/1/edit?lang=fr", &token, None), "notification template edit").await;
    assert_eq!(nt_edit["data"]["current_lang"]["content"], "Alerte");
    ok(app(), authed("GET", "/api/v1/notification-templates", &token, None), "notification templates list").await;

    // Media.
    let mdir = ok(app(), authed("POST", "/api/v1/media/directories", &token, Some(json!({"name": "Documents", "slug": "documents"}))), "media directory").await;
    let mdir_id = mdir["data"]["id"].as_i64().unwrap();
    let media = ok(app(), authed("POST", "/api/v1/media/batch", &token, Some(json!({"files": [{"name": "logo.png", "file_name": "logo.png", "mime_type": "image/png", "size": 1234, "directory_id": mdir_id}]}))), "media batch").await;
    let media_id = media["data"][0]["id"].as_i64().unwrap();
    let media_list = ok(app(), authed("GET", "/api/v1/media", &token, None), "media list").await;
    assert_eq!(media_list["data"].as_array().unwrap().len(), 1);
    let dl = ok(app(), authed("GET", &format!("/api/v1/media/{media_id}/download"), &token, None), "media download").await;
    assert_eq!(dl["data"]["file_name"], "logo.png");
    let moved = ok(app(), authed("PATCH", &format!("/api/v1/media/{media_id}/directory"), &token, Some(json!({"directory_id": null}))), "media move").await;
    assert!(moved["data"]["directory_id"].is_null());
    ok(app(), authed("DELETE", &format!("/api/v1/media/{media_id}"), &token, None), "media delete").await;

    // Messenger.
    let msg = ok(app(), authed("POST", "/api/v1/messenger/send", &token, Some(json!({"to_id": user_id, "body": "Hello Jane"}))), "send message").await;
    let msg_id = msg["data"]["id"].as_i64().unwrap();
    let msgs = ok(app(), authed("GET", &format!("/api/v1/messenger/messages/{user_id}"), &token, None), "messages").await;
    assert_eq!(msgs["data"].as_array().unwrap().len(), 1);
    let edited = ok(app(), authed("PUT", &format!("/api/v1/messenger/messages/{msg_id}/edit"), &token, Some(json!({"body": "Hello Jane!"}))), "edit message").await;
    assert_eq!(edited["data"]["body"], "Hello Jane!");
    let fav = ok(app(), authed("POST", "/api/v1/messenger/toggle-favorite", &token, Some(json!({"message_id": msg_id}))), "favorite").await;
    assert_eq!(fav["data"]["active"], true);
    let favs = ok(app(), authed("GET", "/api/v1/messenger/favorites", &token, None), "favorites").await;
    assert_eq!(favs["data"].as_array().unwrap().len(), 1);
    let pin = ok(app(), authed("POST", "/api/v1/messenger/toggle-pin", &token, Some(json!({"message_id": msg_id}))), "pin").await;
    assert_eq!(pin["data"]["active"], true);
    let pinned = ok(app(), authed("GET", "/api/v1/messenger/pinned", &token, None), "pinned").await;
    assert_eq!(pinned["data"].as_array().unwrap().len(), 1);
    ok(app(), authed("DELETE", &format!("/api/v1/messenger/messages/{msg_id}"), &token, None), "delete message").await;
    ok(app(), authed("GET", "/api/v1/messenger", &token, None), "messenger index").await;

    // Translations + languages + dashboard.
    let translations = ok(app(), Request::builder().method("GET").uri("/api/v1/translations/en").body(Body::empty()).unwrap(), "translations").await;
    assert!(translations["data"].is_object());
    let langs = ok(app(), authed("GET", "/api/v1/languages/manage", &token, None), "languages").await;
    assert!(langs["data"].is_array());
    let created_lang = ok(app(), authed("POST", "/api/v1/languages/create", &token, Some(json!({"code": "fr", "name": "French", "countryCode": "FR"}))), "create language").await;
    assert_eq!(created_lang["data"]["language"]["code"], "fr");
    let (dup_status, _) = send(app(), authed("POST", "/api/v1/languages/create", &token, Some(json!({"code": "fr", "name": "French", "countryCode": "FR"})))).await;
    assert_eq!(dup_status, StatusCode::UNPROCESSABLE_ENTITY);
    let updated_tr = ok(app(), authed("POST", "/api/v1/languages/fr/update", &token, Some(json!({"translations": {"Hello": "Bonjour"}}))), "update translations").await;
    assert_eq!(updated_tr["data"]["translations"]["Hello"], "Bonjour");
    let public_fr = ok(app(), Request::builder().method("GET").uri("/api/v1/translations/fr").body(Body::empty()).unwrap(), "public fr translations").await;
    assert_eq!(public_fr["data"]["Hello"], "Bonjour");
    sqlx::query("INSERT INTO add_ons (module, name, monthly_price, yearly_price, is_enable, for_admin, package_name, priority, created_at, updated_at) VALUES ('Stripe', 'Stripe', 0, 0, true, false, 'Stripe', 0, now(), now())")
        .execute(&db.pool).await.unwrap();
    let pkg_upd = ok(app(), authed("POST", "/api/v1/languages/fr/package/Stripe/update", &token, Some(json!({"translations": {"Pay": "Payer"}}))), "package translation update").await;
    assert_eq!(pkg_upd["data"]["translations"]["Pay"], "Payer");
    let pkg_get = ok(app(), authed("GET", "/api/v1/languages/fr/package/Stripe", &token, None), "package translation get").await;
    assert_eq!(pkg_get["data"]["translations"]["data"]["Pay"], "Payer");
    let public_fr_pkg = ok(app(), Request::builder().method("GET").uri("/api/v1/translations/fr").body(Body::empty()).unwrap(), "public package translations").await;
    assert_eq!(public_fr_pkg["data"]["Pay"], "Payer");
    let toggled = ok(app(), authed("PATCH", "/api/v1/languages/fr/toggle", &token, None), "toggle language").await;
    assert_eq!(toggled["data"]["enabled"], false);
    let changed = ok(app(), authed("POST", "/api/v1/languages/change", &token, Some(json!({"lang": "fr"}))), "change language").await;
    assert_eq!(changed["data"]["layout_direction"], "ltr");
    let deleted_lang = ok(app(), authed("DELETE", "/api/v1/languages/fr", &token, None), "delete language").await;
    assert_eq!(deleted_lang["data"]["success"], true);
    let langs_after = ok(app(), authed("GET", "/api/v1/languages/manage", &token, None), "languages after delete").await;
    assert!(!langs_after["data"].as_array().unwrap().iter().any(|l| l["code"] == "fr"));
    let (en_delete_status, _) = send(app(), authed("DELETE", "/api/v1/languages/en", &token, None)).await;
    assert_eq!(en_delete_status, StatusCode::UNPROCESSABLE_ENTITY);
    let dash = ok(app(), authed("GET", "/api/v1/dashboard?revenue_year=2026&ticket_year=2026", &token, None), "dashboard").await;
    assert!(dash["data"]["users"].as_i64().unwrap() >= 2);
    assert_eq!(dash["data"]["chart_data"].as_array().unwrap().len(), 12);
    assert!(dash["data"]["stats"]["total_plans"].as_i64().unwrap() >= 0);

    db.cleanup().await;
}
