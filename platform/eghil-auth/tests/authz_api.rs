mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use common::*;
use eghil_foundation::PrincipalId;
use serde_json::{json, Value};

fn principal_of(reply: &Reply) -> PrincipalId {
    PrincipalId::from_uuid(
        uuid::Uuid::parse_str(reply.data()["principal_id"].as_str().unwrap()).unwrap(),
    )
}

fn authz_post(uri: &str, bearer: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn assert_problem(reply: &Reply, status: StatusCode) {
    assert_eq!(reply.status, status, "body: {:?}", reply.body);
    let content_type = reply
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    assert_eq!(content_type, "application/problem+json");
    let type_uri = reply.data()["type"].as_str().unwrap_or("");
    assert!(type_uri.starts_with("urn:eghil:problem:"), "{type_uri}");
    assert_eq!(reply.data()["status"], status.as_u16());
    assert!(reply.data()["trace_id"].as_str().is_some());
    assert!(reply.data()["errors"].as_array().is_some());
}

#[tokio::test]
async fn authz_decision_api_and_identity_roles_contract() {
    let h = harness();
    let logged = registered_and_logged_in(&h, "authz-user@example.test").await;
    let bearer = logged.data()["access_token"].as_str().unwrap().to_string();
    let principal = principal_of(&logged);

    let role = h
        .service
        .create_role(
            h.tenant,
            "viewer",
            "Viewer",
            vec![
                "identity.authz.read".into(),
                "identity.permissions.read".into(),
                "identity.roles.manage".into(),
                "orders.read".into(),
            ],
        )
        .expect("role created");
    h.service
        .assign_role(h.tenant, principal, &role.id)
        .expect("role assigned");

    // Unauthenticated calls are RFC 9457 problem+json.
    let unauth = get_json(&h.router, "/authz/effective", None, None).await;
    assert_problem(&unauth, StatusCode::UNAUTHORIZED);

    // Decision check: allowed and denied against the same revision snapshot.
    let allowed = send(
        &h.router,
        authz_post("/authz/check", &bearer, json!({"capability": "orders.read"})),
    )
    .await;
    assert_eq!(allowed.status, StatusCode::OK, "{:?}", allowed.body);
    assert_eq!(allowed.data()["allowed"], true);
    let revision = allowed.data()["revision"].as_u64().expect("revision number");
    assert_eq!(
        allowed
            .headers
            .get("x-authz-revision")
            .and_then(|v| v.to_str().ok()),
        Some(revision.to_string().as_str())
    );
    assert_eq!(
        allowed
            .headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok()),
        Some(format!("\"authz-{revision}\"").as_str())
    );

    let denied = send(
        &h.router,
        authz_post("/authz/check", &bearer, json!({"capability": "orders.write"})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::OK);
    assert_eq!(denied.data()["allowed"], false);
    assert_eq!(denied.data()["revision"], revision);

    let invalid = send(
        &h.router,
        authz_post("/authz/check", &bearer, json!({"capability": "NOT VALID"})),
    )
    .await;
    assert_problem(&invalid, StatusCode::BAD_REQUEST);

    // Batch uses one revision for every item.
    let batched = send(
        &h.router,
        authz_post(
            "/authz/batch",
            &bearer,
            json!({"checks": [{"capability": "orders.read"}, {"capability": "orders.write"}]}),
        ),
    )
    .await;
    assert_eq!(batched.status, StatusCode::OK, "{:?}", batched.body);
    assert_eq!(batched.data()["revision"], revision);
    let results = batched.data()["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["allowed"], true);
    assert_eq!(results[1]["allowed"], false);
    assert_eq!(results[0]["revision"], revision);
    assert_eq!(results[1]["revision"], revision);

    // Explain reports matched roles and deny reason.
    let explained = send(
        &h.router,
        authz_post("/authz/explain", &bearer, json!({"capability": "orders.read"})),
    )
    .await;
    assert_eq!(explained.status, StatusCode::OK, "{:?}", explained.body);
    assert_eq!(explained.data()["allowed"], true);
    assert_eq!(explained.data()["via"], "policy.capability");
    assert!(explained.data()["matched_roles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|role| role["role_key"] == "viewer"));
    assert!(explained.data()["deny_reason"].is_null());

    let explained_denied = send(
        &h.router,
        authz_post("/authz/explain", &bearer, json!({"capability": "orders.write"})),
    )
    .await;
    assert_eq!(explained_denied.data()["allowed"], false);
    assert!(explained_denied.data()["deny_reason"].as_str().is_some());

    // Effective permissions carry scope paths and null expiry.
    let effective = get_json(&h.router, "/authz/effective", Some(&bearer), None).await;
    assert_eq!(effective.status, StatusCode::OK, "{:?}", effective.body);
    assert_eq!(effective.data()["principal_id"], principal.to_string());
    let capabilities = effective.data()["capabilities"].as_array().unwrap();
    assert!(capabilities
        .iter()
        .any(|cap| cap["capability"] == "orders.read" && cap["scope_paths"][0] == "*"));
    assert!(capabilities.iter().all(|cap| cap["expires_at"].is_null()));

    // Permission catalogue derives from reserved + role permissions.
    let catalog = get_json(&h.router, "/authz/permissions", Some(&bearer), None).await;
    assert_eq!(catalog.status, StatusCode::OK, "{:?}", catalog.body);
    let names: Vec<&str> = catalog.data()["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|cap| cap["name"].as_str())
        .collect();
    assert!(names.contains(&"identity.authz.read"));
    assert!(names.contains(&"orders.read"));
    assert!(names.contains(&"core.operations.read"));

    // Read-only identity roles proof route behind identity.roles.manage.
    let roles = get_json(&h.router, "/identity/roles", Some(&bearer), None).await;
    assert_eq!(roles.status, StatusCode::OK, "{:?}", roles.body);
    assert!(roles.data()["data"]
        .as_array()
        .unwrap()
        .iter()
        .any(|role| role["role_key"] == "viewer"));
    assert_eq!(roles.data()["meta"]["has_more"], false);
    assert!(roles.data()["meta"]["request_id"].as_str().is_some());
    assert!(roles.data()["links"]["next"].is_null());

    // Another principal can be queried only with identity.permissions.read.
    let other_logged = registered_and_logged_in(&h, "authz-other@example.test").await;
    let other_bearer = other_logged.data()["access_token"].as_str().unwrap().to_string();
    let forbidden_other = send(
        &h.router,
        authz_post(
            "/authz/check",
            &other_bearer,
            json!({"principal_id": principal.to_string(), "capability": "orders.read"}),
        ),
    )
    .await;
    assert_problem(&forbidden_other, StatusCode::FORBIDDEN);

    // Without identity.authz.read self-scoped endpoints fail closed.
    let forbidden_self = send(
        &h.router,
        authz_post("/authz/check", &other_bearer, json!({"capability": "orders.read"})),
    )
    .await;
    assert_problem(&forbidden_self, StatusCode::FORBIDDEN);
    let forbidden_roles = get_json(&h.router, "/identity/roles", Some(&other_bearer), None).await;
    assert_problem(&forbidden_roles, StatusCode::FORBIDDEN);

    // Caller with identity.permissions.read can inspect another principal.
    let other_as_admin = registered_and_logged_in(&h, "authz-reader@example.test").await;
    let reader_bearer = other_as_admin.data()["access_token"].as_str().unwrap().to_string();
    let reader_principal = principal_of(&other_as_admin);
    let reader_role = h
        .service
        .create_role(
            h.tenant,
            "reader",
            "Reader",
            vec!["identity.authz.read".into(), "identity.permissions.read".into()],
        )
        .unwrap();
    h.service
        .assign_role(h.tenant, reader_principal, &reader_role.id)
        .unwrap();
    let inspected = send(
        &h.router,
        authz_post(
            "/authz/check",
            &reader_bearer,
            json!({"principal_id": principal.to_string(), "capability": "orders.read"}),
        ),
    )
    .await;
    assert_eq!(inspected.status, StatusCode::OK, "{:?}", inspected.body);
    assert_eq!(inspected.data()["allowed"], true);

    // Forged tenant metadata does not override the token tenant or authorise.
    let forged = Request::builder()
        .method(Method::POST)
        .uri("/authz/check")
        .header(header::AUTHORIZATION, format!("Bearer {other_bearer}"))
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-tenant-id", uuid::Uuid::new_v4().to_string())
        .body(Body::from(
            json!({"capability": "orders.read", "tenant_id": uuid::Uuid::new_v4().to_string()})
                .to_string(),
        ))
        .unwrap();
    let forged_reply = send(&h.router, forged).await;
    assert_problem(&forged_reply, StatusCode::FORBIDDEN);
}
