mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "warehouses.read", "warehouses.create", "warehouses.update", "warehouses.delete",
    "manage-transfers", "manage-any-transfers", "manage-own-transfers", "create-transfers", "edit-transfers", "delete-transfers", "view-transfers",
    "manage-purchase-invoices", "manage-any-purchase-invoices", "manage-own-purchase-invoices", "view-purchase-invoices",
    "create-purchase-invoices", "edit-purchase-invoices", "delete-purchase-invoices", "post-purchase-invoices", "print-purchase-invoices",
    "manage-sales-invoices", "manage-any-sales-invoices", "manage-own-sales-invoices", "view-sales-invoices",
    "create-sales-invoices", "edit-sales-invoices", "delete-sales-invoices", "post-sales-invoices", "print-sales-invoices",
    "manage-purchase-return-invoices", "manage-any-purchase-return-invoices", "manage-own-purchase-return-invoices", "view-purchase-return-invoices",
    "create-purchase-return-invoices", "delete-purchase-return-invoices", "approve-purchase-returns-invoices", "complete-purchase-returns-invoices",
    "manage-sales-return-invoices", "manage-any-sales-return-invoices", "manage-own-sales-return-invoices", "view-sales-return-invoices",
    "create-sales-return-invoices", "delete-sales-return-invoices", "approve-sales-returns-invoices", "complete-sales-returns-invoices",
    "manage-sales-proposals", "manage-any-sales-proposals", "manage-own-sales-proposals", "view-sales-proposals",
    "create-sales-proposals", "edit-sales-proposals", "delete-sales-proposals", "print-sales-proposals",
    "sent-sales-proposals", "accept-sales-proposals", "reject-sales-proposals", "convert-sales-proposals",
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

async fn stock(db: &common::TestDatabase, warehouse_id: i64, product_id: i64) -> f64 {
    sqlx::query_scalar::<_, f64>("SELECT quantity::float8 FROM warehouse_stocks WHERE warehouse_id = $1 AND product_id = $2")
        .bind(warehouse_id)
        .bind(product_id)
        .fetch_optional(&db.pool)
        .await
        .unwrap()
        .unwrap_or(0.0)
}

#[tokio::test]
async fn inventory_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "inventory-admin@example.test", "inventory-admin", PERMISSIONS).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "inventory-admin@example.test").await;
    let app = || app.clone();

    // Warehouse CRUD.
    let wh_req = Request::builder().method("POST").uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("idempotency-key", "inv-wh-1")
        .body(Body::from(json!({"name": "Main", "address": "1 Road", "city": "Pune", "zip_code": "411001"}).to_string())).unwrap();
    let (wh_status, wh) = send(app(), wh_req).await;
    assert_eq!(wh_status, StatusCode::CREATED, "create warehouse: {wh}");
    let wh_id = wh["data"]["id"].as_i64().unwrap();
    let wh2_req = Request::builder().method("POST").uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("idempotency-key", "inv-wh-2")
        .body(Body::from(json!({"name": "Overflow", "address": "2 Road", "city": "Pune", "zip_code": "411002"}).to_string())).unwrap();
    let (wh2_status, wh2) = send(app(), wh2_req).await;
    assert_eq!(wh2_status, StatusCode::CREATED, "create warehouse 2: {wh2}");
    let wh2_id = wh2["data"]["id"].as_i64().unwrap();
    let wh_show = ok(app(), authed("GET", &format!("/api/v1/warehouses/{wh_id}"), &token, None), "show warehouse").await;
    assert_eq!(wh_show["data"]["name"], "Main");
    let wh_upd = ok(app(), authed("PUT", &format!("/api/v1/warehouses/{wh_id}"), &token, Some(json!({"name": "Main Updated", "is_active": true}))), "update warehouse").await;
    assert_eq!(wh_upd["data"]["name"], "Main Updated");

    let tax_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_service_taxes (tax_name, rate, created_by, creator_id, created_at, updated_at) VALUES ('VAT', 10, $1, $1, now(), now()) RETURNING id",
    ).bind(admin_id).fetch_one(&db.pool).await.unwrap();
    let product_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_service_items (name, sku, tax_ids, category_id, sale_price, purchase_price, unit, \"type\", is_active, created_by, creator_id, created_at, updated_at) \
         VALUES ('Widget', 'INV-SKU-1', $1::jsonb, NULL, 100, 60, '1', 'product', true, $2, $2, now(), now()) RETURNING id",
    ).bind(json!([tax_id]).to_string()).bind(admin_id).fetch_one(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO warehouse_stocks (warehouse_id, product_id, quantity, created_at, updated_at) VALUES ($1,$2,10,now(),now())")
        .bind(wh_id).bind(product_id).execute(&db.pool).await.unwrap();

    // Transfers adjust and reverse stock.
    let transfer = ok(app(), authed("POST", "/api/v1/transfers", &token, Some(json!({
        "from_warehouse": wh_id, "to_warehouse": wh2_id, "product_id": product_id, "quantity": 4, "date": "2026-12-20"
    }))), "transfer").await;
    let transfer_id = transfer["data"]["id"].as_i64().unwrap();
    assert_eq!(stock(&db, wh_id, product_id).await, 6.0);
    assert_eq!(stock(&db, wh2_id, product_id).await, 4.0);
    let tlist = ok(app(), authed("GET", "/api/v1/transfers?from_warehouse=", &token, None), "transfer list").await;
    assert_eq!(tlist["meta"]["total"], 1);
    ok(app(), authed("GET", &format!("/api/v1/transfers/{transfer_id}"), &token, None), "transfer show").await;
    ok(app(), authed("DELETE", &format!("/api/v1/transfers/{transfer_id}"), &token, None), "transfer delete").await;
    assert_eq!(stock(&db, wh_id, product_id).await, 10.0);
    assert_eq!(stock(&db, wh2_id, product_id).await, 0.0);

    // Purchase invoice: totals, post increases stock, print.
    let purchase = ok(app(), authed("POST", "/api/v1/purchase-invoices", &token, Some(json!({
        "invoice_date": "2026-12-20", "due_date": "2027-01-20", "vendor_id": admin_id, "warehouse_id": wh_id,
        "payment_terms": "net30", "notes": "purchase",
        "items": [{"product_id": product_id, "quantity": 5, "unit_price": 60, "discount_percentage": 0, "tax_percentage": 10,
            "taxes": [{"tax_name": "VAT", "tax_rate": 10}]}]
    }))), "purchase create").await;
    let purchase_id = purchase["data"]["id"].as_i64().unwrap();
    assert!(purchase["data"]["invoice_number"].as_str().unwrap().starts_with("PI-"));
    assert_eq!(purchase["data"]["subtotal"], 300.0);
    assert_eq!(purchase["data"]["tax_amount"], 30.0);
    assert_eq!(purchase["data"]["total_amount"], 330.0);
    assert_eq!(purchase["data"]["balance_amount"], 330.0);
    assert_eq!(purchase["data"]["items"][0]["taxes"][0]["tax_name"], "VAT");
    let purchase_updated = ok(app(), authed("PUT", &format!("/api/v1/purchase-invoices/{purchase_id}"), &token, Some(json!({
        "invoice_date": "2026-12-20", "due_date": "2027-01-20", "vendor_id": admin_id, "warehouse_id": wh_id,
        "items": [{"product_id": product_id, "quantity": 5, "unit_price": 60, "tax_percentage": 10,
            "taxes": [{"tax_name": "VAT", "tax_rate": 10}]}]
    }))), "purchase update").await;
    let purchase_item_id = purchase_updated["data"]["items"][0]["id"].as_i64().unwrap();
    let posted_purchase = ok(app(), authed("POST", &format!("/api/v1/purchase-invoices/{purchase_id}/post"), &token, None), "purchase post").await;
    assert_eq!(posted_purchase["data"]["status"], "posted");
    assert_eq!(stock(&db, wh_id, product_id).await, 15.0);
    let printed_purchase = ok(app(), authed("GET", &format!("/api/v1/purchase-invoices/{purchase_id}/print"), &token, None), "purchase print").await;
    assert_eq!(printed_purchase["data"]["vendor"]["id"], admin_id);
    assert_eq!(printed_purchase["data"]["warehouse"]["name"], "Main Updated");
    let (del_status, _) = send(app(), authed("DELETE", &format!("/api/v1/purchase-invoices/{purchase_id}"), &token, None)).await;
    assert_eq!(del_status, StatusCode::CONFLICT);

    // Sales invoice: discount + tax totals, warehouse products, post decreases stock, services.
    let sales = ok(app(), authed("POST", "/api/v1/sales-invoices", &token, Some(json!({
        "invoice_date": "2026-12-21", "due_date": "2027-01-21", "customer_id": admin_id, "warehouse_id": wh_id,
        "type": "product",
        "items": [{"product_id": product_id, "quantity": 2, "unit_price": 100, "discount_percentage": 10, "tax_percentage": 10,
            "taxes": [{"tax_name": "VAT", "tax_rate": 10}]}]
    }))), "sales create").await;
    let sales_id = sales["data"]["id"].as_i64().unwrap();
    let sales_item_id = sales["data"]["items"][0]["id"].as_i64().unwrap();
    assert!(sales["data"]["invoice_number"].as_str().unwrap().starts_with("SI-"));
    assert_eq!(sales["data"]["subtotal"], 200.0);
    assert_eq!(sales["data"]["discount_amount"], 20.0);
    assert_eq!(sales["data"]["tax_amount"], 18.0);
    assert_eq!(sales["data"]["total_amount"], 198.0);
    let wp = ok(app(), authed("GET", &format!("/api/v1/sales-invoices/warehouse/products?warehouse_id={wh_id}"), &token, None), "warehouse products").await;
    assert_eq!(wp["data"][0]["stock_quantity"], 15.0);
    assert_eq!(wp["data"][0]["taxes"][0]["tax_name"], "VAT");
    ok(app(), authed("GET", "/api/v1/sales-invoices/services/list", &token, None), "services list").await;
    let posted_sales = ok(app(), authed("POST", &format!("/api/v1/sales-invoices/{sales_id}/post"), &token, None), "sales post").await;
    assert_eq!(posted_sales["data"]["status"], "posted");
    assert_eq!(stock(&db, wh_id, product_id).await, 13.0);
    let s_inv_list = ok(app(), authed("GET", "/api/v1/sales-invoices?customer_id=&status=posted&search=SI-&sort=invoice_date&direction=asc", &token, None), "sales list").await;
    assert_eq!(s_inv_list["meta"]["total"], 1);

    // Purchase return: approve decrements stock, complete marks completed.
    let pret = ok(app(), authed("POST", "/api/v1/purchase-returns", &token, Some(json!({
        "return_date": "2026-12-22", "vendor_id": admin_id, "warehouse_id": wh_id, "original_invoice_id": purchase_id,
        "reason": "damaged", "notes": "one damaged",
        "items": [{"original_invoice_item_id": purchase_item_id, "product_id": product_id, "return_quantity": 1, "unit_price": 60, "reason": "broken"}]
    }))), "purchase return").await;
    let pret_id = pret["data"]["id"].as_i64().unwrap();
    assert!(pret["data"]["return_number"].as_str().unwrap().starts_with("PR-"));
    assert_eq!(pret["data"]["total_amount"], 66.0);
    assert_eq!(pret["data"]["items"][0]["taxes"][0]["tax_name"], "VAT");
    let pret_approved = ok(app(), authed("POST", &format!("/api/v1/purchase-returns/{pret_id}/approve"), &token, None), "purchase return approve").await;
    assert_eq!(pret_approved["data"]["status"], "approved");
    assert_eq!(stock(&db, wh_id, product_id).await, 12.0);
    let pret_done = ok(app(), authed("POST", &format!("/api/v1/purchase-returns/{pret_id}/complete"), &token, None), "purchase return complete").await;
    assert_eq!(pret_done["data"]["status"], "completed");

    // Sales return: approve then complete increments stock.
    let sret = ok(app(), authed("POST", "/api/v1/sales-returns", &token, Some(json!({
        "return_date": "2026-12-23", "customer_id": admin_id, "warehouse_id": wh_id, "original_invoice_id": sales_id,
        "reason": "defective",
        "items": [{"original_invoice_item_id": sales_item_id, "product_id": product_id, "return_quantity": 1, "unit_price": 100}]
    }))), "sales return").await;
    let sret_id = sret["data"]["id"].as_i64().unwrap();
    assert!(sret["data"]["return_number"].as_str().unwrap().starts_with("SR-"));
    assert_eq!(sret["data"]["total_amount"], 99.0);
    ok(app(), authed("POST", &format!("/api/v1/sales-returns/{sret_id}/approve"), &token, None), "sales return approve").await;
    let sret_done = ok(app(), authed("POST", &format!("/api/v1/sales-returns/{sret_id}/complete"), &token, None), "sales return complete").await;
    assert_eq!(sret_done["data"]["status"], "completed");
    assert_eq!(stock(&db, wh_id, product_id).await, 13.0);
    ok(app(), authed("GET", &format!("/api/v1/sales-returns/{sret_id}"), &token, None), "sales return show").await;

    // Sales proposal lifecycle and conversion to invoice.
    let proposal = ok(app(), authed("POST", "/api/v1/sales-proposals", &token, Some(json!({
        "invoice_date": "2026-12-24", "due_date": "2027-01-24", "customer_id": admin_id, "warehouse_id": wh_id,
        "items": [{"product_id": product_id, "quantity": 1, "unit_price": 100, "tax_percentage": 10,
            "taxes": [{"tax_name": "VAT", "tax_rate": 10}]}]
    }))), "proposal").await;
    let proposal_id = proposal["data"]["id"].as_i64().unwrap();
    assert!(proposal["data"]["proposal_number"].as_str().unwrap().starts_with("SP-"));
    assert_eq!(proposal["data"]["total_amount"], 110.0);
    ok(app(), authed("GET", &format!("/api/v1/sales-proposals/{proposal_id}/print"), &token, None), "proposal print").await;
    let sent = ok(app(), authed("POST", &format!("/api/v1/sales-proposals/{proposal_id}/sent"), &token, None), "proposal sent").await;
    assert_eq!(sent["data"]["status"], "sent");
    let accepted = ok(app(), authed("POST", &format!("/api/v1/sales-proposals/{proposal_id}/accept"), &token, None), "proposal accept").await;
    assert_eq!(accepted["data"]["status"], "accepted");
    let converted = ok(app(), authed("POST", &format!("/api/v1/sales-proposals/{proposal_id}/convert-to-invoice"), &token, None), "proposal convert").await;
    let converted_invoice_id = converted["data"]["id"].as_i64().unwrap();
    assert_eq!(converted["data"]["total_amount"], 110.0);
    assert_eq!(converted["data"]["items"][0]["taxes"][0]["tax_name"], "VAT");
    let prop_row = ok(app(), authed("GET", &format!("/api/v1/sales-proposals/{proposal_id}"), &token, None), "proposal show").await;
    assert_eq!(prop_row["data"]["converted_to_invoice"], true);
    assert_eq!(prop_row["data"]["invoice_id"], converted_invoice_id);
    let (conv_status, _) = send(app(), authed("POST", &format!("/api/v1/sales-proposals/{proposal_id}/convert-to-invoice"), &token, None)).await;
    assert_eq!(conv_status, StatusCode::CONFLICT);
    let (prop_del_status, _) = send(app(), authed("DELETE", &format!("/api/v1/sales-proposals/{proposal_id}"), &token, None)).await;
    assert_eq!(prop_del_status, StatusCode::CONFLICT);

    // Clean delete of another proposal and warehouse delete.
    let p2 = ok(app(), authed("POST", "/api/v1/sales-proposals", &token, Some(json!({
        "invoice_date": "2026-12-24", "due_date": "2027-01-24", "customer_id": admin_id, "warehouse_id": wh_id,
        "items": [{"product_id": product_id, "quantity": 1, "unit_price": 50}]
    }))), "proposal 2").await;
    let p2_id = p2["data"]["id"].as_i64().unwrap();
    ok(app(), authed("DELETE", &format!("/api/v1/sales-proposals/{p2_id}"), &token, None), "proposal delete").await;
    ok(app(), authed("DELETE", &format!("/api/v1/warehouses/{wh2_id}"), &token, None), "warehouse delete").await;

    let audit: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM erp_audit_log WHERE action IN ('transfer.created','purchase-invoices.posted','sales-proposals.converted')")
        .fetch_one(&db.pool).await.unwrap();
    assert!(audit >= 3);

    db.cleanup().await;
}
