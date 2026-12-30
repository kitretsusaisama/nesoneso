mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "edit-stripe-settings", "edit-razorpay-settings", "manage-midtrans-settings",
    "edit-paypal-settings", "edit-paystack-settings", "edit-flutterwave-settings",
    "edit-mollie-settings", "edit-aamarpay-settings",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar("INSERT INTO users (name, email, password, \"type\") VALUES ('Payment Admin', $1, $2, 'company') RETURNING id")
        .bind(email).bind(hash).fetch_one(pool).await.unwrap();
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

async fn create_plan(db: &common::TestDatabase, admin_id: i64, name: &str, monthly: f64, yearly: f64, modules: Value) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO plans (name, description, number_of_users, status, free_plan, modules, package_price_yearly, package_price_monthly, storage_limit, trial, trial_days, created_by, created_at, updated_at) \
         VALUES ($1, 'plan', 5, true, $2, $3::jsonb, $4, $5, 10, false, 0, $6, now(), now()) RETURNING id",
    )
    .bind(name)
    .bind(monthly <= 0.0 && yearly <= 0.0)
    .bind(modules.to_string())
    .bind(yearly)
    .bind(monthly)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn payments_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "payments-admin@example.test", "payments-admin", PERMISSIONS).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "payments-admin@example.test").await;
    let app = || app.clone();

    let plan_id = create_plan(&db, admin_id, "Pro Monthly", 100.0, 1000.0, json!(["HRM"])).await;
    let free_plan_id = create_plan(&db, admin_id, "Free Plan", 0.0, 0.0, json!([])).await;
    sqlx::query(
        "INSERT INTO coupons (name, description, code, discount, \"type\", minimum_spend, maximum_spend, limit_per_user, status, created_by, created_at, updated_at) \
         VALUES ('Save 10%', 'test', 'SAVE10', 10, 'percentage', 0, 0, 1, true, $1, now(), now())",
    )
    .bind(admin_id)
    .execute(&db.pool)
    .await
    .unwrap();

    let gateways = ok(app(), authed("GET", "/api/v1/payments/gateways", &token, None), "gateway list").await;
    assert_eq!(gateways["data"].as_array().unwrap().len(), 28);
    assert!(gateways["data"].as_array().unwrap().iter().any(|g| g["slug"] == "stripe"));

    // Settings validation and save.
    let (bad_status, bad) = send(app(), authed("POST", "/api/v1/payments/gateways/stripe/settings", &token, Some(json!({
        "settings": {"stripe_enabled": "maybe", "stripe_key": "mock_key", "stripe_secret": "mock_secret"}
    })))).await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY, "invalid enabled: {bad}");
    let (missing_status, missing) = send(app(), authed("POST", "/api/v1/payments/gateways/stripe/settings", &token, Some(json!({
        "settings": {"stripe_enabled": "on", "stripe_key": "mock_key"}
    })))).await;
    assert_eq!(missing_status, StatusCode::UNPROCESSABLE_ENTITY, "missing secret: {missing}");
    let saved = ok(app(), authed("POST", "/api/v1/payments/gateways/stripe/settings", &token, Some(json!({
        "settings": {"stripe_enabled": "on", "stripe_key": "mock_key", "stripe_secret": "mock_secret"}
    }))), "save stripe settings").await;
    assert_eq!(saved["data"]["stripe_enabled"], "on");
    let got = ok(app(), authed("GET", "/api/v1/payments/gateways/stripe/settings", &token, None), "get stripe settings").await;
    assert_eq!(got["data"]["stripe_key"], "mock_key");

    // Paid plan via mock Stripe with coupon.
    let initiated = ok(app(), authed("POST", "/api/v1/payments/gateways/stripe/plan/company/payment", &token, Some(json!({
        "plan_id": plan_id, "time_period": "Month", "coupon_code": "SAVE10", "user_module_input": "CRM"
    }))), "stripe initiate").await;
    let order_id = initiated["data"]["order_id"].as_str().unwrap().to_string();
    let reference = initiated["data"]["reference"].as_str().unwrap().to_string();
    assert!(reference.starts_with("MOCK-STRIPE-"));
    assert!(initiated["data"]["payment_url"].as_str().unwrap().contains("mock.payments.local/stripe"));
    assert_eq!(initiated["data"]["amount"], 90.0);
    assert_eq!(initiated["data"]["discount_amount"], 10.0);
    assert_eq!(initiated["data"]["order"]["payment_status"], "pending");
    assert_eq!(initiated["data"]["order"]["price"], 90.0);

    let status_uri = format!(
        "/api/v1/payments/gateways/stripe/plan/company/status?order_id={order_id}&plan_id={plan_id}&user_id={admin_id}&time_period=Month&user_module_input=CRM&coupon_code=SAVE10&return_type=success"
    );
    let paid = ok(app(), authed("GET", &status_uri, &token, None), "stripe status").await;
    assert_eq!(paid["data"]["payment_status"], "succeeded");
    assert_eq!(paid["data"]["plan_assigned"], true);
    assert_eq!(paid["data"]["order"]["payment_status"], "succeeded");
    assert!(paid["data"]["order"]["receipt"].as_str().unwrap().starts_with("mock://"));
    assert_eq!(paid["data"]["active_plan"], plan_id);
    let active_modules: Vec<String> = sqlx::query_scalar("SELECT module FROM user_active_modules WHERE user_id = $1 ORDER BY module")
        .bind(admin_id).fetch_all(&db.pool).await.unwrap();
    assert_eq!(active_modules, vec!["CRM".to_string(), "HRM".to_string()]);
    let coupon_uses: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_coupons WHERE user_id = $1 AND order_id = $2")
        .bind(admin_id).bind(&order_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(coupon_uses, 1);
    // Idempotent replay.
    let replay = ok(app(), authed("GET", &status_uri, &token, None), "stripe status replay").await;
    assert_eq!(replay["data"]["already_processed"], true);
    let coupon_uses: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_coupons WHERE user_id = $1 AND order_id = $2")
        .bind(admin_id).bind(&order_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(coupon_uses, 1);

    // Module add-on prices come from the add_ons table.
    sqlx::query(
        "INSERT INTO add_ons (module, name, monthly_price, yearly_price, is_enable, for_admin, package_name, priority, created_at, updated_at) \
         VALUES ('Recruitment', 'Recruitment', 15, 100, true, false, 'Recruitment', 0, now(), now())",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    let initiated_module = ok(app(), authed("POST", "/api/v1/payments/gateways/stripe/plan/company/payment", &token, Some(json!({
        "plan_id": plan_id, "time_period": "Month", "user_module_input": "Recruitment"
    }))), "stripe module add-on initiate").await;
    assert_eq!(initiated_module["data"]["amount"], 115.0);
    assert_eq!(initiated_module["data"]["order"]["price"], 115.0);

    // Failed payment flow via mock Razorpay.
    ok(app(), authed("POST", "/api/v1/payments/gateways/razorpay/settings", &token, Some(json!({
        "settings": {"razorpay_enabled": "on", "razorpay_public_key": "mock_pub", "razorpay_secret_key": "mock_sec"}
    }))), "save razorpay settings").await;
    let initiated2 = ok(app(), authed("POST", "/api/v1/payments/gateways/razorpay/plan/company/payment", &token, Some(json!({
        "plan_id": plan_id, "duration": "Year"
    }))), "razorpay initiate").await;
    let order2 = initiated2["data"]["order_id"].as_str().unwrap();
    assert_eq!(initiated2["data"]["amount"], 1000.0);
    let failed = ok(app(), authed("GET", &format!(
        "/api/v1/payments/gateways/razorpay/plan/company/status?order_id={order2}&plan_id={plan_id}&user_id={admin_id}&time_period=Year&return_type=cancel"
    ), &token, None), "razorpay failure").await;
    assert_eq!(failed["data"]["payment_status"], "failed");
    assert_eq!(failed["data"]["order"]["payment_status"], "failed");
    assert_eq!(failed["data"]["plan_assigned"], false);

    // Free plan activates immediately with no order.
    ok(app(), authed("POST", "/api/v1/payments/gateways/midtrans/settings", &token, Some(json!({
        "settings": {"midtrans_enabled": "on", "midtrans_secret_key": "mock_mid", "midtrans_mode": "sandbox"}
    }))), "save midtrans settings").await;
    let free = ok(app(), authed("POST", "/api/v1/payments/gateways/midtrans/plan/company/payment", &token, Some(json!({
        "plan_id": free_plan_id, "time_period": "Month"
    }))), "free plan").await;
    assert_eq!(free["data"]["free"], true);
    assert_eq!(free["data"]["payment_status"], "succeeded");
    assert_eq!(free["data"]["order"], Value::Null);
    assert_eq!(free["data"]["plan_assigned"], true);
    let user_plan: i64 = sqlx::query_scalar("SELECT active_plan::bigint FROM users WHERE id = $1").bind(admin_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(user_plan, free_plan_id);

    // Disabled gateway checkout is rejected.
    let (disabled_status, disabled) = send(app(), authed("POST", "/api/v1/payments/gateways/paypal/plan/company/payment", &token, Some(json!({
        "plan_id": plan_id, "time_period": "Month"
    })))).await;
    assert_eq!(disabled_status, StatusCode::UNPROCESSABLE_ENTITY, "disabled gateway: {disabled}");

    let audit: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM erp_audit_log WHERE action IN ('payments.settings.updated','payments.checkout.initiated','payments.checkout.succeeded')")
        .fetch_one(&db.pool).await.unwrap();
    assert!(audit >= 3);

    db.cleanup().await;
}
