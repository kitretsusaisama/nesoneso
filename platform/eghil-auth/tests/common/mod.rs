//! Shared HTTP harness for native auth integration tests.

#![allow(dead_code)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use eghil_auth::{
    AuthAuditSink, AuthComponents, AuthConfig, AuthNotifier, AuthService, InMemoryAuditSink,
    InMemoryAuthStore, MemoryNotifier,
};
use eghil_foundation::TenantId;
use eghil_http::SessionMiddleware;
use eghil_identity::{
    CredentialStore, InMemoryCredentialStore, InMemoryMembershipStore, InMemoryPrincipalStore,
    MembershipStore, PrincipalStore,
};
use eghil_policy::PolicyEngine;
use eghil_session::{InMemorySessionStore, SessionManager, SessionPolicy};
use eghil_tokens::{InMemoryTokenStore, TokenService};
use serde_json::{json, Value};
use tower::ServiceExt;

pub const PASSWORD: &str = "Correct-horse-99!";
pub const PASSWORD_2: &str = "New-correct-horse-77!";
pub const DEV_TENANT: &str = "00000000-0000-0000-0000-0000000000d1";

pub struct Harness {
    pub service: AuthService,
    pub router: Router,
    pub tenant: TenantId,
    pub notifier: Arc<MemoryNotifier>,
    pub audit: Arc<InMemoryAuditSink>,
}

#[derive(Debug)]
pub struct Reply {
    pub status: StatusCode,
    pub body: Value,
    pub set_cookies: Vec<String>,
    pub headers: axum::http::HeaderMap,
}

impl Reply {
    pub fn data(&self) -> &Value {
        &self.body
    }
    pub fn error_code(&self) -> String {
        self.body["code"].as_str().unwrap_or("").to_string()
    }
    pub fn cookie_header(&self) -> Option<String> {
        self.set_cookies
            .iter()
            .find(|c| c.starts_with("eghil_session="))
            .map(|c| c.split(';').next().unwrap_or("").to_string())
    }
}

pub fn test_config() -> AuthConfig {
    let mut cfg = AuthConfig::default();
    cfg.issuer = "http://localhost:8180".into();
    cfg.base_url = "http://localhost:8180".into();
    cfg.rp_id = "localhost".into();
    cfg.rp_origin = "http://localhost:8180".into();
    cfg.expose_test_codes = true;
    cfg.lazy_registration = true;
    cfg.registration_open = true;
    cfg
}

pub fn harness_with(config: AuthConfig) -> Harness {
    let tenant = TenantId::from_uuid(uuid::Uuid::parse_str(DEV_TENANT).expect("static dev tenant"));
    let store = InMemoryAuthStore::shared();
    let principals: Arc<dyn PrincipalStore> = Arc::new(InMemoryPrincipalStore::new());
    let credentials: Arc<dyn CredentialStore> = Arc::new(InMemoryCredentialStore::new());
    let memberships: Arc<dyn MembershipStore> = Arc::new(InMemoryMembershipStore::new());
    let tokens = Arc::new(TokenService::new(Arc::new(InMemoryTokenStore::new())));
    let manager = Arc::new(SessionManager::new(
        InMemorySessionStore::shared(),
        SessionPolicy::default(),
        b"test-session-csrf-secret-32-bytes-min",
    ));
    let sessions = Arc::new(SessionMiddleware::new(
        manager,
        b"test-session-cookie-secret-32-bytes",
    ));
    let notifier = MemoryNotifier::shared();
    let audit = InMemoryAuditSink::shared();
    let mut components =
        AuthComponents::new(config, store, principals, credentials, memberships, tokens);
    components.sessions = Some(sessions);
    components.policy = Some(Arc::new(PolicyEngine::new()));
    components.granted_capabilities = vec!["demo.echo".to_string()];
    components.audit = Some(audit.clone() as Arc<dyn AuthAuditSink>);
    components.notifier = Some(notifier.clone() as Arc<dyn AuthNotifier>);
    components.default_tenant = Some(tenant);
    components.cache = Some(Arc::new(eghil_auth::AuthCache::default()));
    let service = AuthService::new(components).expect("auth service builds");
    let router = eghil_auth::routes::router(service.clone());
    Harness {
        service,
        router,
        tenant,
        notifier,
        audit,
    }
}

pub fn harness() -> Harness {
    harness_with(test_config())
}

pub async fn send(router: &Router, req: Request<Body>) -> Reply {
    let res = router.clone().oneshot(req).await.expect("request serves");
    let status = res.status();
    let headers = res.headers().clone();
    let set_cookies: Vec<String> = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_string)
        .collect();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let body: Value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Reply {
        status,
        body,
        set_cookies,
        headers,
    }
}

pub fn request(
    method: Method,
    uri: &str,
    body: Option<Value>,
    bearer: Option<&str>,
    cookie: Option<&str>,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    match body {
        Some(value) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(value.to_string()))
            .expect("request builds"),
        None => builder.body(Body::empty()).expect("request builds"),
    }
}

pub async fn post_json(router: &Router, uri: &str, body: Value) -> Reply {
    send(router, request(Method::POST, uri, Some(body), None, None)).await
}

pub async fn get_json(
    router: &Router,
    uri: &str,
    bearer: Option<&str>,
    cookie: Option<&str>,
) -> Reply {
    send(router, request(Method::GET, uri, None, bearer, cookie)).await
}

pub async fn register(h: &Harness, email: &str) -> Reply {
    post_json(
        &h.router,
        "/auth/register",
        json!({
            "email": email,
            "password": PASSWORD,
            "tenant": "dev",
        }),
    )
    .await
}

pub async fn login(h: &Harness, identifier: &str, password: &str) -> Reply {
    post_json(
        &h.router,
        "/auth/login",
        json!({
            "identifier": identifier,
            "password": password,
            "tenant": "dev",
            "device_id": "test-device",
            "ip_address": "198.51.100.7",
        }),
    )
    .await
}

/// Register + login and return the login response (access/refresh tokens + cookie).
pub async fn registered_and_logged_in(h: &Harness, email: &str) -> Reply {
    let reg = register(h, email).await;
    assert_eq!(reg.status, StatusCode::CREATED, "register: {:?}", reg.body);
    let login = login(h, email, PASSWORD).await;
    assert_eq!(login.status, StatusCode::OK, "login: {:?}", login.body);
    assert!(
        login.data()["access_token"].as_str().is_some(),
        "login issues access token: {:?}",
        login.body
    );
    login
}
