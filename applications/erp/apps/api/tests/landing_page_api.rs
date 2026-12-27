mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const LANDING_PERMISSIONS: &[&str] = &[
    "manage-landing-page",
    "view-landing-page",
    "edit-landing-page",
    "manage-marketplace-settings",
    "manage-custom-pages",
    "create-custom-pages",
    "edit-custom-pages",
    "delete-custom-pages",
    "view-custom-pages",
    "manage-newsletter-subscribers",
    "view-newsletter-subscribers",
    "edit-newsletter-subscribers",
    "delete-newsletter-subscribers",
    "export-newsletter-subscribers",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) {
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
             VALUES ('LandingPage', 'landing-page', $1, $1, 'web') \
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
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let response = app.oneshot(req).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, bytes.to_vec())
}

fn body_value(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or(Value::Null)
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
async fn landing_page_content_custom_pages_newsletter_and_permissions() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    seed_user(
        &db.pool,
        "landing-admin@example.test",
        "landing-admin",
        LANDING_PERMISSIONS,
    )
    .await;
    seed_user(
        &db.pool,
        "landing-viewer@example.test",
        "landing-viewer",
        &[],
    )
    .await;

    let plan_id: i64 = sqlx::query_scalar(
        "INSERT INTO plans (name, status, package_price_monthly, package_price_yearly) \
         VALUES ('Pro', true, 10.00, 100.00) RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (order_id, plan_id, price, payment_status) \
         VALUES ('ORD-1', $1, 10.00, 'pending')",
    )
    .bind(plan_id)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO add_ons (module, name, monthly_price, yearly_price, is_enable, for_admin, package_name, priority) \
         VALUES ('ProductService', 'Product Service', 5.00, 50.00, true, false, 'ProductService', 1)",
    )
    .execute(&db.pool)
    .await
    .unwrap();

    let state = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()));
    let app = || erp_api::router(erp_api::ApiState::from_erp_state(state.clone()));
    let admin_token = login(&app(), "landing-admin@example.test").await;

    let (status, _, bytes) = send(
        app(),
        authed(
            "PUT",
            "/api/v1/landing-page/settings",
            &admin_token,
            Some(json!({
                "company_name": "WorkDo Demo",
                "contact_email": "hello@example.test",
                "contact_phone": "+1-555-0100",
                "contact_address": "1 Demo Street",
                "config_sections": {
                    "sections": {
                        "hero": {"title": "Welcome", "image": "/storage/uploads/hero-banner.png"},
                        "gallery": {"images": ["/storage/uploads/g1.png", "/storage/uploads/g2.png"]}
                    }
                }
            })),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let settings = body_value(&bytes);
    assert_eq!(settings["data"]["company_name"], "WorkDo Demo");
    assert_eq!(
        settings["data"]["config_sections"]["sections"]["hero"]["image"],
        "hero-banner.png"
    );
    assert_eq!(
        settings["data"]["config_sections"]["sections"]["gallery"]["images"][0],
        "g1.png"
    );

    let (status, _, bytes) = send(
        app(),
        Request::builder()
            .uri("/api/v1/landing-page")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(
        body_value(&bytes)["data"]["settings"]["company_name"],
        "WorkDo Demo"
    );

    let (status, _, bytes) = send(
        app(),
        Request::builder()
            .uri("/api/v1/landing-page/pricing")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let pricing = body_value(&bytes);
    assert_eq!(pricing["data"]["plans"][0]["name"], "Pro");
    assert_eq!(pricing["data"]["plans"][0]["orders_count"], 1);
    assert_eq!(
        pricing["data"]["active_modules"][0]["package_name"],
        Value::Null
    );

    let (status, _, bytes) = send(
        app(),
        Request::builder()
            .uri("/api/v1/landing-page/marketplace/ProductService")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(
        body_value(&bytes)["data"]["package"]["module"],
        "ProductService"
    );

    let (status, _, _bytes) = send(
        app(),
        Request::builder()
            .uri("/api/v1/landing-page/marketplace/Missing")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, bytes) = send(
        app(),
        authed(
            "PUT",
            "/api/v1/landing-page/marketplace/settings",
            &admin_token,
            Some(json!({
                "module": "ProductService",
                "title": "Product Service Marketplace",
                "subtitle": "Manage items",
                "config_sections": {"sections": {"hero": {"image": "/uploads/market.png"}}}
            })),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(
        body_value(&bytes)["data"]["title"],
        "Product Service Marketplace"
    );

    let (status, _, bytes) = send(
        app(),
        authed(
            "GET",
            "/api/v1/landing-page/marketplace/settings?module=ProductService",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let marketplace_settings = body_value(&bytes);
    assert_eq!(
        marketplace_settings["data"]["selected_module"],
        "ProductService"
    );
    assert_eq!(
        marketplace_settings["data"]["settings"]["config_sections"]["sections"]["hero"]["image"],
        "market.png"
    );

    let (status, _, bytes) = send(
        app(),
        authed(
            "POST",
            "/api/v1/landing-page/custom-pages",
            &admin_token,
            Some(json!({
                "title": "About Us",
                "content": "<p>About the company</p>",
                "meta_title": "About",
                "meta_description": "About us page",
                "is_active": true
            })),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let page = body_value(&bytes);
    let page_id = page["data"]["id"].as_i64().unwrap();
    assert_eq!(page["data"]["slug"], "about-us");

    let (status, _, bytes) = send(
        app(),
        Request::builder()
            .uri("/api/v1/landing-page/pages/about-us")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(body_value(&bytes)["data"]["page"]["title"], "About Us");

    let (status, _, bytes) = send(
        app(),
        authed(
            "GET",
            "/api/v1/landing-page/custom-pages?title=about&sort=title&direction=asc",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(body_value(&bytes)["data"].as_array().unwrap().len(), 1);

    let (status, _, bytes) = send(
        app(),
        authed(
            "PUT",
            &format!("/api/v1/landing-page/custom-pages/{page_id}"),
            &admin_token,
            Some(json!({
                "title": "About Our Team",
                "slug": "about-team",
                "content": "<p>Updated</p>",
                "is_active": false
            })),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(body_value(&bytes)["data"]["slug"], "about-team");

    let (status, _, _) = send(
        app(),
        Request::builder()
            .uri("/api/v1/landing-page/pages/about-team")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let disabled_id: i64 = sqlx::query_scalar(
        "INSERT INTO custom_pages (title, slug, content, is_disabled) \
         VALUES ('Locked', 'locked', 'x', true) RETURNING id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, _, _) = send(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/landing-page/custom-pages/{disabled_id}"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _, _) = send(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/landing-page/custom-pages/{page_id}"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let subscribe_req = || {
        Request::builder()
            .method("POST")
            .uri("/api/v1/landing-page/newsletter/subscribe")
            .header("content-type", "application/json")
            .header("user-agent", "Mozilla/5.0 (Windows NT 10.0) Chrome/120.0")
            .body(Body::from(json!({"email": "sub@example.test"}).to_string()))
            .unwrap()
    };
    let (status, _, bytes) = send(app(), subscribe_req()).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let subscribed = body_value(&bytes);
    assert_eq!(
        subscribed["data"]["subscriber"]["email"],
        "sub@example.test"
    );
    assert_eq!(subscribed["data"]["subscriber"]["browser"], "Chrome");
    assert_eq!(subscribed["data"]["subscriber"]["os"], "Windows");
    assert_eq!(subscribed["data"]["subscriber"]["device"], "desktop");
    let subscriber_id = subscribed["data"]["subscriber"]["id"].as_i64().unwrap();

    let (status, headers, _) = send(app(), subscribe_req()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        headers.get("content-type").unwrap(),
        "application/problem+json"
    );

    let (status, _, bytes) = send(
        app(),
        authed(
            "GET",
            "/api/v1/landing-page/newsletter-subscribers?email=sub",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(body_value(&bytes)["data"].as_array().unwrap().len(), 1);

    let (status, headers, bytes) = send(
        app(),
        authed(
            "GET",
            "/api/v1/landing-page/newsletter-subscribers/export",
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/csv"));
    assert!(String::from_utf8_lossy(&bytes).contains("sub@example.test"));

    let (status, _, _) = send(
        app(),
        authed(
            "DELETE",
            &format!("/api/v1/landing-page/newsletter-subscribers/{subscriber_id}"),
            &admin_token,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let viewer_token = login(&app(), "landing-viewer@example.test").await;
    let (status, _, bytes) = send(
        app(),
        authed("GET", "/api/v1/landing-page/settings", &viewer_token, None),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "{}",
        String::from_utf8_lossy(&bytes)
    );

    db.cleanup().await;
}
