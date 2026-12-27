mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use erp_core_platform::tenant::ensure_company_tenant;
use serde_json::{json, Value};
use tower::ServiceExt;

const PRODUCT_PERMISSIONS: &[&str] = &[
    "manage-product-service-item",
    "manage-any-product-service-item",
    "manage-own-product-service-item",
    "view-product-service-item",
    "create-product-service-item",
    "edit-product-service-item",
    "delete-product-service-item",
    "manage-stock",
    "create-stock",
    "manage-product-service-categories",
    "manage-any-product-service-categories",
    "manage-own-product-service-categories",
    "create-product-service-categories",
    "edit-product-service-categories",
    "delete-product-service-categories",
    "manage-product-service-taxes",
    "manage-any-product-service-taxes",
    "manage-own-product-service-taxes",
    "create-product-service-taxes",
    "edit-product-service-taxes",
    "delete-product-service-taxes",
    "manage-product-service-units",
    "manage-any-product-service-units",
    "manage-own-product-service-units",
    "create-product-service-units",
    "edit-product-service-units",
    "delete-product-service-units",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> (i64, i64) {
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
             VALUES ('ProductService', 'product-service', $1, $1, 'web') \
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
    (user_id, role_id)
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
    let response = app.oneshot(req).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, body)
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
async fn product_service_crud_stock_tenant_isolation_and_events() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let (company_a, _) = seed_user(
        &db.pool,
        "ps-a@example.test",
        "ps-role-a",
        PRODUCT_PERMISSIONS,
    )
    .await;
    let _ = seed_user(
        &db.pool,
        "ps-b@example.test",
        "ps-role-b",
        PRODUCT_PERMISSIONS,
    )
    .await;
    seed_user(
        &db.pool,
        "ps-viewer@example.test",
        "ps-role-viewer",
        &[
            "manage-product-service-item",
            "manage-any-product-service-item",
        ],
    )
    .await;
    let tenant_a = ensure_company_tenant(&db.pool, company_a).await.unwrap();
    let seed_pool = ErpTenantPool::from_pool(db.pool.clone());
    seed_pool
        .with_tenant(tenant_a, move |tx| {
            Box::pin(async move {
                sqlx::query(
                    "INSERT INTO warehouses (name, address, city, zip_code, created_by) \
                     VALUES ('Main warehouse', '1 Road', 'Pune', '411001', $1)",
                )
                .bind(company_a)
                .execute(&mut **tx)
                .await
                .map_err(|e| eghil_framework::AppError::persistence(e.to_string()))?;
                Ok(())
            })
        })
        .await
        .unwrap();
    let warehouse_id: i64 =
        sqlx::query_scalar("SELECT id FROM warehouses WHERE created_by = $1 ORDER BY id LIMIT 1")
            .bind(company_a)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let role = common::create_rls_role(&db.pool).await;
    let state =
        ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = || erp_api::router(erp_api::ApiState::from_erp_state(state.clone()));
    let token_a = login(&app(), "ps-a@example.test").await;

    let (status, _, category) = send(
        app(),
        authed(
            "POST",
            "/api/v1/product-service/item-categories",
            &token_a,
            Some(json!({"name": "Hardware", "color": "#112233"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{category}");
    let category_id = category["data"]["id"].as_i64().unwrap();

    let (status, _, tax) = send(
        app(),
        authed(
            "POST",
            "/api/v1/product-service/taxes",
            &token_a,
            Some(json!({"tax_name": "GST", "rate": 18})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{tax}");
    let tax_id = tax["data"]["id"].as_i64().unwrap();

    let (status, _, unit) = send(
        app(),
        authed(
            "POST",
            "/api/v1/product-service/units",
            &token_a,
            Some(json!({"unit_name": "Piece"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    let unit_id = unit["data"]["id"].as_i64().unwrap();

    let item_body = json!({
        "name": "Laptop",
        "sku": "LAP-001",
        "tax_ids": [tax_id],
        "category_id": category_id,
        "description": "Portable computer",
        "long_description": "A long description",
        "sale_price": 55000.50,
        "purchase_price": 45000.25,
        "unit": unit_id.to_string(),
        "quantity": 5,
        "warehouse_id": warehouse_id,
        "type": "product",
        "image": "/uploads/laptop.png",
        "images": ["/uploads/a.png", "/uploads/b.png"]
    });
    let (status, _, created) = send(
        app(),
        authed(
            "POST",
            "/api/v1/product-service/items",
            &token_a,
            Some(item_body.clone()),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let item_id = created["data"]["id"].as_i64().unwrap();
    assert_eq!(created["data"]["name"], "Laptop");
    assert_eq!(created["data"]["category_name"], "Hardware");
    assert_eq!(created["data"]["unit_name"], "Piece");
    assert_eq!(created["data"]["total_quantity"], 5.0);
    assert_eq!(created["data"]["image"], "laptop.png");

    let (status, _, listed) = send(
        app(),
        authed(
            "GET",
            "/api/v1/product-service/items?name=lap&type=product&is_active=1",
            &token_a,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["data"].as_array().unwrap().len(), 1);
    assert_eq!(listed["meta"]["total"], 1);

    let (status, _, shown) = send(
        app(),
        authed(
            "GET",
            &format!("/api/v1/product-service/items/{item_id}"),
            &token_a,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["data"]["taxes"].as_array().unwrap().len(), 1);
    assert_eq!(shown["data"]["warehouse_stocks"][0]["quantity"], 5.0);

    let (status, _, adjusted) = send(
        app(),
        authed(
            "POST",
            "/api/v1/product-service/stock",
            &token_a,
            Some(json!({"product_id": item_id, "warehouse_id": warehouse_id, "quantity": 3})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{adjusted}");
    assert_eq!(adjusted["data"]["quantity"], 8.0);

    let (status, _, stock_list) = send(
        app(),
        authed(
            "GET",
            "/api/v1/product-service/stock?sku=LAP",
            &token_a,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stock_list}");
    assert_eq!(stock_list["data"][0]["total_quantity"], 8.0);

    let mut updated_body = item_body.clone();
    updated_body["sale_price"] = json!(56000.0);
    let (status, _, updated) = send(
        app(),
        authed(
            "PUT",
            &format!("/api/v1/product-service/items/{item_id}"),
            &token_a,
            Some(updated_body),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["data"]["sale_price"], 56000.0);

    let (status, _, updated_tax) = send(
        app(),
        authed(
            "PUT",
            &format!("/api/v1/product-service/taxes/{tax_id}"),
            &token_a,
            Some(json!({"tax_name": "GST 2", "rate": 12})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated_tax}");
    assert_eq!(updated_tax["data"]["rate"], 12.0);

    let (status, _, deleted_unit) = send(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/product-service/units/{}", unit_id + 999),
            &token_a,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{deleted_unit}");

    // Company B sees no company A catalog rows through RLS.
    let token_b = login(&app(), "ps-b@example.test").await;
    let (status, _, b_items) = send(
        app(),
        authed("GET", "/api/v1/product-service/items", &token_b, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{b_items}");
    assert!(b_items["data"].as_array().unwrap().is_empty());
    let (status, _, b_categories) = send(
        app(),
        authed(
            "GET",
            "/api/v1/product-service/item-categories",
            &token_b,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(b_categories["data"].as_array().unwrap().is_empty());

    // Viewer lacks create permission.
    let viewer_token = login(&app(), "ps-viewer@example.test").await;
    let (status, _, denied) = send(
        app(),
        authed(
            "POST",
            "/api/v1/product-service/items",
            &viewer_token,
            Some(item_body),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");

    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM erp_audit_log WHERE action LIKE 'product-service.%'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let outbox: i64 =
        sqlx::query_scalar("SELECT count(*) FROM erp_outbox WHERE event LIKE 'product-service.%'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(audits >= 6, "audits={audits}");
    assert_eq!(audits, outbox);

    let (status, _, deleted) = send(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/product-service/items/{item_id}"),
            &token_a,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    let stocks: i64 =
        sqlx::query_scalar("SELECT count(*) FROM warehouse_stocks WHERE product_id = $1")
            .bind(item_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(stocks, 0);

    if role.starts_with("erp_rls_") {
        sqlx::query(&format!("DROP OWNED BY \"{role}\""))
            .execute(&db.pool)
            .await
            .unwrap();
        sqlx::query(&format!("DROP ROLE \"{role}\""))
            .execute(&db.pool)
            .await
            .unwrap();
    }
    db.cleanup().await;
}
