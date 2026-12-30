mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "edit-ai-assistant-settings", "edit-slack-settings", "edit-telegram-settings", "edit-twilio-settings", "manage-calendar", "edit-google-calendar-settings", "manage-events", "create-events", "edit-events", "manage-event-types", "create-event-types", "edit-event-types", "delete-event-types", "manage-event-status"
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
async fn integrations_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let _admin_id = seed_user(&db.pool, "int-admin@example.test", "int-admin", PERMISSIONS).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "int-admin@example.test").await;
    let app = || app.clone();

    // AIAssistant
    let ai_initial = ok(app(), authed("GET", "/api/v1/ai-assistant/settings", &token, None), "ai settings get").await;
    assert!(ai_initial["data"]["providers"]["openai"]["models"].is_array());
    let ai_saved = ok(app(), authed("POST", "/api/v1/ai-assistant/settings", &token, Some(json!({"settings": {"ai_provider": "openai", "ai_model": "gpt-4", "ai_api_key": "mock-test-key"}}))), "ai settings store").await;
    assert_eq!(ai_saved["data"]["ai_provider"], "openai");
    let gen = ok(app(), authed("POST", "/api/v1/ai-assistant/generate", &token, Some(json!({
        "fieldType": "text", "settings": {"resultCount": 2, "maxLength": 100, "creativity": "medium"}, "context": {"topic": "ERP"}
    }))), "ai generate").await;
    assert_eq!(gen["data"]["success"], true);
    assert_eq!(gen["data"]["results"].as_array().unwrap().len(), 2);

    // GoogleCaptcha
    let cap = ok(app(), authed("POST", "/api/v1/google-captcha/settings/update", &token, Some(json!({"settings": {
        "recaptcha_version": "v3", "recaptcha_enabled": "on",
        "recaptcha_site_key": "site-key", "recaptcha_secret_key": "secret-key"
    }}))), "captcha update").await;
    assert_eq!(cap["data"]["recaptcha_version"], "v3");

    // Slack / Telegram / Twilio
    let slack = ok(app(), authed("POST", "/api/v1/slack/settings/store", &token, Some(json!({"settings": {"slack_webhook_url": "https://hooks.slack.com/test", "slack_notification_is": "on"}}))), "slack store").await;
    assert_eq!(slack["data"]["slack_webhook_url"], "https://hooks.slack.com/test");
    let slack_get = ok(app(), authed("GET", "/api/v1/slack/settings", &token, None), "slack get").await;
    assert!(slack_get["data"]["slackNotifications"].is_array());
    let tg = ok(app(), authed("POST", "/api/v1/telegram/settings/store", &token, Some(json!({"settings": {"telegram_bot_token": "bot-token", "telegram_chat_id": "12345", "telegram_notification_is": "on"}}))), "telegram store").await;
    assert_eq!(tg["data"]["telegram_chat_id"], "12345");
    ok(app(), authed("GET", "/api/v1/telegram/settings", &token, None), "telegram get").await;
    let tw = ok(app(), authed("POST", "/api/v1/twilio/settings/store", &token, Some(json!({"settings": {"twilio_sid": "AC123", "twilio_token": "tok", "twilio_from": "+15550001111", "twilio_notification_is": "on"}}))), "twilio store").await;
    assert_eq!(tw["data"]["twilio_sid"], "AC123");
    ok(app(), authed("GET", "/api/v1/twilio/settings", &token, None), "twilio get").await;

    // Calendar view with an approved HRM event.
    let et = ok(app(), authed("POST", "/api/v1/hrm/event-types", &token, Some(json!({"event_type": "Conference"}))), "event type").await;
    let et_id = et["data"]["id"].as_i64().unwrap();
    let ev = ok(app(), authed("POST", "/api/v1/hrm/events", &token, Some(json!({"title": "Annual Summit", "event_type_id": et_id, "start_date": "2027-02-01", "end_date": "2027-02-02", "location": "Hall", "description": "Summit"}))), "event").await;
    let ev_id = ev["data"]["id"].as_i64().unwrap();
    ok(app(), authed("PUT", &format!("/api/v1/hrm/events/{ev_id}/status-update"), &token, Some(json!({"status": "approved"}))), "event approve").await;
    let view = ok(app(), authed("GET", "/api/v1/calendar-view?module_filter=event", &token, None), "calendar view").await;
    assert_eq!(view["data"]["events"].as_array().unwrap().len(), 1);
    assert_eq!(view["data"]["events"][0]["title"], "Annual Summit");
    let cs0 = ok(app(), authed("GET", "/api/v1/calendar/settings", &token, None), "calendar settings get").await;
    assert_eq!(cs0["data"]["hasTokens"], false);
    ok(app(), authed("POST", "/api/v1/calendar/settings/store", &token, Some(json!({"settings": {
        "google_calendar_id": "cal123", "google_calendar_enable": "on",
        "google_calendar_token": "tok", "google_calendar_refresh_token": "ref"
    }}))), "calendar settings store").await;
    let cs1 = ok(app(), authed("GET", "/api/v1/calendar/settings", &token, None), "calendar settings get 2").await;
    assert_eq!(cs1["data"]["hasTokens"], true);

    db.cleanup().await;
}
