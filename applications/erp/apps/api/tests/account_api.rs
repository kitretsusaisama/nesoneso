mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const ACCOUNT_PERMISSIONS: &[&str] = &[
    "manage-vendors",
    "manage-any-vendors",
    "create-vendors",
    "edit-vendors",
    "delete-vendors",
    "manage-customers",
    "manage-any-customers",
    "create-customers",
    "edit-customers",
    "delete-customers",
    "manage-account-types",
    "manage-any-account-types",
    "create-account-types",
    "edit-account-types",
    "delete-account-types",
    "manage-chart-of-accounts",
    "manage-any-chart-of-accounts",
    "create-chart-of-accounts",
    "edit-chart-of-accounts",
    "delete-chart-of-accounts",
    "manage-bank-accounts",
    "manage-any-bank-accounts",
    "create-bank-accounts",
    "edit-bank-accounts",
    "delete-bank-accounts",
    "manage-revenue-categories",
    "manage-any-revenue-categories",
    "create-revenue-categories",
    "edit-revenue-categories",
    "delete-revenue-categories",
    "manage-expense-categories",
    "manage-any-expense-categories",
    "create-expense-categories",
    "edit-expense-categories",
    "delete-expense-categories",
    "manage-revenues",
    "manage-any-revenues",
    "create-revenues",
    "edit-revenues",
    "delete-revenues",
    "approve-revenues",
    "post-revenues",
    "manage-expenses",
    "manage-any-expenses",
    "create-expenses",
    "edit-expenses",
    "delete-expenses",
    "approve-expenses",
    "post-expenses",
    "manage-bank-transfers",
    "manage-any-bank-transfers",
    "create-bank-transfers",
    "edit-bank-transfers",
    "delete-bank-transfers",
    "process-bank-transfers",
    "manage-bank-transactions",
    "reconcile-bank-transactions",
    "manage-vendor-payments",
    "manage-any-vendor-payments",
    "create-vendor-payments",
    "delete-vendor-payments",
    "cleared-vendor-payments",
    "manage-customer-payments",
    "manage-any-customer-payments",
    "create-customer-payments",
    "delete-customer-payments",
    "cleared-customer-payments",
    "manage-debit-notes",
    "manage-any-debit-notes",
    "view-debit-notes",
    "approve-debit-notes",
    "delete-debit-notes",
    "manage-credit-notes",
    "manage-any-credit-notes",
    "view-credit-notes",
    "approve-credit-notes",
    "delete-credit-notes",
    "manage-account-dashboard",
    "view-invoice-aging",
    "view-bill-aging",
    "view-tax-summary",
    "view-customer-balance",
    "view-vendor-balance",
    "view-customer-detail-report",
    "view-vendor-detail-report",
    "manage-account-reports",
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
             VALUES ('Account', 'account', $1, $1, 'web') \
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

#[tokio::test]
async fn account_masters_ledger_payments_reports_and_tenant_isolation() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(
        &db.pool,
        "account-admin@example.test",
        "account-admin",
        ACCOUNT_PERMISSIONS,
    )
    .await;
    let other_id = seed_user(
        &db.pool,
        "account-other@example.test",
        "account-other",
        ACCOUNT_PERMISSIONS,
    )
    .await;
    seed_user(
        &db.pool,
        "account-viewer@example.test",
        "account-viewer",
        &[],
    )
    .await;

    let vendor_user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\", created_by) \
         VALUES ('Vendor User', 'vendor-user@example.test', 'x', 'vendor', $1) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let customer_user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\", created_by) \
         VALUES ('Customer User', 'customer-user@example.test', 'x', 'client', $1) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    let role = common::create_rls_role(&db.pool).await;
    let state = ErpState::new(
        ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()),
    );
    let app = || erp_api::router(erp_api::ApiState::from_erp_state(state.clone()));
    let admin_token = login(&app(), "account-admin@example.test").await;
    let other_token = login(&app(), "account-other@example.test").await;
    let viewer_token = login(&app(), "account-viewer@example.test").await;

    // Viewer has no Account permissions.
    let (status, _) = send(
        app(),
        authed("GET", "/api/v1/account/vendors", &viewer_token, None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Vendor with auto-generated code and validation failure.
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/vendors",
            &admin_token,
            Some(json!({"company_name": ""})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/vendors",
            &admin_token,
            Some(json!({
                "user_id": vendor_user_id,
                "company_name": "Acme Supplies",
                "contact_person_name": "Pat Vendor",
                "contact_person_email": "pat@example.test",
                "billing_address": {"name": "Acme", "address_line_1": "1 Main", "city": "Metro", "state": "ST", "country": "US", "zip_code": "10001"},
                "same_as_billing": true
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let vendor_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["vendor_code"], "VEN-0001");

    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/customers",
            &admin_token,
            Some(json!({
                "user_id": customer_user_id,
                "company_name": "Acme Customer",
                "contact_person_name": "Casey Customer",
                "contact_person_email": "casey@example.test",
                "billing_address": {"name": "Acme Customer", "address_line_1": "2 Main", "city": "Metro", "state": "ST", "country": "US", "zip_code": "10002"}
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let customer_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["customer_code"], "CUST-0001");

    // Tenant isolation for masters.
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/vendors?search=Acme",
            &other_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"].as_array().unwrap().len(), 0);

    // Chart of accounts.
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/account-categories",
            &admin_token,
            Some(json!({"name": "Assets", "code": "100", "type": "assets", "is_active": true})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let category_id = body["data"]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/account-types",
            &admin_token,
            Some(json!({
                "category_id": category_id,
                "name": "Bank",
                "code": "BANK",
                "normal_balance": "debit",
                "is_active": true
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let account_type_id = body["data"]["id"].as_i64().unwrap();
    let mut account_ids = std::collections::HashMap::new();
    for (code, name, normal) in [
        ("1000", "Cash at Bank", "debit"),
        ("1100", "Accounts Receivable", "debit"),
        ("1200", "Inventory", "debit"),
        ("1500", "Tax Receivable", "debit"),
        ("2000", "Accounts Payable", "credit"),
        ("2210", "Tax Payable", "credit"),
        ("4100", "Sales Revenue", "credit"),
        ("5510", "Bank Charges", "debit"),
    ] {
        let (status, body) = send(
            app(),
            authed(
                "POST",
                "/api/v1/account/chart-of-accounts",
                &admin_token,
                Some(json!({
                    "account_code": code,
                    "account_name": name,
                    "account_type_id": account_type_id,
                    "normal_balance": normal,
                    "is_active": true
                })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        account_ids.insert(code, body["data"]["id"].as_i64().unwrap());
    }

    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/bank-accounts",
            &admin_token,
            Some(json!({
                "account_number": "00012345",
                "account_name": "Operating Account",
                "bank_name": "First Bank",
                "account_type": "checking",
                "opening_balance": 1000.0,
                "current_balance": 1000.0,
                "is_active": true,
                "gl_account_id": account_ids["1000"]
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let bank_id = body["data"]["id"].as_i64().unwrap();

    // Revenue lifecycle.
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/revenue-categories",
            &admin_token,
            Some(json!({
                "category_name": "Services",
                "category_code": "SRV",
                "is_active": true,
                "gl_account_id": account_ids["4100"]
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["is_active"], "1");
    let revenue_category_id = body["data"]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/revenues",
            &admin_token,
            Some(json!({
                "revenue_date": "2026-12-01",
                "category_id": revenue_category_id,
                "bank_account_id": bank_id,
                "chart_of_account_id": account_ids["4100"],
                "amount": 250.0,
                "description": "Consulting"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let revenue_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["status"], "draft");
    assert!(body["data"]["revenue_number"]
        .as_str()
        .unwrap()
        .starts_with("REV-"));
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/revenues/{revenue_id}/post"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/revenues/{revenue_id}/approve"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "approved");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/revenues/{revenue_id}/post"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "posted");

    // Expense lifecycle.
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/expense-categories",
            &admin_token,
            Some(json!({
                "category_name": "Office",
                "category_code": "OFF",
                "is_active": true,
                "gl_account_id": account_ids["5510"]
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let expense_category_id = body["data"]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/expenses",
            &admin_token,
            Some(json!({
                "expense_date": "2026-12-02",
                "category_id": expense_category_id,
                "bank_account_id": bank_id,
                "chart_of_account_id": account_ids["5510"],
                "amount": 50.0,
                "description": "Office supplies"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let expense_id = body["data"]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/expenses/{expense_id}/approve"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/expenses/{expense_id}/post"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "posted");

    // Bank balance: 1000 + 250 - 50 = 1200.
    let (status, body) = send(
        app(),
        authed(
            "GET",
            &format!("/api/v1/account/bank-accounts/{bank_id}"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!((body["data"]["current_balance"].as_f64().unwrap() - 1200.0).abs() < 0.001);

    // Bank transfer pending -> process.
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/bank-transfers",
            &admin_token,
            Some(json!({
                "transfer_date": "2026-12-03",
                "from_account_id": bank_id,
                "to_account_id": bank_id,
                "transfer_amount": 100.0,
                "description": "same account"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/bank-accounts",
            &admin_token,
            Some(json!({
                "account_number": "00099999",
                "account_name": "Savings Account",
                "bank_name": "First Bank",
                "account_type": "savings",
                "opening_balance": 500.0,
                "current_balance": 500.0,
                "is_active": true,
                "gl_account_id": account_ids["1000"]
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let bank2_id = body["data"]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/bank-transfers",
            &admin_token,
            Some(json!({
                "transfer_date": "2026-12-03",
                "from_account_id": bank_id,
                "to_account_id": bank2_id,
                "transfer_amount": 100.0,
                "transfer_charges": 5.0,
                "description": "Move funds"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let transfer_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["status"], "pending");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/bank-transfers/{transfer_id}/process"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "completed");

    // Bank transactions and reconciliation.
    let (status, body) = send(
        app(),
        authed(
            "GET",
            &format!("/api/v1/account/bank-transactions?bank_account_id={bank_id}"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let transactions = body["data"].as_array().unwrap();
    assert!(!transactions.is_empty());
    let transaction_id = transactions[0]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/bank-transactions/{transaction_id}/mark-reconciled"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["reconciliation_status"], "reconciled");

    // Purchase invoice and vendor payment.
    let invoice_id: i64 = sqlx::query_scalar(
        "INSERT INTO purchase_invoices (invoice_number, vendor_id, invoice_date, due_date, \
         subtotal, discount_amount, tax_amount, total_amount, paid_amount, balance_amount, \
         status, creator_id, created_by) \
         VALUES ('PI-001', $1, '2026-12-01', '2026-12-15', 500, 0, 0, 500, 0, 500, \
         'posted', $2, $3) RETURNING id",
    )
    .bind(vendor_user_id)
    .bind(admin_id)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, body) = send(
        app(),
        authed(
            "GET",
            &format!("/api/v1/account/vendor-payments/vendors/{vendor_user_id}/outstanding"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["invoices"].as_array().unwrap().len(), 1);
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/vendor-payments",
            &admin_token,
            Some(json!({
                "payment_date": "2026-12-04",
                "vendor_id": vendor_user_id,
                "bank_account_id": bank_id,
                "payment_amount": 200.0,
                "allocations": [{"invoice_id": invoice_id, "amount": 200.0}]
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let payment_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["status"], "pending");
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/vendor-payments/{payment_id}/update-status"),
            &admin_token,
            Some(json!({"status": "cleared"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "cleared");
    let (paid, balance, status): (f64, f64, String) = sqlx::query_as(
        "SELECT paid_amount::float8, balance_amount::float8, status FROM purchase_invoices WHERE id = $1",
    )
    .bind(invoice_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!((paid - 200.0).abs() < 0.001);
    assert!((balance - 300.0).abs() < 0.001);
    assert_eq!(status, "partial");

    // Sales invoice and customer payment.
    let sales_invoice_id: i64 = sqlx::query_scalar(
        "INSERT INTO sales_invoices (invoice_number, customer_id, invoice_date, due_date, \
         subtotal, discount_amount, tax_amount, total_amount, paid_amount, balance_amount, \
         status, type, creator_id, created_by) \
         VALUES ('SI-001', $1, '2026-12-01', '2026-12-15', 400, 0, 0, 400, 0, 400, \
         'posted', 'product', $2, $3) RETURNING id",
    )
    .bind(customer_user_id)
    .bind(admin_id)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            "/api/v1/account/customer-payments",
            &admin_token,
            Some(json!({
                "payment_date": "2026-12-04",
                "customer_id": customer_user_id,
                "bank_account_id": bank_id,
                "payment_amount": 100.0,
                "allocations": [{"invoice_id": sales_invoice_id, "amount": 100.0}]
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let cpayment_id = body["data"]["id"].as_i64().unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/customer-payments/{cpayment_id}/update-status"),
            &admin_token,
            Some(json!({"status": "cleared"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "cleared");

    // Debit note approval.
    let debit_note_id: i64 = sqlx::query_scalar(
        "INSERT INTO debit_notes (debit_note_number, vendor_id, invoice_id, debit_note_date, \
         reason, subtotal, discount_amount, tax_amount, total_amount, applied_amount, \
         balance_amount, status, creator_id, created_by) \
         VALUES ('DN-001', $1, $2, '2026-12-05', 'Damaged goods', 100, 0, 0, 100, 0, 100, \
         'draft', $3, $4) RETURNING id",
    )
    .bind(vendor_user_id)
    .bind(invoice_id)
    .bind(admin_id)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/debit-notes/{debit_note_id}/approve"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "approved");

    // Credit note approval.
    let credit_note_id: i64 = sqlx::query_scalar(
        "INSERT INTO credit_notes (credit_note_number, customer_id, invoice_id, credit_note_date, \
         reason, subtotal, discount_amount, tax_amount, total_amount, applied_amount, \
         balance_amount, status, creator_id, created_by) \
         VALUES ('CN-001', $1, $2, '2026-12-05', 'Return', 50, 0, 0, 50, 0, 50, \
         'draft', $3, $4) RETURNING id",
    )
    .bind(customer_user_id)
    .bind(sales_invoice_id)
    .bind(admin_id)
    .bind(admin_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, body) = send(
        app(),
        authed(
            "POST",
            &format!("/api/v1/account/credit-notes/{credit_note_id}/approve"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "approved");

    // Reports.
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/reports/invoice-aging?as_of_date=2026-12-20",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["aging_summary"]["total"], 300.0);
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/reports/bill-aging?as_of_date=2026-12-20",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["aging_summary"]["total"], 300.0);
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/reports/customer-balance?as_of_date=2026-12-31",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["customers"].as_array().unwrap()[0]["balance"], 300.0);
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/reports/vendor-balance?as_of_date=2026-12-31",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["vendors"].as_array().unwrap()[0]["balance"], 300.0);
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/reports/tax-summary?from_date=2026-01-01&to_date=2026-12-31",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["tax_collected"]["total"], 0.0);
    let (status, body) = send(
        app(),
        authed("GET", "/api/v1/account/dashboard", &admin_token, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!((body["data"]["total_revenue"].as_f64().unwrap() - 250.0).abs() < 0.001);
    assert!((body["data"]["total_expense"].as_f64().unwrap() - 50.0).abs() < 0.001);
    let (status, alias_dashboard) = send(
        app(),
        authed("GET", "/api/v1/dashboard/account", &admin_token, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{alias_dashboard}");
    assert!((alias_dashboard["data"]["total_revenue"].as_f64().unwrap() - 250.0).abs() < 0.001);
    let (status, body) = send(
        app(),
        authed(
            "GET",
            "/api/v1/account/reports/tax-summary/print?from_date=2026-01-01&to_date=2026-12-31",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, bank_list) = send(
        app(),
        authed("GET", "/api/v1/account/bank-accounts/api/list", &admin_token, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bank_list}");
    assert!(bank_list["data"].is_array());
    let (status, report_index) = send(
        app(),
        authed("GET", "/api/v1/account/reports", &admin_token, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{report_index}");
    assert_eq!(report_index["data"]["reports"].as_array().unwrap().len(), 5);

    // Other tenant cannot access vendor by id.
    let (status, _) = send(
        app(),
        authed(
            "GET",
            &format!("/api/v1/account/vendors/{vendor_id}"),
            &other_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Audit and outbox events recorded.
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM erp_audit_log WHERE action LIKE 'account.%'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let outbox_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM erp_outbox WHERE event LIKE 'account.%'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(audit_count > 0);
    assert!(outbox_count > 0);
    let _ = (vendor_id, customer_id, other_id);

    db.cleanup().await;
}
