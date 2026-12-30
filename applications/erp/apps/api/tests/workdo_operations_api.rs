mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    // Quotation
    "manage-quotations", "manage-any-quotations", "view-quotations", "create-quotations",
    "edit-quotations", "delete-quotations", "sent-quotations", "approve-quotations",
    "reject-quotations", "convert-to-invoice-quotations", "create-quotations-revision",
    "duplicate-quotations", "print-quotations",
    // Pos
    "manage-pos-dashboard", "create-pos", "manage-pos-orders", "view-pos-orders",
    "manage-pos-barcodes", "manage-pos-reports", "view-pos-reports", "manage-pos",
    // Goal
    "manage-goal", "manage-categories", "manage-any-categories", "create-categories",
    "edit-categories", "delete-categories", "manage-goals", "manage-any-goals", "view-goals",
    "create-goals", "edit-goals", "delete-goals", "active-goals", "manage-goal-milestones",
    "manage-any-goal-milestones", "create-goal-milestones", "edit-goal-milestones",
    "delete-goal-milestones", "manage-goal-contributions", "manage-any-goal-contributions",
    "create-goal-contributions", "edit-goal-contributions", "delete-goal-contributions",
    "manage-goal-tracking", "manage-any-goal-tracking", "view-goal-tracking",
    "create-goal-tracking", "edit-goal-tracking", "delete-goal-tracking",
    // Performance
    "manage-performance", "manage-performance-indicator-categories",
    "manage-any-performance-indicator-categories", "create-performance-indicator-categories",
    "edit-performance-indicator-categories", "delete-performance-indicator-categories",
    "manage-performance-indicators", "manage-any-performance-indicators",
    "view-performance-indicators", "create-performance-indicators",
    "edit-performance-indicators", "delete-performance-indicators",
    "manage-goal-types", "manage-any-goal-types", "create-goal-types", "edit-goal-types",
    "delete-goal-types", "manage-employee-goals", "manage-any-employee-goals",
    "view-employee-goals", "create-employee-goals", "edit-employee-goals",
    "delete-employee-goals", "manage-review-cycles", "manage-any-review-cycles",
    "view-review-cycles", "create-review-cycles", "edit-review-cycles", "delete-review-cycles",
    "manage-employee-reviews", "manage-any-employee-reviews", "view-employee-reviews",
    "create-employee-reviews", "edit-employee-reviews", "delete-employee-reviews",
    "conduct-employee-reviews",
    // Training
    "manage-training", "manage-training-types", "manage-any-training-types",
    "create-training-types", "edit-training-types", "delete-training-types",
    "manage-trainers", "manage-any-trainers", "create-trainers", "edit-trainers",
    "delete-trainers", "manage-trainings", "manage-any-trainings", "create-trainings",
    "edit-trainings", "delete-trainings", "manage-training-tasks",
    "manage-any-training-tasks", "create-training-tasks", "edit-training-tasks",
    "delete-training-tasks", "manage-training-feedbacks", "manage-any-training-feedbacks",
    "create-training-feedbacks",
    // Timesheet
    "manage-timesheet", "manage-any-timesheet", "create-timesheet", "edit-timesheet",
    "delete-timesheet",
    // Zoom
    "manage-zoom-meeting-settings", "edit-zoom-meeting-settings", "manage-zoom-meetings",
    "manage-any-zoom-meetings", "view-zoom-meetings", "create-zoom-meetings",
    "edit-zoom-meetings", "delete-zoom-meetings", "update-zoom-meeting-status",
    // Webhook
    "manage-webhooks", "create-webhooks", "edit-webhooks", "delete-webhooks",
    // Budget
    "manage-budget-periods", "manage-any-budget-periods", "create-budget-periods",
    "edit-budget-periods", "delete-budget-periods", "approve-budget-periods",
    "active-budget-periods", "close-budget-periods", "manage-budgets",
    "manage-any-budgets", "create-budgets", "edit-budgets", "delete-budgets",
    "approve-budgets", "active-budgets", "close-budgets", "manage-budget-allocations",
    "manage-any-budget-allocations", "create-budget-allocations", "edit-budget-allocations",
    "delete-budget-allocations", "manage-budget-monitoring", "create-budget-monitoring",
    // Contract
    "manage-contracts", "manage-any-contracts", "view-contracts", "create-contracts",
    "edit-contracts", "delete-contracts", "duplicate-contracts", "preview-contracts",
    "signatures-contracts", "manage-contract-types", "manage-any-contract-types",
    "create-contract-types", "edit-contract-types", "delete-contract-types",
    "manage-any-contract-attachments", "create-contract-attachments",
    "delete-contract-attachments", "manage-any-contract-comments",
    "create-contract-comments", "edit-contract-comments", "delete-contract-comments",
    "manage-any-contract-notes", "create-contract-notes", "edit-contract-notes",
    "delete-contract-notes", "manage-any-contract-renewals", "create-contract-renewals",
    "edit-contract-renewals", "delete-contract-renewals", "manage-contract-settings",
    // Form builder
    "manage-formbuilder", "manage-any-formbuilder-form", "create-formbuilder-form",
    "edit-formbuilder-form", "delete-formbuilder-form", "edit-formbuilder-form-fields",
    "delete-formbuilder-form-fields", "view-formbuilder-responses",
    "delete-formbuilder-responses", "manage-formbuilder-conversions",
    "edit-formbuilder-conversions",
    // Double entry
    "manage-double-entry", "manage-balance-sheets", "view-balance-sheets",
    "create-balance-sheets", "finalize-balance-sheets", "delete-balance-sheets",
    "print-balance-sheets", "year-end-close", "create-balance-sheet-notes",
    "delete-balance-sheet-notes", "create-balance-sheet-comparisons",
    "view-balance-sheet-comparisons", "manage-ledger-summary", "print-ledger-summary",
    "manage-profit-loss", "manage-trial-balance", "manage-double-entry-reports",
    "view-general-ledger", "view-journal-entry", "view-account-balance",
    "view-cash-flow", "view-expense-report",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") VALUES ($1, $2, $3, 'company') RETURNING id",
    )
    .bind(email)
    .bind(email)
    .bind(hash)
    .fetch_one(pool)
    .await
    .unwrap();
    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) VALUES ($1, $1, 'web', true) RETURNING id",
    )
    .bind(role)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ($1, 'App\\Models\\User', $2)",
    )
    .bind(role_id)
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
    for perm in perms {
        let perm_id: i64 = sqlx::query_scalar(
            "INSERT INTO permissions (add_on, module, label, name, guard_name) \
             VALUES ('Test', 'test', $1, $1, 'web') \
             ON CONFLICT (name, guard_name) DO UPDATE SET label = EXCLUDED.label RETURNING id",
        )
        .bind(perm)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(perm_id)
        .bind(role_id)
        .execute(pool)
        .await
        .unwrap();
    }
    user_id
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn login(app: &Router, email: &str) -> String {
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"email": email, "password": "password123"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    body["data"]["token"].as_str().unwrap().to_string()
}

fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    builder
        .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
        .unwrap()
}

fn pub_req(method: &str, uri: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    builder
        .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
        .unwrap()
}

async fn ok(app: Router, req: Request<Body>, label: &str) -> Value {
    let (status, body) = send(app, req).await;
    assert_eq!(status, StatusCode::OK, "{label}: {body}");
    body
}

#[tokio::test]
async fn workdo_package_apis_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "ops-admin@example.test", "ops-admin", PERMISSIONS).await;
    seed_user(&db.pool, "ops-viewer@example.test", "ops-viewer", &[]).await;

    let customer_user: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\", created_by) \
         VALUES ('Ops Customer', 'ops-customer@example.test', 'x', 'client', $1) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let warehouse_id: i64 = sqlx::query_scalar(
        "INSERT INTO warehouses (name, address, city, zip_code, is_active, created_by, creator_id, created_at, updated_at) \
         VALUES ('Main Warehouse', '1 Main St', 'Metropolis', '10001', true, $1, $1, now(), now()) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let category_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_service_categories (name, color, created_by, creator_id, created_at, updated_at) \
         VALUES ('General', '#112233', $1, $1, now(), now()) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let tax_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_service_taxes (tax_name, rate, created_by, creator_id, created_at, updated_at) \
         VALUES ('VAT', 10, $1, $1, now(), now()) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let product_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_service_items (name, sku, tax_ids, category_id, sale_price, purchase_price, \
         unit, \"type\", is_active, created_by, creator_id, created_at, updated_at) \
         VALUES ('Widget', 'SKU-1', $1::jsonb, $2, 100, 60, '1', 'product', true, $3, $3, now(), now()) RETURNING id",
    )
    .bind(json!([tax_id]).to_string())
    .bind(category_id)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO warehouse_stocks (warehouse_id, product_id, quantity, created_at, updated_at) \
         VALUES ($1, $2, 10, now(), now())",
    )
    .bind(warehouse_id)
    .bind(product_id)
    .execute(&db.pool)
    .await
    .unwrap();

    // Account scaffolding for DoubleEntry.
    let acct_cat: i64 = sqlx::query_scalar(
        "INSERT INTO account_categories (name, code, \"type\", is_active, created_by, creator_id, created_at, updated_at) \
         VALUES ('Assets', '100', 'assets', true, $1, $1, now(), now()) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let acct_type: i64 = sqlx::query_scalar(
        "INSERT INTO account_types (category_id, name, code, normal_balance, is_active, is_system_type, \
         created_by, creator_id, created_at, updated_at) \
         VALUES ($1, 'Balance Sheet', 'BS', 'debit', true, false, $2, $2, now(), now()) RETURNING id",
    )
    .bind(acct_cat)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let mut chart_ids = std::collections::HashMap::new();
    for (code, name, normal) in [
        ("1000", "Cash", "debit"),
        ("2000", "Accounts Payable", "credit"),
        ("3200", "Retained Earnings", "credit"),
        ("4100", "Sales Revenue", "credit"),
        ("5510", "Office Expense", "debit"),
    ] {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO chart_of_accounts (account_code, account_name, account_type_id, level, \
             normal_balance, opening_balance, current_balance, is_active, is_system_account, \
             created_by, creator_id, created_at, updated_at) \
             VALUES ($1, $2, $3, 1, $4, 0, 0, true, false, $5, $5, now(), now()) RETURNING id",
        )
        .bind(code)
        .bind(name)
        .bind(acct_type)
        .bind(normal)
        .bind(admin_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        chart_ids.insert(code, id);
    }

    let role = common::create_rls_role(&db.pool).await;
    let state = ErpState::new(
        ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()),
    );
    let app = || erp_api::router(erp_api::ApiState::from_erp_state(state.clone()));
    let admin_token = login(&app(), "ops-admin@example.test").await;
    let viewer_token = login(&app(), "ops-viewer@example.test").await;

    // Permission check.
    let (status, _) = send(
        app(),
        authed("GET", "/api/v1/quotations", &viewer_token, None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // ---------------- Quotation ----------------
    let quote = ok(
        app(),
        authed(
            "POST",
            "/api/v1/quotations",
            &admin_token,
            Some(json!({
                "invoice_date": "2026-12-01",
                "due_date": "2026-12-15",
                "customer_id": customer_user,
                "warehouse_id": warehouse_id,
                "notes": "Test quote",
                "items": [{
                    "product_id": product_id,
                    "quantity": 2,
                    "unit_price": 100,
                    "discount_percentage": 10,
                    "tax_percentage": 10,
                    "taxes": [{"tax_name": "VAT", "tax_rate": 10}]
                }]
            })),
        ),
        "create quotation",
    )
    .await;
    let quote_id = quote["data"]["id"].as_i64().unwrap();
    assert_eq!(quote["data"]["status"], "draft");
    assert_eq!(quote["data"]["subtotal"], 200.0);
    assert_eq!(quote["data"]["discount_amount"], 20.0);
    assert_eq!(quote["data"]["tax_amount"], 18.0);
    assert_eq!(quote["data"]["total_amount"], 198.0);
    assert_eq!(quote["data"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        quote["data"]["items"][0]["taxes"].as_array().unwrap().len(),
        1
    );
    assert!(quote["data"]["quotation_number"]
        .as_str()
        .unwrap()
        .starts_with("QT-"));

    ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/quotations/{quote_id}/sent"),
            &admin_token,
            None,
        ),
        "send quotation",
    )
    .await;
    let approved = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/quotations/{quote_id}/approve"),
            &admin_token,
            None,
        ),
        "approve quotation",
    )
    .await;
    assert_eq!(approved["data"]["status"], "accepted");
    let converted = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/quotations/{quote_id}/convert-to-invoice"),
            &admin_token,
            None,
        ),
        "convert quotation",
    )
    .await;
    assert_eq!(converted["data"]["converted_to_invoice"], true);
    assert!(converted["data"]["invoice_id"].as_i64().is_some());
    let revision = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/quotations/{quote_id}/create-revision"),
            &admin_token,
            None,
        ),
        "quote revision",
    )
    .await;
    assert_eq!(revision["data"]["revision_number"], 2);
    assert_eq!(revision["data"]["status"], "draft");
    let duplicate = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/quotations/{quote_id}/duplicate"),
            &admin_token,
            None,
        ),
        "duplicate quote",
    )
    .await;
    assert_eq!(duplicate["data"]["revision_number"], 1);
    let qlist = ok(
        app(),
        authed("GET", "/api/v1/quotations?status=accepted", &admin_token, None),
        "list quotations",
    )
    .await;
    assert_eq!(qlist["data"].as_array().unwrap().len(), 1);
    let products = ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/sales-quotations/warehouse/products?warehouse_id={warehouse_id}"),
            &admin_token,
            None,
        ),
        "warehouse products",
    )
    .await;
    assert_eq!(products["data"].as_array().unwrap().len(), 1);

    // ---------------- Pos ----------------
    let pos_number = ok(
        app(),
        authed("GET", "/api/v1/pos/pos-number", &admin_token, None),
        "pos number",
    )
    .await;
    assert_eq!(pos_number["data"]["pos_number"], "#POS00001");
    let pos_products = ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/pos/products?warehouse_id={warehouse_id}"),
            &admin_token,
            None,
        ),
        "pos products",
    )
    .await;
    assert_eq!(pos_products["data"].as_array().unwrap().len(), 1);
    assert_eq!(pos_products["data"][0]["stock"], 10.0);
    let pos_sale = ok(
        app(),
        authed(
            "POST",
            "/api/v1/pos/store",
            &admin_token,
            Some(json!({
                "customer_id": customer_user,
                "warehouse_id": warehouse_id,
                "pos_date": "2026-12-02",
                "items": [{"id": product_id, "quantity": 2, "price": 50}],
                "discount": 5
            })),
        ),
        "pos store",
    )
    .await;
    let pos_id = pos_sale["data"]["id"].as_i64().unwrap();
    assert_eq!(pos_sale["data"]["sale_number"], "#POS00001");
    assert_eq!(pos_sale["data"]["payment"]["amount"], 110.0);
    assert_eq!(pos_sale["data"]["payment"]["discount"], 5.0);
    assert_eq!(pos_sale["data"]["payment"]["discount_amount"], 105.0);
    ok(
        app(),
        authed("GET", &format!("/api/v1/pos/orders/{pos_id}"), &admin_token, None),
        "pos show",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/pos/orders", &admin_token, None),
        "pos list",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/pos/dashboard", &admin_token, None),
        "pos dashboard",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/pos/reports/sales", &admin_token, None),
        "pos report sales",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/pos/reports/products", &admin_token, None),
        "pos report products",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/pos/reports/customers", &admin_token, None),
        "pos report customers",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/pos/barcode", &admin_token, None),
        "pos barcode",
    )
    .await;
    let stock_after: f64 = sqlx::query_scalar(
        "SELECT quantity::float8 FROM warehouse_stocks WHERE warehouse_id = $1 AND product_id = $2",
    )
    .bind(warehouse_id)
    .bind(product_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!((stock_after - 8.0).abs() < 0.001);

    // ---------------- Goal ----------------
    let goal_cat = ok(
        app(),
        authed(
            "POST",
            "/api/v1/goal/categories",
            &admin_token,
            Some(json!({"category_name": "Savings", "category_code": "SAV", "is_active": true})),
        ),
        "goal category",
    )
    .await;
    let goal_cat_id = goal_cat["data"]["id"].as_i64().unwrap();
    let goal = ok(
        app(),
        authed(
            "POST",
            "/api/v1/goal/goals",
            &admin_token,
            Some(json!({
                "goal_name": "Emergency Fund",
                "category_id": goal_cat_id,
                "goal_type": "savings",
                "target_amount": 1000,
                "start_date": "2026-01-01",
                "target_date": "2026-12-31",
                "priority": "high",
                "status": "draft"
            })),
        ),
        "goal create",
    )
    .await;
    let goal_id = goal["data"]["id"].as_i64().unwrap();
    let active_goal = ok(
        app(),
        authed("POST", &format!("/api/v1/goal/goals/{goal_id}/active"), &admin_token, None),
        "goal active",
    )
    .await;
    assert_eq!(active_goal["data"]["status"], "active");
    let milestone = ok(
        app(),
        authed(
            "POST",
            "/api/v1/goal/milestones",
            &admin_token,
            Some(json!({
                "goal_id": goal_id,
                "milestone_name": "Halfway",
                "target_amount": 500,
                "target_date": "2026-06-30",
                "status": "pending"
            })),
        ),
        "goal milestone",
    )
    .await;
    assert_eq!(milestone["data"]["goal_id"], goal_id);
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/goal/contributions",
            &admin_token,
            Some(json!({
                "goal_id": goal_id,
                "contribution_date": "2026-12-03",
                "contribution_amount": 100,
                "contribution_type": "manual"
            })),
        ),
        "goal contribution",
    )
    .await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/goal/tracking",
            &admin_token,
            Some(json!({
                "goal_id": goal_id,
                "tracking_date": "2026-12-03",
                "previous_amount": 0,
                "contribution_amount": 100,
                "current_amount": 100,
                "progress_percentage": 10,
                "days_remaining": 28,
                "on_track_status": "on_track"
            })),
        ),
        "goal tracking",
    )
    .await;

    // ---------------- Performance ----------------
    let pi_cat = ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/indicator-categories",
            &admin_token,
            Some(json!({"name": "Delivery", "description": "Delivery metrics", "status": "active"})),
        ),
        "perf category",
    )
    .await;
    let pi_cat_id = pi_cat["data"]["id"].as_i64().unwrap();
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/indicators",
            &admin_token,
            Some(json!({
                "category_id": pi_cat_id,
                "name": "On-time rate",
                "measurement_unit": "%",
                "target_value": "95",
                "status": "active"
            })),
        ),
        "perf indicator",
    )
    .await;
    let gt = ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/goal-types",
            &admin_token,
            Some(json!({"name": "Quarterly", "status": "active"})),
        ),
        "perf goal type",
    )
    .await;
    let gt_id = gt["data"]["id"].as_i64().unwrap();
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/employee-goals",
            &admin_token,
            Some(json!({
                "employee_id": customer_user,
                "goal_type_id": gt_id,
                "title": "Ship features",
                "description": "Deliver Q4 roadmap",
                "start_date": "2026-10-01",
                "end_date": "2026-12-31",
                "target": "4 features",
                "progress": 50,
                "status": "in_progress"
            })),
        ),
        "perf employee goal",
    )
    .await;
    let rc = ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/review-cycles",
            &admin_token,
            Some(json!({"name": "2026 Annual", "frequency": "annual", "status": "active"})),
        ),
        "perf review cycle",
    )
    .await;
    let rc_id = rc["data"]["id"].as_i64().unwrap();
    let review = ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/employee-reviews",
            &admin_token,
            Some(json!({
                "user_id": customer_user,
                "reviewer_id": admin_id,
                "review_cycle_id": rc_id,
                "review_date": "2026-12-10",
                "status": "pending"
            })),
        ),
        "perf review",
    )
    .await;
    let review_id = review["data"]["id"].as_i64().unwrap();
    let conducted = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/performance/employee-reviews/{review_id}/conduct"),
            &admin_token,
            Some(json!({"pros": "Great work", "cons": "None", "rating": "5"})),
        ),
        "perf conduct",
    )
    .await;
    assert_eq!(conducted["data"]["status"], "completed");
    let performed = ok(
        app(),
        authed(
            "POST",
            "/api/v1/performance/employee-reviews",
            &admin_token,
            Some(json!({
                "user_id": customer_user,
                "reviewer_id": admin_id,
                "review_cycle_id": rc_id,
                "review_date": "2026-12-11",
                "status": "pending"
            })),
        ),
        "perf review 2",
    )
    .await;
    let performed_id = performed["data"]["id"].as_i64().unwrap();
    assert!(performed_id > 0);

    // ---------------- Training ----------------
    let ttype = ok(
        app(),
        authed(
            "POST",
            "/api/v1/training/training-types",
            &admin_token,
            Some(json!({"name": "Compliance"})),
        ),
        "training type",
    )
    .await;
    let ttype_id = ttype["data"]["id"].as_i64().unwrap();
    let trainer = ok(
        app(),
        authed(
            "POST",
            "/api/v1/training/trainers",
            &admin_token,
            Some(json!({"name": "Jane Trainer", "email": "jane@example.test", "contact": "555-0100", "experience": "5 years"})),
        ),
        "trainer",
    )
    .await;
    let trainer_id = trainer["data"]["id"].as_i64().unwrap();
    let training = ok(
        app(),
        authed(
            "POST",
            "/api/v1/training/trainings",
            &admin_token,
            Some(json!({
                "training_type_id": ttype_id,
                "trainer_id": trainer_id,
                "title": "Safety First",
                "start_date": "2026-12-10",
                "end_date": "2026-12-12",
                "status": "scheduled"
            })),
        ),
        "training",
    )
    .await;
    let training_id = training["data"]["id"].as_i64().unwrap();
    let task = ok(
        app(),
        authed(
            "POST",
            "/api/v1/training/tasks",
            &admin_token,
            Some(json!({"training_id": training_id, "title": "Read handbook", "status": "pending"})),
        ),
        "training task",
    )
    .await;
    let task_id = task["data"]["id"].as_i64().unwrap();
    let completed = ok(
        app(),
        authed(
            "PATCH",
            &format!("/api/v1/training/trainings/{training_id}/tasks/{task_id}/complete"),
            &admin_token,
            None,
        ),
        "training task complete",
    )
    .await;
    assert_eq!(completed["data"]["status"], "completed");
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/training/feedbacks",
            &admin_token,
            Some(json!({"training_task_id": task_id, "user_id": admin_id, "rating": 5, "comments": "Useful"})),
        ),
        "training feedback",
    )
    .await;

    // ---------------- Timesheet ----------------
    // Attendance hours are computed from the HRM attendance record and existing sheets.
    let mut att_tx = db.pool.begin().await.unwrap();
    let tenant_id: String = sqlx::query_scalar("SELECT tenant_id::text FROM erp_company_tenants WHERE company_id = $1")
        .bind(admin_id).fetch_one(&mut *att_tx).await.unwrap();
    sqlx::query("SELECT set_config('eghil.tenant_id', $1, true)")
        .bind(&tenant_id).execute(&mut *att_tx).await.unwrap();
    let shift_id: i64 = sqlx::query_scalar(
        "INSERT INTO shifts (shift_name, is_night_shift, created_by, created_at, updated_at) \
         VALUES ('Day', false, $1, now(), now()) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&mut *att_tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO attendances (employee_id, shift_id, date, clock_in, clock_out, total_hour, status, creator_id, created_by, created_at, updated_at) \
         VALUES ($1, $2, '2026-12-04', now(), now(), 7.5, 'present', $1, $1, now(), now())",
    )
    .bind(admin_id)
    .bind(shift_id)
    .execute(&mut *att_tx)
    .await
    .unwrap();
    att_tx.commit().await.unwrap();
    let sheet = ok(
        app(),
        authed(
            "POST",
            "/api/v1/timesheet",
            &admin_token,
            Some(json!({
                "user_id": admin_id,
                "date": "2026-12-04",
                "hours": 3,
                "minutes": 30,
                "type": "project",
                "notes": "Worked on ERP"
            })),
        ),
        "timesheet",
    )
    .await;
    assert_eq!(sheet["data"]["hours"], 3);
    ok(
        app(),
        authed("GET", "/api/v1/timesheet", &admin_token, None),
        "timesheet list",
    )
    .await;
    let remaining = ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/timesheet/attendance-hours?user_id={admin_id}&date=2026-12-04"),
            &admin_token,
            None,
        ),
        "timesheet attendance hours",
    )
    .await;
    assert_eq!(remaining["data"]["total_hours"], 7);
    assert_eq!(remaining["data"]["total_minutes"], 30);
    assert_eq!(remaining["data"]["remaining_hours"], 4);
    assert_eq!(remaining["data"]["remaining_minutes"], 0);

    // ---------------- ZoomMeeting ----------------
    let meeting = ok(
        app(),
        authed(
            "POST",
            "/api/v1/zoom-meetings",
            &admin_token,
            Some(json!({
                "title": "Kickoff",
                "start_time": "2026-12-30 10:00:00",
                "duration": 30,
                "status": "Scheduled"
            })),
        ),
        "zoom meeting",
    )
    .await;
    let meeting_id = meeting["data"]["id"].as_i64().unwrap();
    let updated = ok(
        app(),
        authed(
            "PATCH",
            &format!("/api/v1/zoom-meetings/{meeting_id}/status"),
            &admin_token,
            Some(json!({"status": "started"})),
        ),
        "zoom status",
    )
    .await;
    assert_eq!(updated["data"]["status"], "started");
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/zoom-meeting/settings",
            &admin_token,
            Some(json!({"settings": {"zoom_client_id": "abc"}})),
        ),
        "zoom settings",
    )
    .await;

    // ---------------- Webhook ----------------
    let module_id: i64 = sqlx::query_scalar(
        "INSERT INTO webhook_modules (module, submodule, \"type\", created_at, updated_at) \
         VALUES ('Account', 'invoice', 'company', now(), now()) RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    ok(
        app(),
        authed("GET", "/api/v1/webhook/modules", &admin_token, None),
        "webhook modules",
    )
    .await;
    let webhook = ok(
        app(),
        authed(
            "POST",
            "/api/v1/webhook/settings",
            &admin_token,
            Some(json!({"method": "POST", "action": module_id, "url": "https://example.test/hook"})),
        ),
        "webhook create",
    )
    .await;
    let webhook_id = webhook["data"]["id"].as_i64().unwrap();
    assert_eq!(webhook["data"]["is_active"], true);
    let toggled = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/webhook/settings/toggle/{webhook_id}"),
            &admin_token,
            None,
        ),
        "webhook toggle",
    )
    .await;
    assert_eq!(toggled["data"]["is_active"], false);
    let alias_hook = ok(
        app(),
        authed(
            "POST",
            "/api/v1/webhook/settings/store",
            &admin_token,
            Some(json!({"method": "GET", "action": module_id, "url": "https://example.test/alias"})),
        ),
        "webhook alias create",
    )
    .await;
    let alias_hook_id = alias_hook["data"]["id"].as_i64().unwrap();
    let alias_hook_updated = ok(
        app(),
        authed(
            "PUT",
            &format!("/api/v1/webhook/settings/update/{alias_hook_id}"),
            &admin_token,
            Some(json!({"method": "POST", "url": "https://example.test/alias2", "is_active": false})),
        ),
        "webhook alias update",
    )
    .await;
    assert_eq!(alias_hook_updated["data"]["url"], "https://example.test/alias2");
    assert_eq!(alias_hook_updated["data"]["is_active"], false);
    ok(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/webhook/settings/destroy/{alias_hook_id}"),
            &admin_token,
            None,
        ),
        "webhook alias delete",
    )
    .await;

    // ---------------- BudgetPlanner ----------------
    let period = ok(
        app(),
        authed(
            "POST",
            "/api/v1/budget-planner/budget-periods",
            &admin_token,
            Some(json!({"period_name": "FY2026", "financial_year": "2026", "start_date": "2026-01-01", "end_date": "2026-12-31"})),
        ),
        "budget period",
    )
    .await;
    let period_id = period["data"]["id"].as_i64().unwrap();
    ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/budget-planner/budget-periods/{period_id}/approve"),
            &admin_token,
            None,
        ),
        "approve period",
    )
    .await;
    let budget = ok(
        app(),
        authed(
            "POST",
            "/api/v1/budget-planner/budgets",
            &admin_token,
            Some(json!({
                "budget_name": "Ops Budget",
                "budget_type": "operational",
                "period_id": period_id,
                "total_budget_amount": 10000
            })),
        ),
        "budget",
    )
    .await;
    let budget_id = budget["data"]["id"].as_i64().unwrap();
    ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/budget-planner/budgets/{budget_id}/active"),
            &admin_token,
            None,
        ),
        "activate budget",
    )
    .await;
    let allocation = ok(
        app(),
        authed(
            "POST",
            "/api/v1/budget-planner/budget-allocations",
            &admin_token,
            Some(json!({"budget_id": budget_id, "account_id": chart_ids["5510"], "allocated_amount": 5000})),
        ),
        "budget allocation",
    )
    .await;
    assert_eq!(allocation["data"]["remaining_amount"], 5000.0);
    let budget_total: f64 = sqlx::query_scalar("SELECT total_budget_amount::float8 FROM budgets WHERE id = $1")
        .bind(budget_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(budget_total, 5000.0);
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/budget-planner/budget-monitoring",
            &admin_token,
            Some(json!({
                "budget_id": budget_id,
                "monitoring_date": "2026-12-05",
                "total_allocated": 5000,
                "total_spent": 1000,
                "total_remaining": 4000,
                "variance_amount": 4000,
                "variance_percentage": 80
            })),
        ),
        "budget monitoring",
    )
    .await;

    // ---------------- Contract ----------------
    let ctype = ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract-types",
            &admin_token,
            Some(json!({"name": "Service Agreement", "is_active": true})),
        ),
        "contract type",
    )
    .await;
    let ctype_id = ctype["data"]["id"].as_i64().unwrap();
    let contract = ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract",
            &admin_token,
            Some(json!({
                "subject": "Annual Support",
                "description": "Support contract",
                "type_id": ctype_id,
                "user_id": customer_user,
                "value": 12000,
                "start_date": "2026-01-01",
                "end_date": "2026-12-31",
                "status": "draft"
            })),
        ),
        "contract create",
    )
    .await;
    let contract_id = contract["data"]["id"].as_i64().unwrap();
    let status_update = ok(
        app(),
        authed(
            "PATCH",
            &format!("/api/v1/contract/{contract_id}/status"),
            &admin_token,
            Some(json!({"status": "active"})),
        ),
        "contract status",
    )
    .await;
    assert_eq!(status_update["data"]["status"], "active");
    ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/contract/{contract_id}/duplicate"),
            &admin_token,
            None,
        ),
        "contract duplicate",
    )
    .await;
    ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/contract/{contract_id}/preview"),
            &admin_token,
            None,
        ),
        "contract preview",
    )
    .await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract-attachments",
            &admin_token,
            Some(json!({"contract_id": contract_id, "file_name": "terms.pdf", "file_path": "/storage/terms.pdf", "uploaded_by": admin_id})),
        ),
        "contract attachment",
    )
    .await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract-comments",
            &admin_token,
            Some(json!({"contract_id": contract_id, "comment": "Looks good", "user_id": admin_id})),
        ),
        "contract comment",
    )
    .await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract-notes",
            &admin_token,
            Some(json!({"contract_id": contract_id, "note": "Signed copy pending", "user_id": admin_id})),
        ),
        "contract note",
    )
    .await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract-renewals",
            &admin_token,
            Some(json!({"contract_id": contract_id, "start_date": "2027-01-01", "end_date": "2027-12-31", "status": "pending"})),
        ),
        "contract renewal",
    )
    .await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract-signatures",
            &admin_token,
            Some(json!({
                "contract_id": contract_id,
                "user_id": admin_id,
                "signature_type": "typed",
                "signature_data": "Signed by customer",
                "signed_at": "2026-12-06 12:00:00"
            })),
        ),
        "contract signature",
    )
    .await;
    let nested_attachment = ok(app(), authed("POST", &format!("/api/v1/contract/{contract_id}/attachments"), &admin_token, Some(json!({"file_name": "nested.pdf", "file_path": "/storage/nested.pdf"}))), "nested contract attachment").await;
    let nested_attachment_id = nested_attachment["data"]["id"].as_i64().unwrap();
    let nested_comment = ok(app(), authed("POST", &format!("/api/v1/contract/{contract_id}/comments"), &admin_token, Some(json!({"comment": "Nested comment"}))), "nested contract comment").await;
    let nested_comment_id = nested_comment["data"]["id"].as_i64().unwrap();
    let nested_note = ok(app(), authed("POST", &format!("/api/v1/contract/{contract_id}/notes"), &admin_token, Some(json!({"note": "Nested note"}))), "nested contract note").await;
    let nested_note_id = nested_note["data"]["id"].as_i64().unwrap();
    let nested_renewal = ok(app(), authed("POST", &format!("/api/v1/contract/{contract_id}/renewals"), &admin_token, Some(json!({"start_date": "2028-01-01", "end_date": "2028-12-31", "value": 5000}))), "nested contract renewal").await;
    let nested_renewal_id = nested_renewal["data"]["id"].as_i64().unwrap();
    let nested_comment = ok(app(), authed("PUT", &format!("/api/v1/contract/comments/{nested_comment_id}"), &admin_token, Some(json!({"comment": "Nested comment edited"}))), "nested contract comment update").await;
    assert_eq!(nested_comment["data"]["comment"], "Nested comment edited");
    let nested_note = ok(app(), authed("PUT", &format!("/api/v1/contract/notes/{nested_note_id}"), &admin_token, Some(json!({"note": "Nested note edited"}))), "nested contract note update").await;
    assert_eq!(nested_note["data"]["note"], "Nested note edited");
    let nested_renewal = ok(app(), authed("PUT", &format!("/api/v1/contract/renewals/{nested_renewal_id}"), &admin_token, Some(json!({"start_date": "2028-02-01", "status": "approved"}))), "nested contract renewal update").await;
    assert_eq!(nested_renewal["data"]["status"], "approved");
    ok(app(), authed("DELETE", &format!("/api/v1/contract/attachments/{nested_attachment_id}"), &admin_token, None), "nested contract attachment delete").await;
    ok(app(), authed("DELETE", &format!("/api/v1/contract/comments/{nested_comment_id}"), &admin_token, None), "nested contract comment delete").await;
    ok(app(), authed("DELETE", &format!("/api/v1/contract/notes/{nested_note_id}"), &admin_token, None), "nested contract note delete").await;
    ok(app(), authed("DELETE", &format!("/api/v1/contract/renewals/{nested_renewal_id}"), &admin_token, None), "nested contract renewal delete").await;
    ok(
        app(),
        authed(
            "POST",
            "/api/v1/contract/settings",
            &admin_token,
            Some(json!({"settings": {"contract_prefix": "CT", "contract_template": "standard"}})),
        ),
        "contract settings",
    )
    .await;
    let contract_settings = ok(
        app(),
        authed("GET", "/api/v1/contract/settings", &admin_token, None),
        "contract settings get",
    )
    .await;
    assert_eq!(contract_settings["data"].as_array().unwrap().len(), 2);

    // ---------------- FormBuilder ----------------
    let form = ok(
        app(),
        authed(
            "POST",
            "/api/v1/form-builder/forms",
            &admin_token,
            Some(json!({
                "name": "Contact Us",
                "is_active": true,
                "default_layout": "single",
                "fields": [
                    {"label": "Name", "type": "text", "required": true, "order": 0},
                    {"label": "Email", "type": "email", "required": false, "order": 1}
                ]
            })),
        ),
        "form create",
    )
    .await;
    let form_id = form["data"]["id"].as_i64().unwrap();
    let form_code = form["data"]["code"].as_str().unwrap().to_string();
    assert_eq!(form["data"]["fields"].as_array().unwrap().len(), 2);
    let form_list = ok(
        app(),
        authed("GET", "/api/v1/form-builder/forms", &admin_token, None),
        "form list",
    )
    .await;
    assert_eq!(form_list["data"].as_array().unwrap().len(), 1);
    let public_form = ok(
        app(),
        pub_req("GET", &format!("/api/v1/form-builder/{form_code}"), None),
        "public form show",
    )
    .await;
    let field_ids: Vec<i64> = public_form["data"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_i64().unwrap())
        .collect();
    let submit_body = json!({
        format!("field_{}", field_ids[0]): "Alice",
        format!("field_{}", field_ids[1]): "alice@example.test"
    });
    let submitted = ok(
        app(),
        pub_req(
            "POST",
            &format!("/api/v1/form-builder/{form_code}"),
            Some(submit_body),
        ),
        "public form submit",
    )
    .await;
    assert_eq!(submitted["data"]["form_id"], form_id);
    let responses = ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/form-builder/forms/{form_id}/responses"),
            &admin_token,
            None,
        ),
        "form responses",
    )
    .await;
    assert_eq!(responses["data"].as_array().unwrap().len(), 1);
    ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/form-builder/forms/{form_id}/conversion"),
            &admin_token,
            Some(json!({
                "module_name": "Lead",
                "submodule_name": "lead",
                "field_mappings": {"name": field_ids[0], "email": field_ids[1]}
            })),
        ),
        "form conversion",
    )
    .await;
    ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/form-builder/forms/{form_id}/conversion"),
            &admin_token,
            None,
        ),
        "form conversion get",
    )
    .await;

    // ---------------- DoubleEntry ----------------
    let manual = ok(
        app(),
        authed(
            "POST",
            "/api/v1/double-entry/ledger-summary/manual-journal-entries",
            &admin_token,
            Some(json!({
                "journal_date": "2026-12-01",
                "description": "Cash sale manual entry",
                "reference_type": "manual",
                "items": [
                    {"account_id": chart_ids["1000"], "description": "Cash received", "debit_amount": 500, "credit_amount": 0},
                    {"account_id": chart_ids["4100"], "description": "Revenue earned", "debit_amount": 0, "credit_amount": 500}
                ]
            })),
        ),
        "manual journal create",
    )
    .await;
    let manual_id = manual["data"]["id"].as_i64().unwrap();
    assert_eq!(manual["data"]["status"], "draft");
    let posted = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/double-entry/ledger-summary/manual-journal-entries/{manual_id}/post"),
            &admin_token,
            None,
        ),
        "manual journal post",
    )
    .await;
    assert_eq!(posted["data"]["status"], "posted");
    ok(
        app(),
        authed("GET", "/api/v1/double-entry/ledger-summary", &admin_token, None),
        "ledger summary",
    )
    .await;

    let balance_sheet = ok(
        app(),
        authed(
            "POST",
            "/api/v1/double-entry/balance-sheets",
            &admin_token,
            Some(json!({"balance_sheet_date": "2026-12-31", "financial_year": "2026"})),
        ),
        "balance sheet create",
    )
    .await;
    let bs_id = balance_sheet["data"]["id"].as_i64().unwrap();
    assert_eq!(balance_sheet["data"]["total_assets"], 500.0);
    assert_eq!(balance_sheet["data"]["total_equity"], 500.0);
    assert_eq!(balance_sheet["data"]["is_balanced"], true);
    assert!(!balance_sheet["data"]["items"].as_array().unwrap().is_empty());
    let bs_list = ok(
        app(),
        authed("GET", "/api/v1/double-entry/balance-sheets", &admin_token, None),
        "balance sheet list",
    )
    .await;
    assert_eq!(bs_list["data"].as_array().unwrap().len(), 1);
    let note = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/double-entry/balance-sheets/{bs_id}/notes"),
            &admin_token,
            Some(json!({"note_title": "Cash", "note_content": "Includes petty cash"})),
        ),
        "balance sheet note",
    )
    .await;
    let note_id = note["data"]["id"].as_i64().unwrap();
    ok(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/double-entry/balance-sheets/{bs_id}/notes/{note_id}"),
            &admin_token,
            None,
        ),
        "delete note",
    )
    .await;
    let finalized = ok(
        app(),
        authed(
            "POST",
            &format!("/api/v1/double-entry/balance-sheets/{bs_id}/finalize"),
            &admin_token,
            None,
        ),
        "finalize bs",
    )
    .await;
    assert_eq!(finalized["data"]["status"], "finalized");
    let bs2 = ok(
        app(),
        authed(
            "POST",
            "/api/v1/double-entry/balance-sheets",
            &admin_token,
            Some(json!({"balance_sheet_date": "2026-12-30", "financial_year": "2026"})),
        ),
        "second bs",
    )
    .await;
    let bs2_id = bs2["data"]["id"].as_i64().unwrap();
    let comparison = ok(
        app(),
        authed(
            "POST",
            "/api/v1/double-entry/balance-sheets/compare",
            &admin_token,
            Some(json!({"current_period_id": bs_id, "previous_period_id": bs2_id})),
        ),
        "compare bs",
    )
    .await;
    let comparison_id = comparison["data"]["id"].as_i64().unwrap();
    ok(
        app(),
        authed(
            "GET",
            "/api/v1/double-entry/balance-sheets/comparisons",
            &admin_token,
            None,
        ),
        "comparisons list",
    )
    .await;
    ok(
        app(),
        authed(
            "GET",
            &format!("/api/v1/double-entry/balance-sheets/comparison/{comparison_id}"),
            &admin_token,
            None,
        ),
        "comparison show",
    )
    .await;
    let pl = ok(
        app(),
        authed(
            "GET",
            "/api/v1/double-entry/profit-loss?from_date=2026-01-01&to_date=2026-12-31",
            &admin_token,
            None,
        ),
        "profit loss",
    )
    .await;
    assert_eq!(pl["data"]["total_revenue"], 500.0);
    assert_eq!(pl["data"]["net_profit"], 500.0);
    let tb = ok(
        app(),
        authed(
            "GET",
            "/api/v1/double-entry/trial-balance?from_date=2026-01-01&to_date=2026-12-31",
            &admin_token,
            None,
        ),
        "trial balance",
    )
    .await;
    assert_eq!(tb["data"]["total_debit"], 500.0);
    assert_eq!(tb["data"]["total_credit"], 500.0);
    assert_eq!(tb["data"]["is_balanced"], true);
    let gl = ok(
        app(),
        authed(
            "GET",
            &format!(
                "/api/v1/double-entry/reports/general-ledger?account_id={}&from_date=2026-01-01&to_date=2026-12-31",
                chart_ids["1000"]
            ),
            &admin_token,
            None,
        ),
        "general ledger",
    )
    .await;
    assert_eq!(gl["data"]["data"]["closing_balance"], 500.0);
    ok(
        app(),
        authed(
            "GET",
            "/api/v1/double-entry/reports/journal-entry?from_date=2026-01-01&to_date=2026-12-31",
            &admin_token,
            None,
        ),
        "journal entry report",
    )
    .await;
    let ab = ok(
        app(),
        authed(
            "GET",
            "/api/v1/double-entry/reports/account-balance?as_of_date=2026-12-31",
            &admin_token,
            None,
        ),
        "account balance report",
    )
    .await;
    assert_eq!(ab["data"]["totals"]["debit"], 500.0);
    ok(
        app(),
        authed("GET", "/api/v1/double-entry/reports/cash-flow?from_date=2026-01-01&to_date=2026-12-31", &admin_token, None),
        "cash flow",
    )
    .await;
    ok(
        app(),
        authed("GET", "/api/v1/double-entry/reports/expense-report?from_date=2026-01-01&to_date=2026-12-31", &admin_token, None),
        "expense report",
    )
    .await;
    let close = ok(
        app(),
        authed(
            "POST",
            "/api/v1/double-entry/balance-sheets/year-end-close",
            &admin_token,
            Some(json!({"financial_year": "2026", "closing_date": "2026-12-31"})),
        ),
        "year end close",
    )
    .await;
    assert!(close["data"]["opening_balances_created"].as_i64().unwrap() > 0);

    // Audit/outbox trail.
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM erp_audit_log WHERE action LIKE '%goal.%' OR action LIKE '%quotation.%' OR action LIKE '%pos.%' OR action LIKE '%double-entry.%'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(audit_count > 0);

    db.cleanup().await;
}
