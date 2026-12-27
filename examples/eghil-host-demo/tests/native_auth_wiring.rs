//! Smoke test for the native eghil-auth wiring in the host demo: the real
//! AppState + auth_routes::router surfaces `/v1/auth/*` and `/v1/scim/v2/*`.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;

struct App {
    router: axum::Router,
}

fn app() -> App {
    let dir = std::env::temp_dir().join(format!("eghil-demo-native-auth-{}", uuid::Uuid::now_v7()));
    let (state, _graph, _store) = eghil_demo::build_app_state(&dir, true, true);
    let router = eghil_demo::routes::router(state.clone())
        .merge(eghil_demo::auth_routes::router(state.clone()));
    let router = state
        .sessions
        .as_ref()
        .expect("sessions enabled")
        .as_ref()
        .clone()
        .apply(router);
    App { router }
}

async fn send(app: &App, req: Request<Body>) -> (StatusCode, Value, Vec<String>) {
    let res = app
        .router
        .clone()
        .oneshot(req)
        .await
        .expect("request serves");
    let status = res.status();
    let cookies: Vec<String> = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .map(str::to_string)
        .collect();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, body, cookies)
}

fn json_req(method: Method, uri: &str, body: Value, bearer: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if body.is_null() {
        builder.body(Body::empty()).unwrap()
    } else {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }
}

#[tokio::test]
async fn native_auth_routes_are_mounted_under_v1_and_share_host_identity() {
    let app = app();

    let health = send(
        &app,
        json_req(Method::GET, "/v1/auth/health", Value::Null, None),
    )
    .await;
    assert_eq!(health.0, StatusCode::OK, "{}", health.1);
    assert_eq!(health.1["status"], "ok");

    let discovery = send(
        &app,
        json_req(
            Method::GET,
            "/v1/.well-known/openid-configuration",
            Value::Null,
            None,
        ),
    )
    .await;
    assert_eq!(discovery.0, StatusCode::OK, "{}", discovery.1);
    assert_eq!(discovery.1["issuer"], "http://localhost:8180");
    assert_eq!(
        discovery.1["authorization_endpoint"],
        "http://localhost:8180/v1/auth/authorize"
    );
    assert_eq!(
        discovery.1["token_endpoint"],
        "http://localhost:8180/v1/auth/token"
    );

    let registered = send(
        &app,
        json_req(
            Method::POST,
            "/v1/auth/register",
            json!({
                "email": "wired@example.test",
                "password": "Correct-horse-99!",
                "tenant": "dev"
            }),
            None,
        ),
    )
    .await;
    assert_eq!(registered.0, StatusCode::CREATED, "{}", registered.1);
    let principal_id = registered.1["user_id"]
        .as_str()
        .expect("principal id")
        .to_string();

    let logged_in = send(
        &app,
        json_req(
            Method::POST,
            "/v1/auth/login",
            json!({
                "identifier": "wired@example.test",
                "password": "Correct-horse-99!",
                "tenant": "dev"
            }),
            None,
        ),
    )
    .await;
    assert_eq!(logged_in.0, StatusCode::OK, "{}", logged_in.1);
    let access = logged_in.1["access_token"]
        .as_str()
        .expect("access token")
        .to_string();
    assert!(
        !logged_in.2.is_empty(),
        "native login sets a session cookie"
    );

    let me = send(
        &app,
        json_req(Method::GET, "/v1/auth/me", Value::Null, Some(&access)),
    )
    .await;
    assert_eq!(me.0, StatusCode::OK, "{}", me.1);
    assert_eq!(me.1["id"], principal_id);
    assert_eq!(me.1["email"], "wired@example.test");

    // The legacy host auth surface still answers independently at /auth/*.
    let legacy = send(&app, json_req(Method::GET, "/auth/me", Value::Null, None)).await;
    assert_eq!(legacy.0, StatusCode::UNAUTHORIZED, "{}", legacy.1);

    // Native SCIM endpoints are mounted with the same tenant.
    let scim_unauth = send(
        &app,
        json_req(
            Method::GET,
            "/v1/scim/v2/ServiceProviderConfig",
            Value::Null,
            None,
        ),
    )
    .await;
    assert_eq!(scim_unauth.0, StatusCode::UNAUTHORIZED, "{}", scim_unauth.1);
}
