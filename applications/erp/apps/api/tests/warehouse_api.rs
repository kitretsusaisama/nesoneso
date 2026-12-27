mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::router;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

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
             VALUES ('core', 'warehouse', $1, $1, 'web') \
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

fn app(state: ErpState) -> Router {
    router(state)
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

#[tokio::test]
async fn warehouse_api_is_authenticated_tenant_scoped_idempotent_audited_and_outboxed() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let company_a = seed_user(
        &db.pool,
        "a@example.test",
        "role-a",
        &["warehouses.read", "warehouses.create"],
    )
    .await;
    let _company_b = seed_user(
        &db.pool,
        "b@example.test",
        "role-b",
        &["warehouses.read", "warehouses.create"],
    )
    .await;
    let _viewer_a = seed_user(
        &db.pool,
        "viewer@example.test",
        "role-viewer",
        &["warehouses.read"],
    )
    .await;
    let role = common::create_rls_role(&db.pool).await;
    let state =
        ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));

    let token_a = login(&app(state.clone()), "a@example.test").await;
    let create = json!({"name": "Main", "address": "1 Road", "city": "Pune", "zip_code": "411001"});
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-1")
        .header("content-type", "application/json")
        .body(Body::from(create.to_string()))
        .unwrap();
    let (status, _, body) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let warehouse_id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(body["data"]["created_by"].as_i64().unwrap(), company_a);

    // Same key + same body replays the exact stored response without duplicating rows.
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-1")
        .header("content-type", "application/json")
        .body(Body::from(create.to_string()))
        .unwrap();
    let (status, _, replay) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(replay["data"]["id"].as_i64().unwrap(), warehouse_id);

    // Same key + different body is a conflict.
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-1")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"name": "Other", "address": "x", "city": "y", "zip_code": "z"}).to_string(),
        ))
        .unwrap();
    let (status, headers, _) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        headers.get("content-type").unwrap(),
        "application/problem+json"
    );

    // Missing idempotency key and validation errors are RFC7807 422 responses.
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("content-type", "application/json")
        .body(Body::from(create.to_string()))
        .unwrap();
    let (status, headers, _) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        headers.get("content-type").unwrap(),
        "application/problem+json"
    );

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .header("idempotency-key", "warehouse-a-bad")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"name": "", "address": "", "city": "", "zip_code": ""}).to_string(),
        ))
        .unwrap();
    let (status, headers, body) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        headers.get("content-type").unwrap(),
        "application/problem+json"
    );
    assert!(body["meta"]["fields"]["name"].is_string());

    // Viewer in company A can read but cannot create.
    let viewer_token = login(&app(state.clone()), "viewer@example.test").await;
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {viewer_token}"))
        .header("idempotency-key", "warehouse-viewer")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"name": "Nope", "address": "x", "city": "y", "zip_code": "z"}).to_string(),
        ))
        .unwrap();
    let (status, _, _) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Company B cannot see company A's warehouse.
    let token_b = login(&app(state.clone()), "b@example.test").await;
    let req = Request::builder()
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_b}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body_b) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body_b["data"].as_array().unwrap().is_empty());

    let req = Request::builder()
        .uri("/api/v1/warehouses")
        .header("authorization", format!("Bearer {token_a}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body_a) = send(app(state.clone()), req).await;
    assert_eq!(status, StatusCode::OK);
    let items = body_a["data"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "Main");

    // Unauthenticated requests get problem+json 401.
    let req = Request::builder()
        .uri("/api/v1/warehouses")
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = send(app(state), req).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        headers.get("content-type").unwrap(),
        "application/problem+json"
    );

    // Exactly one row, one audit event, and one outbox event were persisted.
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM warehouses")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let audits: i64 =
        sqlx::query_scalar("SELECT count(*) FROM erp_audit_log WHERE action = 'warehouse.created'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let outbox: i64 =
        sqlx::query_scalar("SELECT count(*) FROM erp_outbox WHERE event = 'warehouse.created'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!((rows, audits, outbox), (1, 1, 1));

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
