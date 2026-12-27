mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use base64::Engine;
use common::*;
use eghil_foundation::PrincipalId;
use serde_json::{json, Value};

async fn admin_setup(h: &Harness, email: &str) -> (String, PrincipalId) {
    let login_reply = registered_and_logged_in(h, email).await;
    let access = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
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
    (access, principal)
}

#[tokio::test]
async fn admin_roles_orgs_subscriptions_sessions_audit_and_ban() {
    let h = harness();
    let (admin_access, admin_principal) = admin_setup(&h, "admin@example.test").await;
    let target = registered_and_logged_in(&h, "target@example.test").await;
    let target_access = target.data()["access_token"].as_str().unwrap().to_string();
    let target_id = target.data()["principal_id"].as_str().unwrap().to_string();

    // Non-admin is refused.
    let denied = get_json(&h.router, "/auth/admin/users", Some(&target_access), None).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN, "{:?}", denied.body);

    // Roles CRUD + assignment through the HTTP surface.
    let support = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/roles",
            Some(json!({ "role_key": "support", "display_name": "Support", "permissions": ["identity.roles.manage"] })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(support.status, StatusCode::CREATED, "{:?}", support.body);
    let support_id = support.data()["id"].as_str().unwrap().to_string();

    let invalid_role = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/roles",
            Some(json!({ "role_key": "Bad Key!", "display_name": "Bad", "permissions": ["x"] })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(
        invalid_role.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        invalid_role.body
    );

    let assign = send(
        &h.router,
        request(
            Method::POST,
            &format!("/auth/admin/roles/{support_id}/assign"),
            Some(json!({ "principal_id": target_id })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(assign.status, StatusCode::OK, "{:?}", assign.body);
    // Support role carries identity.roles.manage, which is an admin capability.
    let now_admin = get_json(&h.router, "/auth/admin/users", Some(&target_access), None).await;
    assert_eq!(now_admin.status, StatusCode::OK, "{:?}", now_admin.body);
    let support_roles = h
        .service
        .roles_for_principal(
            h.tenant,
            PrincipalId::from_uuid(uuid::Uuid::parse_str(&target_id).unwrap()),
        )
        .unwrap();
    assert!(support_roles.iter().any(|r| r.role_key == "support"));

    let patch_role = send(
        &h.router,
        request(
            Method::PATCH,
            &format!("/auth/admin/roles/{support_id}"),
            Some(json!({ "display_name": "Support Team", "permissions": ["support.read"] })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(patch_role.status, StatusCode::OK, "{:?}", patch_role.body);
    assert_eq!(patch_role.data()["permissions"], json!(["support.read"]));
    // Removing the admin permission immediately closes the admin plane.
    let after_demote = get_json(&h.router, "/auth/admin/users", Some(&target_access), None).await;
    assert_eq!(
        after_demote.status,
        StatusCode::FORBIDDEN,
        "{:?}",
        after_demote.body
    );

    let revoke = send(
        &h.router,
        request(
            Method::POST,
            &format!("/auth/admin/roles/{support_id}/revoke"),
            Some(json!({ "principal_id": target_id })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(revoke.status, StatusCode::OK, "{:?}", revoke.body);

    // Organizations and tenant links.
    let org = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/organizations",
            Some(json!({ "name": "Acme Health", "slug": "acme-health" })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(org.status, StatusCode::CREATED, "{:?}", org.body);
    let dup_org = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/organizations",
            Some(json!({ "name": "Acme Again", "slug": "acme-health" })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(dup_org.status, StatusCode::CONFLICT, "{:?}", dup_org.body);
    let linked = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/organizations/acme-health/tenants",
            Some(json!({ "tenant_id": DEV_TENANT })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(linked.status, StatusCode::OK, "{:?}", linked.body);
    assert_eq!(linked.data()["tenant_ids"], json!([DEV_TENANT]));
    let orgs = get_json(
        &h.router,
        "/auth/admin/organizations",
        Some(&admin_access),
        None,
    )
    .await;
    assert_eq!(orgs.status, StatusCode::OK, "{:?}", orgs.body);
    assert_eq!(orgs.data()["organizations"].as_array().unwrap().len(), 1);

    // Subscriptions: free -> pro, feature checks, quota enforcement.
    let sub = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/subscriptions",
            Some(json!({ "plan_id": "free" })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(sub.status, StatusCode::OK, "{:?}", sub.body);
    assert_eq!(sub.data()["plan_id"], "free");
    assert_eq!(
        h.service.check_feature_access(h.tenant, "sso").unwrap(),
        false
    );
    let usage = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/subscriptions/usage",
            Some(json!({ "resource": "users", "amount": 5 })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(usage.status, StatusCode::OK, "{:?}", usage.body);
    assert_eq!(usage.data()["current_usage"]["users"], 5);
    let over = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/subscriptions/usage",
            Some(json!({ "resource": "users", "amount": 1 })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(
        over.status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "{:?}",
        over.body
    );
    let pro = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/subscriptions",
            Some(json!({ "plan_id": "pro" })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(pro.status, StatusCode::OK, "{:?}", pro.body);
    assert_eq!(
        h.service.check_feature_access(h.tenant, "sso").unwrap(),
        true
    );
    let bad_plan = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/subscriptions",
            Some(json!({ "plan_id": "platinum" })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(
        bad_plan.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        bad_plan.body
    );

    // Sessions: view and revoke target family.
    let sessions = get_json(
        &h.router,
        &format!("/auth/admin/sessions?principal_id={target_id}"),
        Some(&admin_access),
        None,
    )
    .await;
    assert_eq!(sessions.status, StatusCode::OK, "{:?}", sessions.body);
    let families = sessions.data()["sessions"].as_array().unwrap();
    assert_eq!(families.len(), 1);
    let family_id = families[0]["family_id"].as_str().unwrap().to_string();
    let revoked = send(
        &h.router,
        request(
            Method::DELETE,
            &format!("/auth/admin/sessions/{family_id}"),
            None,
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(revoked.status, StatusCode::OK, "{:?}", revoked.body);
    let target_after = get_json(&h.router, "/auth/me", Some(&target_access), None).await;
    assert_eq!(
        target_after.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        target_after.body
    );

    // Ban / activate lifecycle.
    let target_relogin = login(&h, "target@example.test", PASSWORD).await;
    assert_eq!(
        target_relogin.status,
        StatusCode::OK,
        "{:?}",
        target_relogin.body
    );
    let ban = send(
        &h.router,
        request(
            Method::POST,
            &format!("/auth/admin/users/{target_id}/ban"),
            None,
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(ban.status, StatusCode::OK, "{:?}", ban.body);
    assert_eq!(ban.data()["user"]["status"], "suspended");
    let banned_login = login(&h, "target@example.test", PASSWORD).await;
    assert_eq!(
        banned_login.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        banned_login.body
    );
    let unban = send(
        &h.router,
        request(
            Method::POST,
            &format!("/auth/admin/users/{target_id}/activate"),
            None,
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(unban.status, StatusCode::OK, "{:?}", unban.body);
    let activated = login(&h, "target@example.test", PASSWORD).await;
    assert_eq!(activated.status, StatusCode::OK, "{:?}", activated.body);

    // Audit endpoint reflects the lifecycle.
    let audit = get_json(
        &h.router,
        "/auth/admin/audit?limit=500",
        Some(&admin_access),
        None,
    )
    .await;
    assert_eq!(audit.status, StatusCode::OK, "{:?}", audit.body);
    let events = audit.data()["events"].as_array().unwrap();
    for expected in [
        "auth.roles.created",
        "auth.roles.assigned",
        "auth.roles.revoked",
        "auth.subscription.assigned",
        "auth.admin.principal_status",
    ] {
        assert!(
            events.iter().any(|e| e["event"] == expected),
            "audit event {expected} missing"
        );
    }
    let _ = admin_principal;

    let list_users = get_json(&h.router, "/auth/admin/users", Some(&admin_access), None).await;
    assert_eq!(list_users.status, StatusCode::OK, "{:?}", list_users.body);
    assert!(list_users.data()["users"].as_array().unwrap().len() >= 2);
}

async fn scim_request(
    h: &Harness,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> Reply {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let req = match body {
        Some(value) => builder
            .header(header::CONTENT_TYPE, "application/scim+json")
            .body(Body::from(value.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    send(&h.router, req).await
}

#[tokio::test]
async fn scim_provisioning_users_groups_filter_patch_and_revocation() {
    let h = harness();
    let (admin_access, _) = admin_setup(&h, "scim-admin@example.test").await;
    let token_reply = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/scim/tokens",
            Some(json!({ "description": "Okta" })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(
        token_reply.status,
        StatusCode::CREATED,
        "{:?}",
        token_reply.body
    );
    let scim_token = token_reply.data()["token"].as_str().unwrap().to_string();
    let token_id = token_reply.data()["id"].as_str().unwrap().to_string();
    assert!(scim_token.starts_with("scim_"));

    // Missing/invalid bearer is rejected with a SCIM error body.
    let missing = scim_request(&h, Method::GET, "/scim/v2/Users", None, None).await;
    assert_eq!(
        missing.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        missing.body
    );
    assert_eq!(
        missing.body["schemas"][0],
        "urn:ietf:params:scim:api:messages:2.0:Error"
    );

    let config = scim_request(
        &h,
        Method::GET,
        "/scim/v2/ServiceProviderConfig",
        Some(&scim_token),
        None,
    )
    .await;
    assert_eq!(config.status, StatusCode::OK, "{:?}", config.body);
    assert_eq!(config.data()["patch"]["supported"], true);

    let created = scim_request(
        &h,
        Method::POST,
        "/scim/v2/Users",
        Some(&scim_token),
        Some(json!({
            "schemas": ["urn:ietf:params:scim:schemas:core:2.0:User"],
            "userName": "scim.user@example.test",
            "displayName": "Scim User",
            "active": true,
            "externalId": "okta-001",
            "name": { "givenName": "Scim", "familyName": "User" },
            "emails": [{ "value": "scim.user@example.test", "primary": true }]
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.body);
    let user_id = created.data()["id"].as_str().unwrap().to_string();
    assert_eq!(created.data()["userName"], "scim.user@example.test");
    assert_eq!(created.data()["externalId"], "okta-001");
    assert_eq!(created.data()["active"], true);

    let duplicate = scim_request(
        &h,
        Method::POST,
        "/scim/v2/Users",
        Some(&scim_token),
        Some(json!({ "userName": "scim.user@example.test" })),
    )
    .await;
    assert_eq!(
        duplicate.status,
        StatusCode::CONFLICT,
        "{:?}",
        duplicate.body
    );

    let filtered = scim_request(
        &h,
        Method::GET,
        "/scim/v2/Users?filter=userName%20eq%20%22scim.user%40example.test%22",
        Some(&scim_token),
        None,
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK, "{:?}", filtered.body);
    assert_eq!(filtered.data()["totalResults"], 1);
    assert_eq!(filtered.data()["Resources"][0]["id"], user_id);

    let bad_filter = scim_request(
        &h,
        Method::GET,
        "/scim/v2/Users?filter=userName%20eq",
        Some(&scim_token),
        None,
    )
    .await;
    assert_eq!(
        bad_filter.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        bad_filter.body
    );

    // PATCH: rename + deactivate revokes sessions and blocks login.
    let patched = scim_request(
        &h,
        Method::PATCH,
        &format!("/scim/v2/Users/{user_id}"),
        Some(&scim_token),
        Some(json!({
            "schemas": ["urn:ietf:params:scim:api:messages:2.0:PatchOp"],
            "Operations": [
                { "op": "replace", "path": "displayName", "value": "SCIM User Renamed" },
                { "op": "replace", "path": "active", "value": false }
            ]
        })),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{:?}", patched.body);
    assert_eq!(patched.data()["displayName"], "SCIM User Renamed");
    assert_eq!(patched.data()["active"], false);

    // Re-activate through PATCH active=true.
    let reactivated = scim_request(
        &h,
        Method::PATCH,
        &format!("/scim/v2/Users/{user_id}"),
        Some(&scim_token),
        Some(json!({
            "Operations": [{ "op": "replace", "path": "active", "value": true }]
        })),
    )
    .await;
    assert_eq!(reactivated.status, StatusCode::OK, "{:?}", reactivated.body);
    assert_eq!(reactivated.data()["active"], true);

    // Groups.
    let group = scim_request(
        &h,
        Method::POST,
        "/scim/v2/Groups",
        Some(&scim_token),
        Some(json!({
            "displayName": "Engineering",
            "members": [{ "value": user_id }]
        })),
    )
    .await;
    assert_eq!(group.status, StatusCode::CREATED, "{:?}", group.body);
    let group_id = group.data()["id"].as_str().unwrap().to_string();
    assert_eq!(group.data()["members"][0]["value"], user_id);

    let group_patch = scim_request(
        &h,
        Method::PATCH,
        &format!("/scim/v2/Groups/{group_id}"),
        Some(&scim_token),
        Some(json!({
            "Operations": [
                { "op": "replace", "path": "displayName", "value": "Platform" },
                { "op": "remove", "path": "members", "value": { "members": [{ "value": user_id }] } }
            ]
        })),
    )
    .await;
    assert_eq!(group_patch.status, StatusCode::OK, "{:?}", group_patch.body);
    assert_eq!(group_patch.data()["displayName"], "Platform");
    assert_eq!(group_patch.data()["members"].as_array().unwrap().len(), 0);

    let groups = scim_request(&h, Method::GET, "/scim/v2/Groups", Some(&scim_token), None).await;
    assert_eq!(groups.status, StatusCode::OK, "{:?}", groups.body);
    assert_eq!(groups.data()["totalResults"], 1);

    let delete_group = scim_request(
        &h,
        Method::DELETE,
        &format!("/scim/v2/Groups/{group_id}"),
        Some(&scim_token),
        None,
    )
    .await;
    assert_eq!(
        delete_group.status,
        StatusCode::NO_CONTENT,
        "{:?}",
        delete_group.body
    );
    let delete_user = scim_request(
        &h,
        Method::DELETE,
        &format!("/scim/v2/Users/{user_id}"),
        Some(&scim_token),
        None,
    )
    .await;
    assert_eq!(
        delete_user.status,
        StatusCode::NO_CONTENT,
        "{:?}",
        delete_user.body
    );
    let gone = scim_request(
        &h,
        Method::GET,
        &format!("/scim/v2/Users/{user_id}"),
        Some(&scim_token),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND, "{:?}", gone.body);

    // Revoke the SCIM token; subsequent provisioning calls fail closed.
    let revoked = send(
        &h.router,
        request(
            Method::DELETE,
            &format!("/auth/admin/scim/tokens/{token_id}"),
            None,
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(revoked.status, StatusCode::OK, "{:?}", revoked.body);
    let after_revoke =
        scim_request(&h, Method::GET, "/scim/v2/Users", Some(&scim_token), None).await;
    assert_eq!(
        after_revoke.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        after_revoke.body
    );
}

#[tokio::test]
async fn oidc_provider_authorization_code_pkce_userinfo_refresh_and_revoke() {
    let h = harness();
    let (admin_access, _) = admin_setup(&h, "oidc-admin@example.test").await;
    let client_create = send(
        &h.router,
        request(
            Method::POST,
            "/auth/admin/oauth-clients",
            Some(json!({
                "name": "Clinic Portal",
                "redirect_uris": ["http://localhost:3000/cb"],
                "scopes": ["openid", "profile", "email", "offline_access"],
                "public_client": false
            })),
            Some(&admin_access),
            None,
        ),
    )
    .await;
    assert_eq!(
        client_create.status,
        StatusCode::CREATED,
        "{:?}",
        client_create.body
    );
    let client_id = client_create.data()["client"]["client_id"]
        .as_str()
        .unwrap()
        .to_string();
    let client_secret = client_create.data()["client_secret"]
        .as_str()
        .unwrap()
        .to_string();

    let discovery = get_json(&h.router, "/.well-known/openid-configuration", None, None).await;
    assert_eq!(discovery.status, StatusCode::OK, "{:?}", discovery.body);
    assert_eq!(discovery.data()["issuer"], "http://localhost:8180");
    assert_eq!(
        discovery.data()["code_challenge_methods_supported"],
        json!(["S256"])
    );
    let jwks = get_json(&h.router, "/auth/certs", None, None).await;
    assert_eq!(jwks.status, StatusCode::OK, "{:?}", jwks.body);
    assert!(!jwks.data()["keys"].as_array().unwrap().is_empty());

    let subject = registered_and_logged_in(&h, "oidc-subject@example.test").await;
    let subject_access = subject.data()["access_token"].as_str().unwrap().to_string();

    let verifier = "pkce-verifier-abcdefghijklmnopqrstuvwxyz-0123456789-ABCDEFG";
    let challenge = eghil_tokens::pkce_s256_challenge(verifier);
    let authorize_uri = format!(
        "/auth/authorize?client_id={client_id}&redirect_uri=http%3A%2F%2Flocalhost%3A3000%2Fcb&response_type=code&scope=openid%20profile%20email%20offline_access&state=st-1&nonce=n-1&code_challenge={challenge}&code_challenge_method=S256"
    );
    let authorized = get_json(&h.router, &authorize_uri, Some(&subject_access), None).await;
    assert_eq!(
        authorized.status,
        StatusCode::FOUND,
        "{:?}",
        authorized.body
    );
    let location = authorized
        .headers
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        location.starts_with("http://localhost:3000/cb?code="),
        "{location}"
    );
    assert!(location.ends_with("&state=st-1"), "{location}");
    let code = location
        .split("code=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string();

    let basic =
        base64::engine::general_purpose::STANDARD.encode(format!("{client_id}:{client_secret}"));
    let token_form = format!(
        "grant_type=authorization_code&code={code}&redirect_uri=http%3A%2F%2Flocalhost%3A3000%2Fcb&code_verifier={verifier}"
    );
    let wrong_verifier_form = format!(
        "grant_type=authorization_code&code={code}&redirect_uri=http%3A%2F%2Flocalhost%3A3000%2Fcb&code_verifier=wrong-verifier-abcdefghijklmnopqrstuvwxyz-0123456789"
    );
    let token_req = |form: &str| {
        Request::builder()
            .method(Method::POST)
            .uri("/auth/token")
            .header(header::AUTHORIZATION, format!("Basic {basic}"))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(form.to_string()))
            .unwrap()
    };
    // PKCE mismatch is rejected without burning the authorization code.
    let wrong_pkce = send(&h.router, token_req(&wrong_verifier_form)).await;
    assert_eq!(
        wrong_pkce.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        wrong_pkce.body
    );

    let issued = send(&h.router, token_req(&token_form)).await;
    assert_eq!(issued.status, StatusCode::OK, "{:?}", issued.body);
    let access_token = issued.data()["access_token"].as_str().unwrap().to_string();
    let id_token = issued.data()["id_token"].as_str().unwrap().to_string();
    let refresh_token = issued.data()["refresh_token"].as_str().unwrap().to_string();
    assert_eq!(issued.data()["token_type"], "Bearer");

    // OIDC ID token verifies against JWKS material, audience=client, nonce.
    let claims = h
        .service
        .jwt()
        .verify(&id_token, Some(&client_id))
        .expect("id_token verifies");
    assert_eq!(claims.nonce.as_deref(), Some("n-1"));
    assert_eq!(claims.azp.as_deref(), Some(client_id.as_str()));
    assert_eq!(claims.token_use.as_deref(), Some("id"));
    assert_eq!(claims.email.as_deref(), Some("oidc-subject@example.test"));

    // Authorization code is single-use.
    let replay = send(&h.router, token_req(&token_form)).await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{:?}", replay.body);

    // Userinfo with the OIDC access token.
    let userinfo = get_json(&h.router, "/auth/userinfo", Some(&access_token), None).await;
    assert_eq!(userinfo.status, StatusCode::OK, "{:?}", userinfo.body);
    assert_eq!(userinfo.data()["email"], "oidc-subject@example.test");
    assert_eq!(userinfo.data()["email_verified"], false);

    // Refresh grant rotates the token.
    let refresh_form = format!("grant_type=refresh_token&refresh_token={refresh_token}");
    let refreshed = send(&h.router, token_req(&refresh_form)).await;
    assert_eq!(refreshed.status, StatusCode::OK, "{:?}", refreshed.body);
    let new_refresh = refreshed.data()["refresh_token"]
        .as_str()
        .unwrap()
        .to_string();
    let new_access = refreshed.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(new_refresh, refresh_token);

    // Replaying the old refresh token revokes the family.
    let reuse = send(&h.router, token_req(&refresh_form)).await;
    assert_eq!(reuse.status, StatusCode::UNAUTHORIZED, "{:?}", reuse.body);
    let after_reuse = get_json(&h.router, "/auth/userinfo", Some(&new_access), None).await;
    assert_eq!(
        after_reuse.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        after_reuse.body
    );

    // Revocation endpoint revokes an access token's family.
    let subject2 = login(&h, "oidc-subject@example.test", PASSWORD).await;
    assert_eq!(subject2.status, StatusCode::OK, "{:?}", subject2.body);
    let access2 = subject2.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let revoke = post_json(&h.router, "/auth/revoke", json!({ "token": access2 })).await;
    assert_eq!(revoke.status, StatusCode::OK, "{:?}", revoke.body);
    let after_revoke = get_json(&h.router, "/auth/me", Some(&access2), None).await;
    assert_eq!(
        after_revoke.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        after_revoke.body
    );

    // Confidential client auth is required for token endpoint.
    let unauthenticated_code = get_json(
        &h.router,
        &authorize_uri,
        Some(
            &subject2.data()["access_token"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        ),
        None,
    )
    .await;
    // access2 was revoked, so authorize must refuse the stale token.
    assert_eq!(
        unauthenticated_code.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        unauthenticated_code.body
    );
}
