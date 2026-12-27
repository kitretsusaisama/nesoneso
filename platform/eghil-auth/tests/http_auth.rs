mod common;

use axum::http::{Method, StatusCode};
use common::*;
use eghil_auth::AuthConfig;
use serde_json::json;

#[tokio::test]
async fn register_login_me_refresh_rotation_reuse_and_logout() {
    let h = harness();
    let email = "alice@example.test";
    let login_reply = registered_and_logged_in(&h, email).await;
    let access = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let refresh = login_reply.data()["refresh_token"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        login_reply.cookie_header().is_some(),
        "session cookie issued"
    );
    assert_eq!(login_reply.data()["user"]["email"], email);

    // Bearer token reaches /auth/me.
    let me = get_json(&h.router, "/auth/me", Some(&access), None).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert_eq!(me.data()["email"], email);
    assert_eq!(me.data()["email_verified"], false);

    // Session cookie also resolves the principal.
    let cookie = login_reply.cookie_header().unwrap();
    let me_cookie = get_json(&h.router, "/auth/me", None, Some(&cookie)).await;
    assert_eq!(me_cookie.status, StatusCode::OK, "{:?}", me_cookie.body);
    assert_eq!(me_cookie.data()["email"], email);

    // Refresh rotates the token and issues a fresh access token.
    let rotated = post_json(
        &h.router,
        "/auth/refresh",
        json!({ "refresh_token": refresh }),
    )
    .await;
    assert_eq!(rotated.status, StatusCode::OK, "{:?}", rotated.body);
    let new_refresh = rotated.data()["refresh_token"]
        .as_str()
        .unwrap()
        .to_string();
    let new_access = rotated.data()["access_token"].as_str().unwrap().to_string();
    assert_ne!(new_refresh, refresh);
    assert_ne!(new_access, access);

    // Replaying the consumed token fails closed AND revokes the family.
    let reuse = post_json(
        &h.router,
        "/auth/refresh",
        json!({ "refresh_token": refresh }),
    )
    .await;
    assert_eq!(reuse.status, StatusCode::UNAUTHORIZED, "{:?}", reuse.body);
    let after_reuse = get_json(&h.router, "/auth/me", Some(&new_access), None).await;
    assert_eq!(
        after_reuse.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        after_reuse.body
    );
    let new_refresh_after = post_json(
        &h.router,
        "/auth/refresh",
        json!({ "refresh_token": new_refresh }),
    )
    .await;
    assert_eq!(
        new_refresh_after.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        new_refresh_after.body
    );

    // A fresh login issues a new family; logout revokes it.
    let login_second = login(&h, email, PASSWORD).await;
    assert_eq!(
        login_second.status,
        StatusCode::OK,
        "{:?}",
        login_second.body
    );
    let access2 = login_second.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let refresh2 = login_second.data()["refresh_token"]
        .as_str()
        .unwrap()
        .to_string();
    let out = send(
        &h.router,
        request(
            Method::POST,
            "/auth/logout",
            Some(json!({ "refresh_token": refresh2 })),
            Some(&access2),
            login_second.cookie_header().as_deref(),
        ),
    )
    .await;
    assert_eq!(out.status, StatusCode::OK, "{:?}", out.body);
    let me_after = get_json(&h.router, "/auth/me", Some(&access2), None).await;
    assert_eq!(
        me_after.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        me_after.body
    );
    let refresh_after = post_json(
        &h.router,
        "/auth/refresh",
        json!({ "refresh_token": refresh2 }),
    )
    .await;
    assert_eq!(
        refresh_after.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        refresh_after.body
    );

    // Audit trail captures the security-critical events.
    assert!(!h.audit.events_named("auth.register").is_empty());
    assert!(!h.audit.events_named("auth.login.success").is_empty());
    assert!(!h.audit.events_named("auth.token.refresh_reuse").is_empty());
    assert!(!h.audit.events_named("auth.session.revoked").is_empty());
}

#[tokio::test]
async fn duplicate_registration_conflicts_and_weak_passwords_are_rejected() {
    let h = harness();
    let weak = post_json(
        &h.router,
        "/auth/register",
        json!({ "email": "weak@example.test", "password": "short", "tenant": "dev" }),
    )
    .await;
    assert_eq!(weak.status, StatusCode::BAD_REQUEST, "{:?}", weak.body);

    let bad_email = post_json(
        &h.router,
        "/auth/register",
        json!({ "email": "nope", "password": PASSWORD, "tenant": "dev" }),
    )
    .await;
    assert_eq!(
        bad_email.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        bad_email.body
    );

    let ok = register(&h, "dup@example.test").await;
    assert_eq!(ok.status, StatusCode::CREATED, "{:?}", ok.body);
    let dup = register(&h, "DUP@example.test").await;
    assert_eq!(dup.status, StatusCode::CONFLICT, "{:?}", dup.body);
}

#[tokio::test]
async fn lockout_after_failed_attempts_and_uniform_unknown_account_error() {
    let mut cfg = AuthConfig::default();
    cfg.expose_test_codes = true;
    cfg.max_failed_logins = 3;
    cfg.lockout_secs = 300;
    let h = harness_with(cfg);
    let email = "lock@example.test";
    assert_eq!(register(&h, email).await.status, StatusCode::CREATED);

    // Unknown accounts and wrong passwords produce the same status/body class.
    let unknown = login(&h, "missing@example.test", PASSWORD).await;
    assert_eq!(unknown.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown.error_code(), "AUTH_INVALID_CREDENTIALS");

    for _ in 0..3 {
        let wrong = login(&h, email, "Wrong-horse-99!").await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "{:?}", wrong.body);
        assert_eq!(wrong.error_code(), "AUTH_INVALID_CREDENTIALS");
    }
    // Correct password is refused once the identifier is locked.
    let locked = login(&h, email, PASSWORD).await;
    assert_eq!(locked.status, StatusCode::LOCKED, "{:?}", locked.body);
    assert_eq!(locked.error_code(), "AUTH_ACCOUNT_LOCKED");
}

#[tokio::test]
async fn email_verification_and_password_reset_revoke_old_credentials() {
    let h = harness();
    let email = "verify@example.test";
    let reg = register(&h, email).await;
    assert_eq!(reg.status, StatusCode::CREATED, "{:?}", reg.body);
    let verify_token = reg.data()["verification_token"]
        .as_str()
        .expect("expose_test_codes returns verification token")
        .to_string();

    // Token is single use.
    let confirm = get_json(
        &h.router,
        &format!("/auth/verify/email?token={verify_token}"),
        None,
        None,
    )
    .await;
    assert_eq!(confirm.status, StatusCode::OK, "{:?}", confirm.body);
    assert_eq!(confirm.data()["verified"], true);
    let replay = get_json(
        &h.router,
        &format!("/auth/verify/email?token={verify_token}"),
        None,
        None,
    )
    .await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{:?}", replay.body);

    let login1 = login(&h, email, PASSWORD).await;
    assert_eq!(login1.status, StatusCode::OK, "{:?}", login1.body);
    assert_eq!(login1.data()["user"]["email_verified"], true);
    let access1 = login1.data()["access_token"].as_str().unwrap().to_string();

    // Reset request: unknown address gets the same shape with no token.
    let unknown = post_json(
        &h.router,
        "/auth/password-reset/request",
        json!({ "email": "ghost@example.test" }),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::OK, "{:?}", unknown.body);
    assert_eq!(unknown.data()["sent"], true);
    assert!(unknown.data()["token"].is_null());

    let reset_req = post_json(
        &h.router,
        "/auth/password-reset/request",
        json!({ "email": email }),
    )
    .await;
    assert_eq!(reset_req.status, StatusCode::OK, "{:?}", reset_req.body);
    let reset_token = reset_req.data()["token"]
        .as_str()
        .expect("reset token")
        .to_string();
    let complete = post_json(
        &h.router,
        "/auth/password-reset/complete",
        json!({ "token": reset_token, "new_password": PASSWORD_2 }),
    )
    .await;
    assert_eq!(complete.status, StatusCode::OK, "{:?}", complete.body);
    assert_eq!(complete.data()["reset"], true);

    // Reset revokes existing sessions and rotates the password.
    let old_access = get_json(&h.router, "/auth/me", Some(&access1), None).await;
    assert_eq!(
        old_access.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        old_access.body
    );
    let old_pw = login(&h, email, PASSWORD).await;
    assert_eq!(old_pw.status, StatusCode::UNAUTHORIZED, "{:?}", old_pw.body);
    let new_pw = login(&h, email, PASSWORD_2).await;
    assert_eq!(new_pw.status, StatusCode::OK, "{:?}", new_pw.body);

    // Password change requires the current password and revokes the session.
    let access2 = new_pw.data()["access_token"].as_str().unwrap().to_string();
    let bad_change = send(
        &h.router,
        request(
            Method::POST,
            "/auth/password/change",
            Some(
                json!({ "current_password": "Wrong-horse-99!", "new_password": "Third-horse-55!" }),
            ),
            Some(&access2),
            None,
        ),
    )
    .await;
    assert_eq!(
        bad_change.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        bad_change.body
    );
    let change = send(
        &h.router,
        request(
            Method::POST,
            "/auth/password/change",
            Some(json!({ "current_password": PASSWORD_2, "new_password": "Third-horse-55!" })),
            Some(&access2),
            None,
        ),
    )
    .await;
    assert_eq!(change.status, StatusCode::OK, "{:?}", change.body);
    let revoked = get_json(&h.router, "/auth/me", Some(&access2), None).await;
    assert_eq!(
        revoked.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        revoked.body
    );
}
