mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn otp_login_lazy_registration_is_single_use_and_bounded() {
    let h = harness();
    let email = "otp-new@example.test";
    let requested = post_json(
        &h.router,
        "/auth/otp/request",
        json!({ "identifier": email, "tenant": "dev", "purpose": "login" }),
    )
    .await;
    assert_eq!(requested.status, StatusCode::OK, "{:?}", requested.body);
    let session_id = requested.data()["session_id"].as_str().unwrap().to_string();
    let code = requested.data()["code"]
        .as_str()
        .expect("expose_test_codes")
        .to_string();
    assert_eq!(requested.data()["delivery_method"], "email");
    let sent_to = requested.data()["sent_to"].as_str().unwrap();
    assert!(sent_to.starts_with("ot") && sent_to.ends_with("@example.test"));
    assert!(!sent_to.contains("otp-new"));

    // Wrong codes are rejected without consuming the challenge.
    for _ in 0..2 {
        let wrong = post_json(
            &h.router,
            "/auth/otp/verify",
            json!({ "session_id": session_id, "otp": "000000" }),
        )
        .await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "{:?}", wrong.body);
        assert_eq!(wrong.data()["verified"], false);
    }

    let verified = post_json(
        &h.router,
        "/auth/otp/verify",
        json!({ "session_id": session_id, "otp": code }),
    )
    .await;
    assert_eq!(verified.status, StatusCode::OK, "{:?}", verified.body);
    assert_eq!(verified.data()["verified"], true);
    assert_eq!(verified.data()["is_new_user"], true);
    assert_eq!(verified.data()["is_profile_complete"], false);
    let access = verified.data()["access_token"]
        .as_str()
        .expect("tokens issued")
        .to_string();
    let refresh = verified.data()["refresh_token"]
        .as_str()
        .expect("refresh issued")
        .to_string();
    assert!(!refresh.is_empty());
    assert!(verified.cookie_header().is_some());

    let me = get_json(&h.router, "/auth/me", Some(&access), None).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert_eq!(me.data()["email"], email);
    assert_eq!(me.data()["email_verified"], true);
    assert_eq!(me.data()["profile_complete"], false);

    // Replay is denied.
    let replay = post_json(
        &h.router,
        "/auth/otp/verify",
        json!({ "session_id": session_id, "otp": code }),
    )
    .await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{:?}", replay.body);

    // Five wrong attempts exhaust a challenge; a later correct code fails too.
    let requested2 = post_json(
        &h.router,
        "/auth/otp/request",
        json!({ "identifier": email, "tenant": "dev", "purpose": "login" }),
    )
    .await;
    let session2 = requested2.data()["session_id"]
        .as_str()
        .unwrap()
        .to_string();
    let code2 = requested2.data()["code"].as_str().unwrap().to_string();
    for _ in 0..5 {
        let wrong = post_json(
            &h.router,
            "/auth/otp/verify",
            json!({ "session_id": session2, "otp": "111111" }),
        )
        .await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "{:?}", wrong.body);
    }
    let exhausted = post_json(
        &h.router,
        "/auth/otp/verify",
        json!({ "session_id": session2, "otp": code2 }),
    )
    .await;
    assert_eq!(
        exhausted.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        exhausted.body
    );
}

#[tokio::test]
async fn magic_link_and_profile_completion_turn_lazy_user_into_password_account() {
    let h = harness();
    let email = "magic@example.test";
    let lazy = post_json(
        &h.router,
        "/auth/register/lazy",
        json!({ "identifier": email, "tenant": "dev" }),
    )
    .await;
    assert_eq!(lazy.status, StatusCode::OK, "{:?}", lazy.body);
    assert_eq!(lazy.data()["is_new"], true);
    let lazy_again = post_json(
        &h.router,
        "/auth/register/lazy",
        json!({ "identifier": email, "tenant": "dev" }),
    )
    .await;
    assert_eq!(lazy_again.data()["is_new"], false);

    let link_req = post_json(
        &h.router,
        "/auth/magic-link/request",
        json!({ "identifier": email, "tenant": "dev" }),
    )
    .await;
    assert_eq!(link_req.status, StatusCode::OK, "{:?}", link_req.body);
    let token = link_req.data()["token"]
        .as_str()
        .expect("magic token")
        .to_string();

    let consumed = get_json(
        &h.router,
        &format!("/auth/magic-link/consume?token={token}"),
        None,
        None,
    )
    .await;
    assert_eq!(consumed.status, StatusCode::OK, "{:?}", consumed.body);
    assert_eq!(consumed.data()["verified"], true);
    assert_eq!(consumed.data()["is_new_user"], false);
    assert_eq!(consumed.data()["is_profile_complete"], false);
    let access = consumed.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    let replay = post_json(
        &h.router,
        "/auth/magic-link/consume",
        json!({ "token": token }),
    )
    .await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{:?}", replay.body);

    // Complete the profile and set a password.
    let profile = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/profile/complete",
            Some(json!({
                "password": PASSWORD,
                "profile": { "display_name": "Magic User", "timezone": "UTC" }
            })),
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(profile.status, StatusCode::OK, "{:?}", profile.body);
    assert_eq!(profile.data()["success"], true);
    assert_eq!(profile.data()["user"]["profile_complete"], true);

    // The account can now sign in with the password.
    let signed_in = login(&h, email, PASSWORD).await;
    assert_eq!(signed_in.status, StatusCode::OK, "{:?}", signed_in.body);
    assert_eq!(signed_in.data()["user"]["profile_complete"], true);
}

#[tokio::test]
async fn totp_login_recovery_codes_and_disable() {
    let h = harness();
    let email = "mfa@example.test";
    let login_reply = registered_and_logged_in(&h, email).await;
    let access = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let principal_id =
        uuid::Uuid::parse_str(login_reply.data()["principal_id"].as_str().unwrap()).unwrap();
    let principal = eghil_foundation::PrincipalId::from_uuid(principal_id);

    let setup = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/mfa/totp/setup",
            None,
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(setup.status, StatusCode::OK, "{:?}", setup.body);
    let setup_obj: eghil_auth::TotpSetup =
        serde_json::from_value(setup.data().clone()).expect("setup shape");
    assert!(!setup_obj.secret.is_empty());
    assert!(setup_obj.otpauth_uri.starts_with("otpauth://totp/"));

    let code = h
        .service
        .totp_current_code_for_test(principal)
        .expect("current code");
    let confirm = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/mfa/totp/confirm",
            Some(json!({ "code": code })),
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(confirm.status, StatusCode::OK, "{:?}", confirm.body);
    let confirm_obj: eghil_auth::TotpConfirm =
        serde_json::from_value(confirm.data().clone()).expect("confirm shape");
    assert!(confirm_obj.confirmed);
    assert_eq!(confirm_obj.recovery_codes.len(), 10);

    // Password login now stops at the MFA gate; the same TOTP step used for
    // confirmation must still be accepted for login.
    let gated = login(&h, email, PASSWORD).await;
    assert_eq!(gated.status, StatusCode::OK, "{:?}", gated.body);
    assert_eq!(gated.data()["requires_mfa"], true);
    assert!(gated.data()["access_token"].is_null());
    let ticket = gated.data()["mfa_ticket"]
        .as_str()
        .expect("mfa ticket")
        .to_string();
    let methods: Vec<String> = serde_json::from_value(gated.data()["mfa_methods"].clone()).unwrap();
    assert!(methods.contains(&"totp".to_string()));
    assert!(methods.contains(&"recovery".to_string()));

    let code = h
        .service
        .totp_current_code_for_test(principal)
        .expect("current code");
    let verified = post_json(
        &h.router,
        "/auth/mfa/verify",
        json!({ "ticket": ticket, "code": code, "method": "totp" }),
    )
    .await;
    assert_eq!(verified.status, StatusCode::OK, "{:?}", verified.body);
    assert_eq!(verified.data()["requires_mfa"], false);
    assert!(verified.data()["access_token"].as_str().is_some());

    // The ticket is single-use.
    let replay = post_json(
        &h.router,
        "/auth/mfa/verify",
        json!({ "ticket": ticket, "code": code, "method": "totp" }),
    )
    .await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{:?}", replay.body);

    // Recovery code completes a fresh MFA gate once and only once.
    let gated2 = login(&h, email, PASSWORD).await;
    let ticket2 = gated2.data()["mfa_ticket"].as_str().unwrap().to_string();
    let recovery = confirm_obj.recovery_codes[0].clone();
    let verified2 = post_json(
        &h.router,
        "/auth/mfa/verify",
        json!({ "ticket": ticket2, "code": recovery, "method": "recovery" }),
    )
    .await;
    assert_eq!(verified2.status, StatusCode::OK, "{:?}", verified2.body);
    let gated3 = login(&h, email, PASSWORD).await;
    let ticket3 = gated3.data()["mfa_ticket"].as_str().unwrap().to_string();
    let reused = post_json(
        &h.router,
        "/auth/mfa/verify",
        json!({ "ticket": ticket3, "code": recovery, "method": "recovery" }),
    )
    .await;
    assert_eq!(reused.status, StatusCode::UNAUTHORIZED, "{:?}", reused.body);

    let status = get_json(&h.router, "/auth/mfa/status", Some(&access), None).await;
    assert_eq!(status.status, StatusCode::OK, "{:?}", status.body);
    assert_eq!(status.data()["totp_enabled"], true);

    let code = h
        .service
        .totp_current_code_for_test(principal)
        .expect("current code");
    let disabled = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/mfa/totp/disable",
            Some(json!({ "code": code })),
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(disabled.status, StatusCode::OK, "{:?}", disabled.body);
    let login_after = login(&h, email, PASSWORD).await;
    assert_eq!(login_after.status, StatusCode::OK, "{:?}", login_after.body);
    assert_eq!(login_after.data()["requires_mfa"], false);
}

#[tokio::test]
async fn auth_flow_state_machine_completes_login() {
    let h = harness();
    let email = "flow@example.test";
    assert_eq!(register(&h, email).await.status, StatusCode::CREATED);

    let started = post_json(
        &h.router,
        "/auth/flow/start",
        json!({ "flow_type": "login", "tenant": "dev" }),
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{:?}", started.body);
    assert_eq!(started.data()["state"], "identify");
    assert_eq!(started.data()["next_step"], "submit_identifier");
    let flow_id = started.data()["flow_id"].as_str().unwrap().to_string();

    let identified = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({ "action": "submit_identifier", "data": { "identifier": email } }),
    )
    .await;
    assert_eq!(identified.status, StatusCode::OK, "{:?}", identified.body);
    assert_eq!(identified.data()["state"], "authenticate");
    assert_eq!(identified.data()["next_step"], "submit_password");

    // A wrong password records a soft error without destroying the flow.
    let bad = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({ "action": "submit_password", "data": { "password": "Wrong-horse-99!" } }),
    )
    .await;
    assert_eq!(bad.status, StatusCode::OK, "{:?}", bad.body);
    assert_eq!(bad.data()["state"], "authenticate");
    assert!(bad.data()["error"].as_str().is_some());

    let done = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/submit"),
        json!({ "action": "submit_password", "data": { "password": PASSWORD } }),
    )
    .await;
    assert_eq!(done.status, StatusCode::OK, "{:?}", done.body);
    assert_eq!(done.data()["state"], "success");
    assert!(done.data()["result"]["access_token"].as_str().is_some());

    let fetched = get_json(&h.router, &format!("/auth/flow/{flow_id}"), None, None).await;
    assert_eq!(fetched.status, StatusCode::OK, "{:?}", fetched.body);
    assert_eq!(fetched.data()["state"], "success");

    let unknown_action = post_json(
        &h.router,
        &format!("/auth/flow/{flow_id}/resume"),
        json!({ "action": "explode", "data": {} }),
    )
    .await;
    assert_eq!(
        unknown_action.status,
        StatusCode::BAD_REQUEST,
        "{:?}",
        unknown_action.body
    );

    let missing = get_json(&h.router, "/auth/flow/does-not-exist", None, None).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{:?}", missing.body);
}
