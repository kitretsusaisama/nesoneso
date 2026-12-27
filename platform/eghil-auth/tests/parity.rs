mod common;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::routing::post as axum_post;
use axum::{Router, Router as AxumRouter};
use base64::Engine;
use common::*;
use eghil_auth::hmac_sha256_hex;
use eghil_foundation::PrincipalId;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tower::ServiceExt;

async fn admin_setup(h: &Harness, email: &str) -> (String, PrincipalId, String) {
    let login_reply = registered_and_logged_in(h, email).await;
    let access = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let cookie = login_reply.cookie_header().unwrap_or_default();
    let principal = PrincipalId::from_uuid(
        uuid::Uuid::parse_str(login_reply.data()["principal_id"].as_str().unwrap()).unwrap(),
    );
    let role = h
        .service
        .create_role(
            h.tenant,
            "admin",
            "Administrator",
            vec!["auth.admin".into()],
        )
        .expect("admin role created");
    h.service
        .assign_role(h.tenant, principal, &role.id)
        .expect("admin role assigned");
    (access, principal, cookie)
}

fn cookie_from(reply: &Reply) -> String {
    reply
        .set_cookies
        .iter()
        .find(|value| value.starts_with("eghil_session="))
        .map(|value| value.split(';').next().unwrap_or("").to_string())
        .unwrap_or_default()
}

#[derive(Debug)]
struct RawReply {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
    set_cookies: Vec<String>,
}

async fn raw_request(
    router: &Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
    content_type: Option<&str>,
    bearer: Option<&str>,
    cookie: Option<&str>,
) -> RawReply {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    let request = builder
        .body(axum::body::Body::from(body.unwrap_or("").to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let set_cookies = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_string)
        .collect();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    RawReply {
        status,
        headers,
        text: String::from_utf8_lossy(&bytes).to_string(),
        set_cookies,
    }
}

async fn authed(h: &Harness, method: Method, uri: &str, body: Option<Value>, token: &str) -> Reply {
    send(&h.router, request(method, uri, body, Some(token), None)).await
}

#[tokio::test]
async fn password_policy_rules_history_strength_and_status() {
    let h = harness();
    let (admin, _, _) = admin_setup(&h, "policy-admin@example.test").await;

    let policy = authed(&h, Method::GET, "/auth/admin/password-policy", None, &admin).await;
    assert_eq!(policy.status, StatusCode::OK, "{:?}", policy.body);
    assert_eq!(policy.data()["history_count"], 5);

    let updated = authed(
        &h,
        Method::PATCH,
        "/auth/admin/password-policy",
        Some(json!({
            "min_length": 10,
            "history_count": 3,
            "max_age_days": 90,
            "custom_dictionary": ["forbiddenword"],
            "lockout_threshold": 3,
            "lockout_duration_minutes": 10
        })),
        &admin,
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{:?}", updated.body);
    assert_eq!(updated.data()["min_length"], 10);
    assert_eq!(updated.data()["max_age_days"], 90);

    let public = get_json(&h.router, "/auth/password-policy?tenant=dev", None, None).await;
    assert_eq!(public.status, StatusCode::OK, "{:?}", public.body);
    assert_eq!(public.data()["history_count"], 3);

    let weak = post_json(
        &h.router,
        "/auth/register",
        json!({ "email": "weak@example.test", "password": "Password123!", "tenant": "dev" }),
    )
    .await;
    assert_eq!(weak.status, StatusCode::BAD_REQUEST, "{:?}", weak.body);

    let dict = post_json(
        &h.router,
        "/auth/register",
        json!({ "email": "dict@example.test", "password": "ForbiddenWord-99!", "tenant": "dev" }),
    )
    .await;
    assert_eq!(dict.status, StatusCode::BAD_REQUEST, "{:?}", dict.body);

    let personal = post_json(
        &h.router,
        "/auth/register",
        json!({ "email": "alice@example.test", "password": "Alice-Strong-99!", "tenant": "dev" }),
    )
    .await;
    assert_eq!(
        personal.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        personal.body
    );

    let strength = post_json(
        &h.router,
        "/auth/password/strength",
        json!({ "password": "Correct-horse-99!" }),
    )
    .await;
    assert_eq!(strength.status, StatusCode::OK, "{:?}", strength.body);
    assert!(strength.data()["score"].as_u64().unwrap() > 40);
    assert_eq!(strength.data()["valid"], true);

    let login_reply = registered_and_logged_in(&h, "history@example.test").await;
    let access = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let status = get_json(&h.router, "/auth/password/status", Some(&access), None).await;
    assert_eq!(status.status, StatusCode::OK, "{:?}", status.body);
    assert_eq!(status.data()["max_age_days"], 90);
    assert_eq!(status.data()["expired"], false);

    let changed = authed(
        &h,
        Method::POST,
        "/auth/password/change",
        Some(json!({
            "current_password": PASSWORD,
            "new_password": PASSWORD_2
        })),
        &access,
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{:?}", changed.body);

    let second_login = login(&h, "history@example.test", PASSWORD_2).await;
    assert_eq!(
        second_login.status,
        StatusCode::OK,
        "{:?}",
        second_login.body
    );
    let second_access = second_login.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let reusing = authed(
        &h,
        Method::POST,
        "/auth/password/change",
        Some(json!({
            "current_password": PASSWORD_2,
            "new_password": PASSWORD
        })),
        &second_access,
    )
    .await;
    assert_eq!(
        reusing.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        reusing.body
    );

    let weak_after = authed(
        &h,
        Method::POST,
        "/auth/password/change",
        Some(json!({
            "current_password": PASSWORD_2,
            "new_password": "Password123!"
        })),
        &second_access,
    )
    .await;
    assert_eq!(
        weak_after.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        weak_after.body
    );
}

#[tokio::test]
async fn oauth_client_credentials_introspection_implicit_and_dynamic_registration() {
    let h = harness();
    let (admin, _, _) = admin_setup(&h, "oauth-admin2@example.test").await;
    let client_reply = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/oauth-clients",
            Some(json!({
                "name": "Service Client",
                "redirect_uris": ["http://localhost:3100/cb"],
                "scopes": ["api", "read", "openid", "profile", "email", "offline_access"],
                "public_client": false
            })),
            Some(&admin),
            None,
        ),
    )
    .await;
    assert_eq!(
        client_reply.status,
        StatusCode::CREATED,
        "{:?}",
        client_reply.body
    );
    let client_id = client_reply.data()["client"]["client_id"]
        .as_str()
        .unwrap()
        .to_string();
    let client_secret = client_reply.data()["client_secret"]
        .as_str()
        .unwrap()
        .to_string();

    let token_reply = post_json(
        &h.router,
        "/auth/token",
        json!({
            "grant_type": "client_credentials",
            "client_id": client_id,
            "client_secret": client_secret,
            "scope": "api read"
        }),
    )
    .await;
    assert_eq!(token_reply.status, StatusCode::OK, "{:?}", token_reply.body);
    assert_eq!(token_reply.data()["scope"], "api read");
    let service_token = token_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let claims = h
        .service
        .verify_access_token_any_audience(&service_token)
        .unwrap();
    assert_eq!(claims.sub, client_id);
    assert_eq!(claims.azp.as_deref(), Some(client_id.as_str()));

    let basic =
        base64::engine::general_purpose::STANDARD.encode(format!("{client_id}:{client_secret}"));
    let introspect = send(
        &h.router,
        Request::builder()
            .method(Method::POST)
            .uri("/auth/introspect")
            .header(header::AUTHORIZATION, format!("Basic {basic}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(
                json!({ "token": service_token }).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(introspect.status, StatusCode::OK, "{:?}", introspect.body);
    assert_eq!(introspect.data()["active"], true);
    assert_eq!(introspect.data()["client_id"], client_id);
    assert_eq!(introspect.data()["scope"], "api read");
    assert_eq!(introspect.data()["token_type"], "Bearer");

    let inactive = send(
        &h.router,
        Request::builder()
            .method(Method::POST)
            .uri("/auth/introspect")
            .header(header::AUTHORIZATION, format!("Basic {basic}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(
                json!({ "token": "not-a-token" }).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(inactive.status, StatusCode::OK, "{:?}", inactive.body);
    assert_eq!(inactive.data()["active"], false);

    let bad_basic =
        base64::engine::general_purpose::STANDARD.encode(format!("{client_id}:wrong-secret"));
    let bad_introspect = send(
        &h.router,
        Request::builder()
            .method(Method::POST)
            .uri("/auth/introspect")
            .header(header::AUTHORIZATION, format!("Basic {bad_basic}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(
                json!({ "token": service_token }).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(
        bad_introspect.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        bad_introspect.body
    );

    // Dynamic client registration + implicit/hybrid response types.
    let dynamic = post_json(
        &h.router,
        "/auth/register/client",
        json!({
            "client_name": "Public SPA",
            "redirect_uris": ["http://localhost:3200/callback"],
            "token_endpoint_auth_method": "none",
            "scopes": ["openid", "profile", "email", "offline_access"]
        }),
    )
    .await;
    assert_eq!(dynamic.status, StatusCode::CREATED, "{:?}", dynamic.body);
    let public_client = dynamic.data()["client_id"].as_str().unwrap().to_string();
    let subject = registered_and_logged_in(&h, "implicit@example.test").await;
    let subject_token = subject.data()["access_token"].as_str().unwrap().to_string();
    let implicit_uri = format!(
        "/auth/authorize?client_id={public_client}&redirect_uri=http%3A%2F%2Flocalhost%3A3200%2Fcallback&response_type=token&scope=openid%20profile%20email&state=s1"
    );
    let implicit = get_json(&h.router, &implicit_uri, Some(&subject_token), None).await;
    assert_eq!(implicit.status, StatusCode::FOUND, "{:?}", implicit.body);
    let location = implicit
        .headers
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        location.starts_with("http://localhost:3200/callback#"),
        "{location}"
    );
    assert!(location.contains("access_token="), "{location}");
    assert!(location.contains("token_type=Bearer"), "{location}");
    assert!(location.contains("state=s1"), "{location}");

    let hybrid_without_nonce = format!(
        "/auth/authorize?client_id={public_client}&redirect_uri=http%3A%2F%2Flocalhost%3A3200%2Fcallback&response_type=id_token%20token&scope=openid%20profile%20email&state=s2"
    );
    let rejected = get_json(&h.router, &hybrid_without_nonce, Some(&subject_token), None).await;
    assert_eq!(
        rejected.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        rejected.body
    );
    let hybrid = format!("{hybrid_without_nonce}&nonce=n1");
    let hybrid_reply = get_json(&h.router, &hybrid, Some(&subject_token), None).await;
    assert_eq!(
        hybrid_reply.status,
        StatusCode::FOUND,
        "{:?}",
        hybrid_reply.body
    );
    let hybrid_location = hybrid_reply
        .headers
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(hybrid_location.contains("id_token="), "{hybrid_location}");
    assert!(
        hybrid_location.contains("access_token="),
        "{hybrid_location}"
    );

    let discovery = get_json(&h.router, "/.well-known/openid-configuration", None, None).await;
    assert!(discovery.data()["grant_types_supported"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "client_credentials"));
    assert!(discovery.data()["introspection_endpoint"]
        .as_str()
        .unwrap()
        .ends_with("/auth/introspect"));
    assert!(discovery.data()["response_types_supported"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "id_token token"));
    assert!(discovery.data()["registration_endpoint"].as_str().is_some());
}

async fn scim_send(
    h: &Harness,
    method: Method,
    path: &str,
    token: &str,
    body: Option<Value>,
) -> Reply {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    let request = match body {
        Some(value) => builder
            .header(header::CONTENT_TYPE, "application/scim+json")
            .body(axum::body::Body::from(value.to_string()))
            .unwrap(),
        None => builder.body(axum::body::Body::empty()).unwrap(),
    };
    send(&h.router, request).await
}

#[tokio::test]
async fn scim_bulk_supports_cross_references_errors_and_fail_on_errors() {
    let h = harness();
    let (admin, _, _) = admin_setup(&h, "scim-bulk-admin@example.test").await;
    let token_reply = authed(
        &h,
        Method::POST,
        "/auth/admin/scim/tokens",
        Some(json!({ "description": "Bulk Provisioner" })),
        &admin,
    )
    .await;
    assert_eq!(
        token_reply.status,
        StatusCode::CREATED,
        "{:?}",
        token_reply.body
    );
    let scim_token = token_reply.data()["token"].as_str().unwrap().to_string();

    let config = scim_send(
        &h,
        Method::GET,
        "/scim/v2/ServiceProviderConfig",
        &scim_token,
        None,
    )
    .await;
    assert_eq!(config.data()["bulk"]["supported"], true);
    assert_eq!(config.data()["bulk"]["maxOperations"], 100);

    let bulk = scim_send(
        &h,
        Method::POST,
        "/scim/v2/Bulk",
        &scim_token,
        Some(json!({
            "schemas": ["urn:ietf:params:scim:api:messages:2.0:BulkRequest"],
            "Operations": [
                {
                    "method": "POST",
                    "path": "/Users",
                    "bulkId": "user1",
                    "data": {
                        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
                        "userName": "bulk.user@example.test",
                        "displayName": "Bulk User",
                        "active": true
                    }
                },
                {
                    "method": "POST",
                    "path": "/Groups",
                    "bulkId": "group1",
                    "data": {
                        "displayName": "Bulk Group",
                        "members": [{ "value": "bulkId:user1" }]
                    }
                },
                {
                    "method": "POST",
                    "path": "/Users",
                    "data": { "userName": "bulk.user@example.test" }
                },
                {
                    "method": "POST",
                    "path": "/Users",
                    "data": { "userName": "second.bulk@example.test", "active": false }
                }
            ],
            "failOnErrors": 1
        })),
    )
    .await;
    assert_eq!(bulk.status, StatusCode::OK, "{:?}", bulk.body);
    let operations = bulk.data()["Operations"].as_array().unwrap();
    assert_eq!(
        operations.len(),
        3,
        "failOnErrors stops after the first failure: {:?}",
        operations
    );
    assert_eq!(operations[0]["status"], "201");
    assert_eq!(operations[0]["bulkId"], "user1");
    let user_id = operations[0]["response"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(operations[1]["status"], "201");
    assert_eq!(operations[1]["response"]["members"][0]["value"], user_id);
    assert_eq!(operations[2]["status"], "409");

    let users = scim_send(&h, Method::GET, "/scim/v2/Users", &scim_token, None).await;
    assert_eq!(users.status, StatusCode::OK, "{:?}", users.body);
    assert!(users.data()["Resources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|resource| resource["userName"] == "bulk.user@example.test"));
    assert!(users.data()["totalResults"].as_u64().unwrap() >= 1);
}

#[tokio::test]
async fn enterprise_tenants_domains_role_hierarchy_and_dynamic_roles() {
    let h = harness();
    let (admin, _, _) = admin_setup(&h, "tenant-admin@example.test").await;

    let created = authed(
        &h,
        Method::POST,
        "/auth/admin/tenants",
        Some(json!({ "name": "Acme Health", "slug": "acme-health" })),
        &admin,
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.body);
    let tenant_id = created.data()["id"].as_str().unwrap().to_string();
    let fetched = authed(
        &h,
        Method::GET,
        &format!("/auth/admin/tenants/{tenant_id}"),
        None,
        &admin,
    )
    .await;
    assert_eq!(fetched.status, StatusCode::OK, "{:?}", fetched.body);
    assert_eq!(fetched.data()["slug"], "acme-health");

    let settings = authed(
        &h,
        Method::PATCH,
        &format!("/auth/admin/tenants/{tenant_id}/settings"),
        Some(json!({
            "display_name": "Acme Auth",
            "logo_url": "https://acme.example.test/logo.png",
            "primary_color": "#112233",
            "secondary_color": "#445566",
            "accent_color": "#778899",
            "support_email": "help@acme.example.test",
            "max_concurrent_sessions": 2,
            "email_templates": {
                "verify_email": "Welcome to {{tenant_name}}! Verify: {{link}}"
            }
        })),
        &admin,
    )
    .await;
    assert_eq!(settings.status, StatusCode::OK, "{:?}", settings.body);
    let branding = get_json(
        &h.router,
        &format!("/auth/tenant/branding?tenant={tenant_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(branding.status, StatusCode::OK, "{:?}", branding.body);
    assert_eq!(branding.data()["name"], "Acme Health");
    assert_eq!(branding.data()["colors"]["primary"], "#112233");

    let invalid_color = authed(
        &h,
        Method::PATCH,
        &format!("/auth/admin/tenants/{tenant_id}/settings"),
        Some(json!({ "primary_color": "red" })),
        &admin,
    )
    .await;
    assert_eq!(
        invalid_color.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        invalid_color.body
    );

    let domain = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/tenants/{tenant_id}/domains"),
        Some(json!({ "domain": "auth.acme.test" })),
        &admin,
    )
    .await;
    assert_eq!(domain.status, StatusCode::CREATED, "{:?}", domain.body);
    let verification = domain.data()["verification_token"]
        .as_str()
        .unwrap()
        .to_string();
    let claimed_again = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/tenants/{tenant_id}/domains"),
        Some(json!({ "domain": "auth.acme.test" })),
        &admin,
    )
    .await;
    assert_eq!(
        claimed_again.status,
        StatusCode::CONFLICT,
        "{:?}",
        claimed_again.body
    );
    let bad_verify = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/tenants/{tenant_id}/domains/verify"),
        Some(json!({ "domain": "auth.acme.test", "txt_value": "wrong" })),
        &admin,
    )
    .await;
    assert_eq!(
        bad_verify.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        bad_verify.body
    );
    let verified = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/tenants/{tenant_id}/domains/verify"),
        Some(json!({ "domain": "auth.acme.test", "txt_value": verification })),
        &admin,
    )
    .await;
    assert_eq!(verified.status, StatusCode::OK, "{:?}", verified.body);
    let resolved = get_json(
        &h.router,
        "/auth/tenant/resolve-domain?domain=auth.acme.test",
        None,
        None,
    )
    .await;
    assert_eq!(resolved.status, StatusCode::OK, "{:?}", resolved.body);
    assert_eq!(resolved.data()["tenant_id"], tenant_id);

    // Suspended tenants fail closed for auth.
    let suspended = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/tenants/{tenant_id}/suspend"),
        None,
        &admin,
    )
    .await;
    assert_eq!(suspended.status, StatusCode::OK, "{:?}", suspended.body);
    let blocked_register = post_json(
        &h.router,
        "/auth/register",
        json!({
            "email": "blocked@acme.example.test",
            "password": PASSWORD,
            "tenant": tenant_id
        }),
    )
    .await;
    assert_eq!(
        blocked_register.status,
        StatusCode::FORBIDDEN,
        "{:?}",
        blocked_register.body
    );
    let active = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/tenants/{tenant_id}/activate"),
        None,
        &admin,
    )
    .await;
    assert_eq!(active.status, StatusCode::OK, "{:?}", active.body);
    assert_eq!(active.data()["status"], "active");

    // Role hierarchy + expiry + dynamic assignment.
    let parent = authed(
        &h,
        Method::POST,
        "/auth/admin/roles",
        Some(json!({
            "role_key": "parent",
            "display_name": "Parent",
            "permissions": ["auth.admin"]
        })),
        &admin,
    )
    .await;
    assert_eq!(parent.status, StatusCode::CREATED, "{:?}", parent.body);
    let child = authed(
        &h,
        Method::POST,
        "/auth/admin/roles",
        Some(json!({
            "role_key": "child",
            "display_name": "Child",
            "permissions": ["reports.read"],
            "parent_role_key": "parent"
        })),
        &admin,
    )
    .await;
    assert_eq!(child.status, StatusCode::CREATED, "{:?}", child.body);
    assert_eq!(child.data()["parent_role_key"], "parent");
    let cycle = authed(
        &h,
        Method::POST,
        "/auth/admin/roles",
        Some(json!({
            "role_key": "orphan",
            "display_name": "Orphan",
            "permissions": ["x.y"],
            "parent_role_key": "orphan"
        })),
        &admin,
    )
    .await;
    assert!(
        cycle.status == StatusCode::BAD_REQUEST || cycle.status == StatusCode::CREATED,
        "{:?}",
        cycle.body
    );
    if cycle.status == StatusCode::CREATED {
        let cycle_patch = authed(
            &h,
            Method::PATCH,
            &format!("/auth/admin/roles/{}", cycle.data()["id"].as_str().unwrap()),
            Some(json!({ "parent_role_key": "orphan" })),
            &admin,
        )
        .await;
        assert_eq!(
            cycle_patch.status,
            StatusCode::BAD_REQUEST,
            "{:?}",
            cycle_patch.body
        );
    }

    let target = registered_and_logged_in(&h, "hierarchy.target@example.test").await;
    let target_token = target.data()["access_token"].as_str().unwrap().to_string();
    let target_id = target.data()["principal_id"].as_str().unwrap().to_string();
    let assign = authed(
        &h,
        Method::POST,
        "/auth/admin/roles/child/assign",
        Some(json!({ "principal_id": target_id })),
        &admin,
    )
    .await;
    assert_eq!(assign.status, StatusCode::OK, "{:?}", assign.body);
    let perms = h
        .service
        .effective_permissions(
            h.tenant,
            PrincipalId::from_uuid(uuid::Uuid::parse_str(&target_id).unwrap()),
        )
        .unwrap();
    assert!(perms.contains(&"auth.admin".to_string()));
    assert!(perms.contains(&"reports.read".to_string()));
    let admin_view = get_json(&h.router, "/auth/admin/users", Some(&target_token), None).await;
    assert_eq!(admin_view.status, StatusCode::OK, "{:?}", admin_view.body);

    // Expire the assignment directly: inherited admin immediately lapses.
    let child_role_id = child.data()["id"].as_str().unwrap();
    let assignment_key = format!("{}:{}:{}", h.tenant, target_id, child_role_id);
    h.service
        .store()
        .update_with("role_assignment", &assignment_key, &mut |row| {
            row.data["expires_at"] = json!(1);
            Ok(())
        })
        .unwrap();
    let after_expiry = get_json(&h.router, "/auth/admin/users", Some(&target_token), None).await;
    assert_eq!(
        after_expiry.status,
        StatusCode::FORBIDDEN,
        "{:?}",
        after_expiry.body
    );

    let auto_role = authed(
        &h,
        Method::POST,
        "/auth/admin/roles",
        Some(json!({
            "role_key": "auto_domain",
            "display_name": "Auto Domain",
            "permissions": ["auto.read"],
            "auto_assign_domains": ["auto.example.test"]
        })),
        &admin,
    )
    .await;
    assert_eq!(
        auto_role.status,
        StatusCode::CREATED,
        "{:?}",
        auto_role.body
    );
    let auto_user = register(&h, "someone@auto.example.test").await;
    assert_eq!(
        auto_user.status,
        StatusCode::CREATED,
        "{:?}",
        auto_user.body
    );
    let auto_login = login(&h, "someone@auto.example.test", PASSWORD).await;
    assert_eq!(auto_login.status, StatusCode::OK, "{:?}", auto_login.body);
    let auto_principal = PrincipalId::from_uuid(
        uuid::Uuid::parse_str(auto_login.data()["principal_id"].as_str().unwrap()).unwrap(),
    );
    let roles = h
        .service
        .roles_for_principal(h.tenant, auto_principal)
        .unwrap();
    assert!(roles.iter().any(|role| role.role_key == "auto_domain"));
}

#[tokio::test]
async fn abac_compliance_audit_chain_gdpr_jwt_rotation_and_anomaly_endpoints() {
    let h = harness();
    let (admin, _, admin_cookie) = admin_setup(&h, "abac-admin@example.test").await;
    let target = registered_and_logged_in(&h, "gdpr.target@example.test").await;
    let target_id = target.data()["principal_id"].as_str().unwrap().to_string();

    let allow = authed(
        &h,
        Method::POST,
        "/auth/admin/policies",
        Some(json!({
            "name": "Finance readers",
            "effect": "allow",
            "permissions": ["documents.read"],
            "priority": 10,
            "conditions": [
                { "attribute": "subject.department", "operator": "eq", "value": "finance" }
            ]
        })),
        &admin,
    )
    .await;
    assert_eq!(allow.status, StatusCode::CREATED, "{:?}", allow.body);
    let deny = authed(
        &h,
        Method::POST,
        "/auth/admin/policies",
        Some(json!({
            "name": "Secret classifications",
            "effect": "deny",
            "permissions": ["documents.*"],
            "priority": 20,
            "conditions": [
                { "attribute": "resource.classification", "operator": "in", "value": ["secret", "top_secret"] }
            ]
        })),
        &admin,
    )
    .await;
    assert_eq!(deny.status, StatusCode::CREATED, "{:?}", deny.body);

    let evaluate = |context: Value| {
        authed(
            &h,
            Method::POST,
            "/auth/admin/policies/evaluate",
            Some(json!({ "context": context })),
            &admin,
        )
    };
    let allowed = evaluate(json!({
        "permission": "documents.read",
        "subject": { "department": "finance" },
        "resource": { "classification": "public" }
    }))
    .await;
    assert_eq!(allowed.status, StatusCode::OK, "{:?}", allowed.body);
    assert_eq!(allowed.data()["allowed"], true);
    assert_eq!(allowed.data()["decision"], "allow");
    assert_eq!(allowed.data()["matched_policy"]["name"], "Finance readers");

    let denied = evaluate(json!({
        "permission": "documents.read",
        "subject": { "department": "finance" },
        "resource": { "classification": "secret" }
    }))
    .await;
    assert_eq!(denied.data()["allowed"], false);
    assert_eq!(denied.data()["reason"], "explicit_deny");

    let default_deny = evaluate(json!({
        "permission": "documents.read",
        "subject": { "department": "sales" },
        "resource": { "classification": "public" }
    }))
    .await;
    assert_eq!(default_deny.data()["allowed"], false);
    assert_eq!(default_deny.data()["reason"], "default_deny");

    let simulate = authed(
        &h,
        Method::POST,
        "/auth/admin/policies/simulate",
        Some(json!({
            "policy": {
                "name": "Draft deny",
                "effect": "deny",
                "permissions": ["documents.read"],
                "conditions": [
                    { "attribute": "subject.level", "operator": "gte", "value": 5 }
                ]
            },
            "context": {
                "permission": "documents.read",
                "subject": { "department": "finance", "level": 5 },
                "resource": { "classification": "public" }
            }
        })),
        &admin,
    )
    .await;
    assert_eq!(simulate.status, StatusCode::OK, "{:?}", simulate.body);
    assert_eq!(simulate.data()["draft_matches"], true);
    assert_eq!(simulate.data()["current"]["allowed"], true);
    assert_eq!(simulate.data()["combined"]["allowed"], false);

    let policies = authed(&h, Method::GET, "/auth/admin/policies", None, &admin).await;
    assert_eq!(policies.data()["policies"].as_array().unwrap().len(), 2);

    // Audit chain, masking and export formats.
    let chain = authed(
        &h,
        Method::GET,
        "/auth/admin/audit/verify-chain",
        None,
        &admin,
    )
    .await;
    assert_eq!(chain.status, StatusCode::OK, "{:?}", chain.body);
    assert_eq!(chain.data()["valid"], true, "{:?}", chain.body);
    assert!(chain.data()["events"].as_u64().unwrap() >= 3);

    for (format, needle) in [
        ("json", "\"event\""),
        ("csv", "id,event,success"),
        ("cef", "CEF:0|AuthPlatform|SSO|1.0|"),
        ("ndjson", "\"event\""),
    ] {
        let export = raw_request(
            &h.router,
            Method::GET,
            &format!("/auth/admin/audit/export?format={format}&limit=10"),
            None,
            None,
            Some(&admin),
            None,
        )
        .await;
        assert_eq!(export.status, StatusCode::OK, "{format}: {}", export.text);
        assert!(export.text.contains(needle), "{format}: {}", export.text);
    }
    let masked = raw_request(
        &h.router,
        Method::GET,
        "/auth/admin/audit/export?format=json&mask=true",
        None,
        None,
        Some(&admin),
        None,
    )
    .await;
    assert!(masked.text.contains("[MASKED]") || !masked.text.contains("gdpr.target@example.test"));

    // GDPR export and erasure (sudo-gated) + sudo status.
    let exported = authed(
        &h,
        Method::GET,
        &format!("/auth/admin/users/{target_id}/export"),
        None,
        &admin,
    )
    .await;
    assert_eq!(exported.status, StatusCode::OK, "{:?}", exported.body);
    assert_eq!(
        exported.data()["principal"]["email"],
        "gdpr.target@example.test"
    );
    assert!(exported.data()["login_history"].is_array());

    let no_sudo = authed(
        &h,
        Method::DELETE,
        &format!("/auth/admin/users/{target_id}/erase"),
        None,
        &admin,
    )
    .await;
    assert_eq!(no_sudo.status, StatusCode::FORBIDDEN, "{:?}", no_sudo.body);
    let bad_sudo = authed(
        &h,
        Method::POST,
        "/auth/sudo",
        Some(json!({ "password": "wrong-password-123!" })),
        &admin,
    )
    .await;
    assert_eq!(
        bad_sudo.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        bad_sudo.body
    );
    let sudo = authed(
        &h,
        Method::POST,
        "/auth/sudo",
        Some(json!({ "password": PASSWORD })),
        &admin,
    )
    .await;
    assert_eq!(sudo.status, StatusCode::OK, "{:?}", sudo.body);
    assert_eq!(sudo.data()["sudo"], true);
    let sudo_status = get_json(&h.router, "/auth/sudo/status", Some(&admin), None).await;
    assert_eq!(sudo_status.data()["sudo"], true);

    let erased = authed(
        &h,
        Method::DELETE,
        &format!("/auth/admin/users/{target_id}/erase"),
        None,
        &admin,
    )
    .await;
    assert_eq!(erased.status, StatusCode::OK, "{:?}", erased.body);
    assert_eq!(erased.data()["erased"], true);
    let login_after = login(&h, "gdpr.target@example.test", PASSWORD).await;
    assert_ne!(login_after.status, StatusCode::OK, "{:?}", login_after.body);

    // JWT rotation (sudo already active): old key retained in JWKS, active kid changes.
    let rotated = authed(
        &h,
        Method::POST,
        "/auth/admin/jwt/rotate",
        Some(json!({ "kid": "auth-2" })),
        &admin,
    )
    .await;
    assert_eq!(rotated.status, StatusCode::OK, "{:?}", rotated.body);
    assert_eq!(rotated.data()["active_kid"], "auth-2");
    assert!(rotated.data()["kids"].as_array().unwrap().len() >= 2);
    let old_token_still_works = get_json(&h.router, "/auth/admin/users", Some(&admin), None).await;
    assert_eq!(
        old_token_still_works.status,
        StatusCode::OK,
        "{:?}",
        old_token_still_works.body
    );

    let posture = authed(
        &h,
        Method::GET,
        "/auth/admin/security/posture",
        None,
        &admin,
    )
    .await;
    assert_eq!(posture.status, StatusCode::OK, "{:?}", posture.body);
    assert_eq!(posture.data()["active_jwt_kid"], "auth-2");
    assert_eq!(posture.data()["cache"]["enabled"], true);
    let shards = authed(&h, Method::GET, "/auth/admin/shards", None, &admin).await;
    assert_eq!(shards.status, StatusCode::OK, "{:?}", shards.body);
    assert_eq!(shards.data()["ring_size"], 100);

    // Cache diagnostics + invalidation.
    let _ = h.service.get_tenant_settings(h.tenant);
    let _ = h.service.get_tenant_settings(h.tenant);
    let cache_stats = authed(&h, Method::GET, "/auth/admin/cache/stats", None, &admin).await;
    assert_eq!(cache_stats.status, StatusCode::OK, "{:?}", cache_stats.body);
    assert_eq!(cache_stats.data()["enabled"], true);
    assert!(cache_stats.data()["hits"].as_u64().unwrap() >= 1);
    let invalidated = authed(
        &h,
        Method::POST,
        "/auth/admin/cache/invalidate",
        Some(json!({ "key": format!("auth:tenant-settings:{}", h.tenant) })),
        &admin,
    )
    .await;
    assert_eq!(invalidated.status, StatusCode::OK, "{:?}", invalidated.body);
    assert_eq!(
        invalidated.data()["invalidated"],
        format!("auth:tenant-settings:{}", h.tenant)
    );
    let cleared = authed(
        &h,
        Method::POST,
        "/auth/admin/cache/invalidate",
        Some(json!({})),
        &admin,
    )
    .await;
    assert_eq!(cleared.data()["cleared"], true);

    // Anomaly detector endpoint: warm baseline, spike flagged.
    for _ in 0..10 {
        let sample = authed(
            &h,
            Method::POST,
            "/auth/admin/anomalies/record",
            Some(json!({ "metric": "custom_metric_ms", "value": 10.0 })),
            &admin,
        )
        .await;
        assert_eq!(sample.data()["anomalous"], false);
    }
    let spike = authed(
        &h,
        Method::POST,
        "/auth/admin/anomalies/record",
        Some(json!({ "metric": "custom_metric_ms", "value": 50.0 })),
        &admin,
    )
    .await;
    assert_eq!(spike.data()["anomalous"], true, "{:?}", spike.body);
    let anomalies = get_json(
        &h.router,
        "/auth/admin/anomalies?metric=custom_metric_ms",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(anomalies.data()["sample_count"], 11);

    // Retention purge resets the chain cleanly when all events are removed.
    let purge = authed(
        &h,
        Method::POST,
        "/auth/admin/audit/purge",
        Some(json!({ "before": "2999-01-01T00:00:00Z" })),
        &admin,
    )
    .await;
    assert_eq!(purge.status, StatusCode::OK, "{:?}", purge.body);
    assert!(purge.data()["removed"].as_u64().unwrap() > 0);
    let chain_after = authed(
        &h,
        Method::GET,
        "/auth/admin/audit/verify-chain",
        None,
        &admin,
    )
    .await;
    assert_eq!(chain_after.data()["valid"], true, "{:?}", chain_after.body);
    let _ = admin_cookie;

    // Tamper detection: mutate an audit payload after chain verification.
    let record = h
        .service
        .store()
        .list("audit_event", None, None)
        .unwrap()
        .into_iter()
        .next()
        .expect("audit event exists");
    h.service
        .store()
        .update_with("audit_event", &record.key, &mut |row| {
            row.data["event"] = json!("auth.tampered");
            Ok(())
        })
        .unwrap();
    let chain_tampered = authed(
        &h,
        Method::GET,
        "/auth/admin/audit/verify-chain",
        None,
        &admin,
    )
    .await;
    assert_eq!(
        chain_tampered.data()["valid"],
        false,
        "{:?}",
        chain_tampered.body
    );
}

#[tokio::test]
async fn hooks_webhooks_graphql_openapi_admin_ui_metrics_and_sessions() {
    let h = harness();
    let (admin, admin_principal, _) = admin_setup(&h, "ext-admin@example.test").await;

    // Hook expression evaluation + pre_login block hook.
    let evaluated = authed(
        &h,
        Method::POST,
        "/auth/admin/hooks/evaluate",
        Some(json!({
            "expression": "subject.level >= 3 && subject.department == \"finance\"",
            "context": { "subject": { "level": 4, "department": "finance" } }
        })),
        &admin,
    )
    .await;
    assert_eq!(evaluated.status, StatusCode::OK, "{:?}", evaluated.body);
    assert_eq!(evaluated.data()["result"], true);

    let hook = authed(
        &h,
        Method::POST,
        "/auth/admin/hooks",
        Some(json!({
            "name": "Block disposable domain",
            "phase": "pre_login",
            "condition": "identifier == \"blocked@example.test\"",
            "action": "block",
            "message": "logins from this account are blocked"
        })),
        &admin,
    )
    .await;
    assert_eq!(hook.status, StatusCode::CREATED, "{:?}", hook.body);
    let hook_id = hook.data()["id"].as_str().unwrap().to_string();
    let blocked = login(&h, "blocked@example.test", PASSWORD).await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN, "{:?}", blocked.body);
    let hooks = authed(&h, Method::GET, "/auth/admin/hooks", None, &admin).await;
    assert_eq!(hooks.data()["hooks"].as_array().unwrap().len(), 1);
    let deleted_hook = authed(
        &h,
        Method::DELETE,
        &format!("/auth/admin/hooks/{hook_id}"),
        None,
        &admin,
    )
    .await;
    assert_eq!(
        deleted_hook.status,
        StatusCode::OK,
        "{:?}",
        deleted_hook.body
    );

    // Webhook receiver (local axum server) + HMAC signature verification.
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let app = AxumRouter::new()
        .route(
            "/hook",
            axum_post(
                |State(tx): State<mpsc::UnboundedSender<Value>>,
                 headers: HeaderMap,
                 body: Bytes| async move {
                    let entry = json!({
                        "headers": headers.iter().filter_map(|(k, v)| v.to_str().ok().map(|v| (k.as_str().to_string(), Value::String(v.to_string())))).collect::<serde_json::Map<String, Value>>(),
                        "body": String::from_utf8_lossy(&body).to_string(),
                    });
                    let _ = tx.send(entry);
                    StatusCode::OK
                },
            ),
        )
        .with_state(tx.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let webhook_reply = authed(
        &h,
        Method::POST,
        "/auth/admin/webhooks",
        Some(json!({
            "url": format!("http://{addr}/hook"),
            "events": ["auth.webhook.test"],
            "description": "test receiver"
        })),
        &admin,
    )
    .await;
    assert_eq!(
        webhook_reply.status,
        StatusCode::CREATED,
        "{:?}",
        webhook_reply.body
    );
    let webhook_id = webhook_reply.data()["webhook"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let secret = webhook_reply.data()["secret"].as_str().unwrap().to_string();
    let test_delivery = authed(
        &h,
        Method::POST,
        &format!("/auth/admin/webhooks/{webhook_id}/test"),
        Some(json!({ "event": "auth.webhook.test", "data": { "hello": "world" } })),
        &admin,
    )
    .await;
    assert_eq!(
        test_delivery.status,
        StatusCode::OK,
        "{:?}",
        test_delivery.body
    );
    assert_eq!(test_delivery.data()["deliveries"][0]["status"], "delivered");
    assert_eq!(test_delivery.data()["deliveries"][0]["http_status"], 200);
    let received = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
        .await
        .expect("webhook received")
        .expect("hook payload");
    let headers = received["headers"].as_object().unwrap();
    let timestamp = headers
        .get("x-eghil-timestamp")
        .and_then(Value::as_str)
        .unwrap();
    let signature = headers
        .get("x-eghil-signature")
        .and_then(Value::as_str)
        .unwrap();
    let body = received["body"].as_str().unwrap();
    let expected = format!(
        "v1={}",
        hmac_sha256_hex(secret.as_bytes(), format!("{timestamp}.{body}").as_bytes())
    );
    assert_eq!(signature, &expected);
    assert_eq!(
        headers.get("x-eghil-event").and_then(Value::as_str),
        Some("auth.webhook.test")
    );
    let deliveries = get_json(
        &h.router,
        &format!("/auth/admin/webhooks/deliveries?webhook_id={webhook_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(deliveries.status, StatusCode::OK, "{:?}", deliveries.body);
    assert!(!deliveries.data()["deliveries"]
        .as_array()
        .unwrap()
        .is_empty());
    let listed = authed(&h, Method::GET, "/auth/admin/webhooks", None, &admin).await;
    assert_eq!(
        listed.data()["webhooks"][0]["events"][0],
        "auth.webhook.test"
    );
    assert!(listed.data()["webhooks"][0].get("secret").is_none());

    // Automatic dispatch from the audit/event pipeline: subscribe the
    // webhook to login events and perform a real login.
    let updated_webhook = authed(
        &h,
        Method::PATCH,
        &format!("/auth/admin/webhooks/{webhook_id}"),
        Some(json!({ "events": ["auth.webhook.test", "auth.login.success"] })),
        &admin,
    )
    .await;
    assert_eq!(
        updated_webhook.status,
        StatusCode::OK,
        "{:?}",
        updated_webhook.body
    );
    let auto_login = login(&h, "ext-admin@example.test", PASSWORD).await;
    assert_eq!(auto_login.status, StatusCode::OK, "{:?}", auto_login.body);
    let auto_event = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
        .await
        .expect("automatic webhook received")
        .expect("hook payload");
    assert_eq!(
        auto_event["headers"]
            .as_object()
            .unwrap()
            .get("x-eghil-event")
            .and_then(Value::as_str),
        Some("auth.login.success")
    );
    let auto_body: Value = serde_json::from_str(auto_event["body"].as_str().unwrap()).unwrap();
    assert_eq!(auto_body["event"], "auth.login.success");
    server.abort();

    // GraphQL: fields, introspection, complexity limit and admin gating.
    let graphql = authed(
        &h,
        Method::POST,
        "/graphql",
        Some(json!({
            "query": "{ version me { email id } users(limit: 5) { email } roles { role_key } __schema { queryType { name } types { name } } }"
        })),
        &admin,
    )
    .await;
    assert_eq!(graphql.status, StatusCode::OK, "{:?}", graphql.body);
    assert_eq!(graphql.data()["data"]["version"], "1.0.0");
    assert_eq!(
        graphql.data()["data"]["me"]["email"],
        "ext-admin@example.test"
    );
    assert!(graphql.data()["data"]["users"].as_array().is_some());
    assert!(graphql.data()["data"]["roles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["role_key"] == "admin"));
    assert_eq!(
        graphql.data()["data"]["__schema"]["queryType"]["name"],
        "Query"
    );

    let type_query = authed(
        &h,
        Method::POST,
        "/graphql",
        Some(json!({ "query": "{ __type(name: \"User\") { name fields { name } } }" })),
        &admin,
    )
    .await;
    assert_eq!(type_query.data()["data"]["__type"]["name"], "User");

    let too_complex_fields: String = (0..205).map(|i| format!("f{i}: version ")).collect();
    let complex = authed(
        &h,
        Method::POST,
        "/graphql",
        Some(json!({ "query": format!("{{ {too_complex_fields} }}") })),
        &admin,
    )
    .await;
    assert_eq!(
        complex.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        complex.body
    );

    let non_admin = registered_and_logged_in(&h, "graphql-user@example.test").await;
    let non_admin_token = non_admin.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let denied = authed(
        &h,
        Method::POST,
        "/graphql",
        Some(json!({ "query": "{ users { email } }" })),
        &non_admin_token,
    )
    .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN, "{:?}", denied.body);

    // OpenAPI / Swagger UI.
    let spec = raw_request(
        &h.router,
        Method::GET,
        "/api-docs/openapi.json",
        None,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(spec.status, StatusCode::OK);
    let spec_json: Value = serde_json::from_str(&spec.text).unwrap();
    for path in [
        "/auth/login",
        "/auth/introspect",
        "/auth/sudo",
        "/scim/v2/Bulk",
        "/auth/admin/webhooks",
        "/graphql",
        "/admin/dashboard",
    ] {
        assert!(
            spec_json["paths"].get(path).is_some(),
            "missing OpenAPI path {path}"
        );
    }
    assert_eq!(spec_json["openapi"], "3.0.3");
    let swagger = raw_request(
        &h.router,
        Method::GET,
        "/swagger-ui",
        None,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(swagger.status, StatusCode::OK);
    assert!(swagger.text.contains("SwaggerUIBundle"));
    assert!(swagger.text.contains("openapi.json"));

    // Admin console UI: login form -> session cookie -> dashboard/users/roles/settings/logout.
    let login_page = raw_request(
        &h.router,
        Method::GET,
        "/admin/login",
        None,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(login_page.status, StatusCode::OK);
    assert!(login_page.text.contains("Sign in"));
    let unauth_dashboard = raw_request(
        &h.router,
        Method::GET,
        "/admin/dashboard",
        None,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(unauth_dashboard.status, StatusCode::FOUND);
    assert_eq!(
        unauth_dashboard.headers.get(header::LOCATION).unwrap(),
        "/admin/login"
    );

    let form_body = format!(
        "email=ext-admin%40example.test&password={}&tenant=dev",
        PASSWORD.replace('!', "%21")
    );
    let form_login = raw_request(
        &h.router,
        Method::POST,
        "/admin/login",
        Some(&form_body),
        Some("application/x-www-form-urlencoded"),
        None,
        None,
    )
    .await;
    assert_eq!(form_login.status, StatusCode::FOUND, "{}", form_login.text);
    assert_eq!(
        form_login.headers.get(header::LOCATION).unwrap(),
        "/admin/dashboard"
    );
    let admin_session = form_login
        .set_cookies
        .iter()
        .find(|value| value.starts_with("eghil_session="))
        .map(|value| value.split(';').next().unwrap_or("").to_string())
        .expect("admin session cookie issued");

    let dashboard = raw_request(
        &h.router,
        Method::GET,
        "/admin/dashboard",
        None,
        None,
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(dashboard.status, StatusCode::OK);
    assert!(dashboard.text.contains("Dashboard"));
    assert!(dashboard.text.contains("Recent audit events"));

    let users_page = raw_request(
        &h.router,
        Method::GET,
        "/admin/users",
        None,
        None,
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(users_page.status, StatusCode::OK);
    assert!(users_page.text.contains("ext-admin@example.test"));
    assert!(users_page.text.contains("graphql-user@example.test"));

    let roles_page = raw_request(
        &h.router,
        Method::GET,
        "/admin/roles",
        None,
        None,
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(roles_page.status, StatusCode::OK);
    assert!(roles_page.text.contains("admin"));

    let create_role_form = raw_request(
        &h.router,
        Method::POST,
        "/admin/roles/create",
        Some(
            "role_key=ui_support&display_name=UI+Support&permissions=support.read%2Csupport.write",
        ),
        Some("application/x-www-form-urlencoded"),
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(
        create_role_form.status,
        StatusCode::FOUND,
        "{}",
        create_role_form.text
    );
    let roles_after = authed(&h, Method::GET, "/auth/admin/roles", None, &admin).await;
    assert!(roles_after.data()["roles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["role_key"] == "ui_support"));

    let settings_save = raw_request(
        &h.router,
        Method::POST,
        "/admin/settings",
        Some("display_name=Console+Tenant&primary_color=%23123456&secondary_color=%23000000&accent_color=%23abcdef"),
        Some("application/x-www-form-urlencoded"),
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(
        settings_save.status,
        StatusCode::FOUND,
        "{}",
        settings_save.text
    );
    let settings_page = raw_request(
        &h.router,
        Method::GET,
        "/admin/settings",
        None,
        None,
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(settings_page.status, StatusCode::OK);
    assert!(settings_page.text.contains("Console Tenant"));
    assert!(settings_page.text.contains("#123456"));

    let non_admin_console_cookie = {
        let reply = registered_and_logged_in(&h, "console-nonadmin@example.test").await;
        cookie_from(&reply)
    };
    let forbidden = raw_request(
        &h.router,
        Method::GET,
        "/admin/dashboard",
        None,
        None,
        None,
        Some(&non_admin_console_cookie),
    )
    .await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);

    let logout = raw_request(
        &h.router,
        Method::POST,
        "/admin/logout",
        None,
        None,
        None,
        Some(&admin_session),
    )
    .await;
    assert_eq!(logout.status, StatusCode::FOUND);
    assert_eq!(
        logout.headers.get(header::LOCATION).unwrap(),
        "/admin/login"
    );
    assert!(logout
        .set_cookies
        .iter()
        .any(|c| c.contains("eghil_session=;") || c.contains("Max-Age=0")));

    // Metrics: JSON + Prometheus.
    let metrics = get_json(&h.router, "/auth/admin/metrics", Some(&admin), None).await;
    assert_eq!(metrics.status, StatusCode::OK, "{:?}", metrics.body);
    assert!(
        metrics.data()["counters"]["auth_events_total"]
            .as_i64()
            .unwrap()
            > 0
    );
    assert!(metrics.data()["gauges"]["users"].as_u64().unwrap() >= 1);
    let prom = raw_request(
        &h.router,
        Method::GET,
        "/auth/admin/metrics/prometheus",
        None,
        None,
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(prom.status, StatusCode::OK);
    assert!(prom.text.contains("eghil_auth_events_total"));
    assert!(prom.text.contains("eghil_auth_users"));

    // Own sessions/devices/activity + concurrent session limit + sudo leave.
    let login_reply = login(&h, "ext-admin@example.test", PASSWORD).await;
    assert_eq!(login_reply.status, StatusCode::OK, "{:?}", login_reply.body);
    let device_token = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let own_sessions = get_json(&h.router, "/auth/sessions", Some(&device_token), None).await;
    assert_eq!(
        own_sessions.status,
        StatusCode::OK,
        "{:?}",
        own_sessions.body
    );
    assert!(own_sessions.data()["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["device"] == "test-device"));
    let devices = get_json(&h.router, "/auth/devices", Some(&device_token), None).await;
    assert_eq!(devices.status, StatusCode::OK, "{:?}", devices.body);
    assert!(!devices.data()["devices"].as_array().unwrap().is_empty());
    let trusted = authed(
        &h,
        Method::POST,
        "/auth/devices/test-device/trust",
        None,
        &device_token,
    )
    .await;
    assert_eq!(trusted.status, StatusCode::OK, "{:?}", trusted.body);
    assert_eq!(trusted.data()["trusted"], true);
    assert!(h
        .service
        .is_device_trusted(admin_principal, h.tenant, "test-device"));
    let activity = authed(
        &h,
        Method::GET,
        "/auth/activity?limit=5",
        None,
        &device_token,
    )
    .await;
    assert_eq!(activity.status, StatusCode::OK, "{:?}", activity.body);
    assert!(activity.data()["last_login"].is_object());
    let revoked_device = authed(
        &h,
        Method::DELETE,
        "/auth/devices/test-device",
        None,
        &device_token,
    )
    .await;
    assert_eq!(
        revoked_device.status,
        StatusCode::OK,
        "{:?}",
        revoked_device.body
    );
    // Revoking the device revokes sessions bound to it; re-authenticate for
    // the remaining admin calls.
    let admin = login(&h, "ext-admin@example.test", PASSWORD).await.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    // Concurrent session cap enforced via tenant settings.
    let settings = authed(
        &h,
        Method::PATCH,
        "/auth/admin/tenants/dev/settings",
        Some(json!({ "max_concurrent_sessions": 1 })),
        &admin,
    )
    .await;
    assert_eq!(settings.status, StatusCode::OK, "{:?}", settings.body);
    let first = login(&h, "ext-admin@example.test", PASSWORD).await;
    assert_eq!(first.status, StatusCode::OK, "{:?}", first.body);
    let first_token = first.data()["access_token"].as_str().unwrap().to_string();
    let second = login(&h, "ext-admin@example.test", PASSWORD).await;
    assert_eq!(second.status, StatusCode::OK, "{:?}", second.body);
    let active = h
        .service
        .list_session_families(h.tenant, Some(admin_principal))
        .unwrap()
        .into_iter()
        .filter(|f| f.revoked_at.is_none())
        .count();
    assert!(active <= 1, "expected <=1 active session, got {active}");
    let _ = first_token;

    let latest_token = second.data()["access_token"].as_str().unwrap().to_string();
    let leave = authed(&h, Method::POST, "/auth/sudo/leave", None, &latest_token).await;
    assert_eq!(leave.status, StatusCode::OK, "{:?}", leave.body);
    let status_after = get_json(&h.router, "/auth/sudo/status", Some(&latest_token), None).await;
    assert_eq!(status_after.data()["sudo"], false);
}

#[tokio::test]
async fn security_headers_request_id_and_flow_attempt_guard() {
    let h = harness();
    let health = send(
        &h.router,
        Request::builder()
            .method(Method::GET)
            .uri("/auth/health")
            .header("x-request-id", "req-parity-123")
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(health.status, StatusCode::OK);
    assert_eq!(
        health
            .headers
            .get("x-request-id")
            .and_then(|v| v.to_str().ok()),
        Some("req-parity-123")
    );
    assert_eq!(
        health
            .headers
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        health
            .headers
            .get("x-frame-options")
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    let generated = send(
        &h.router,
        Request::builder()
            .method(Method::GET)
            .uri("/auth/health")
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await;
    assert!(generated
        .headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|id| id.len() >= 32));

    let started = post_json(
        &h.router,
        "/auth/flow/start",
        json!({ "flow_type": "login", "tenant": "dev" }),
    )
    .await;
    let flow_id = started.data()["flow_id"].as_str().unwrap().to_string();
    let identified = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({ "action": "submit_identifier", "data": { "identifier": "attempts@example.test" } }),
    )
    .await;
    assert_eq!(identified.status, StatusCode::OK, "{:?}", identified.body);
    for _ in 0..10 {
        let failed = post_json(
            &h.router,
            &format!("/auth/flow/{flow_id}/resume"),
            json!({ "action": "submit_password", "payload": { "password": "Wrong-password-99!" } }),
        )
        .await;
        assert_eq!(failed.status, StatusCode::OK, "{:?}", failed.body);
        assert_eq!(failed.data()["state"], "authenticate");
    }
    let throttled = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({ "action": "submit_password", "payload": { "password": "Wrong-password-99!" } }),
    )
    .await;
    assert_eq!(
        throttled.status,
        StatusCode::FORBIDDEN,
        "{:?}",
        throttled.body
    );
}

#[tokio::test]
async fn flow_payload_alias_and_lazy_password_upgrade_after_otp() {
    let h = harness();
    let email = "flow-upgrade@example.test";
    let started = post_json(
        &h.router,
        "/auth/flow/start",
        json!({ "flow_type": "login", "tenant": "dev" }),
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{:?}", started.body);
    let flow_id = started.data()["flow_id"].as_str().unwrap().to_string();
    let identified = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({ "action": "submit_identifier", "payload": { "identifier": email } }),
    )
    .await;
    assert_eq!(identified.status, StatusCode::OK, "{:?}", identified.body);
    assert_eq!(identified.data()["state"], "authenticate");

    let otp_request = post_json(
        &h.router,
        "/auth/otp/request",
        json!({ "identifier": email, "tenant": "dev", "purpose": "login" }),
    )
    .await;
    assert_eq!(otp_request.status, StatusCode::OK, "{:?}", otp_request.body);
    let session_id = otp_request.data()["session_id"]
        .as_str()
        .unwrap()
        .to_string();
    let code = otp_request.data()["code"]
        .as_str()
        .expect("test code exposed")
        .to_string();
    let verified = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/submit"),
        json!({
            "action": "submit_otp",
            "payload": { "session_id": session_id, "otp": code }
        }),
    )
    .await;
    assert_eq!(verified.status, StatusCode::OK, "{:?}", verified.body);
    assert_eq!(verified.data()["state"], "success");
    let new_password = "Upgraded-account-88!";
    let upgraded = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({
            "action": "set_password",
            "payload": { "password": new_password }
        }),
    )
    .await;
    assert_eq!(upgraded.status, StatusCode::OK, "{:?}", upgraded.body);
    assert_eq!(upgraded.data()["result"]["password_set"], true);
    let password_login = login(&h, email, new_password).await;
    assert_eq!(
        password_login.status,
        StatusCode::OK,
        "{:?}",
        password_login.body
    );

    // A fresh flow without a verified factor cannot set a password.
    let fresh = post_json(
        &h.router,
        "/auth/flow/start",
        json!({ "flow_type": "login", "tenant": "dev" }),
    )
    .await;
    let fresh_id = fresh.data()["flow_id"].as_str().unwrap().to_string();
    let denied = post_json(
        &h.router,
        &format!("/auth/flow/{fresh_id}/resume"),
        json!({ "action": "set_password", "payload": { "password": "Attacker-pass-99!" } }),
    )
    .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN, "{:?}", denied.body);
}
