mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::auth_http::auth_router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::Value;
use tower::ServiceExt;

async fn seed_admin(pool: &sqlx::PgPool) {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") \
         VALUES ('Admin', 'admin@example.test', $1, 'company') RETURNING id",
    )
    .bind(hash)
    .fetch_one(pool)
    .await
    .unwrap();
    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) VALUES ('admin', 'Admin', 'web', true) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let perm_id: i64 = sqlx::query_scalar(
        "INSERT INTO permissions (add_on, module, label, name, guard_name) \
         VALUES ('core', 'warehouse', 'Read', 'warehouses.read', 'web') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2)")
        .bind(perm_id)
        .bind(role_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO model_has_roles (role_id, model_type, model_id) \
         VALUES ($1, 'App\\Models\\User', $2)",
    )
    .bind(role_id)
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
}

fn app(state: ErpState) -> Router {
    auth_router(state)
}

#[tokio::test]
async fn login_me_logout_round_trip_and_problem_json_errors() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    seed_admin(&db.pool).await;
    let state = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()));

    let login_body = serde_json::json!({"email": "admin@example.test", "password": "password123"});
    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(login_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let token = body["data"]["token"].as_str().unwrap().to_string();

    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(body["data"]["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "warehouses.read"));

    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/logout")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app(state.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/problem+json"
    );

    let response = app(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({"email": "admin@example.test", "password": "wrong"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/problem+json"
    );

    db.cleanup().await;
}
