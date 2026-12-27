mod common;

use axum::http::StatusCode;
use base64::Engine;
use common::*;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use serde_json::json;
use sha2::{Digest, Sha256};

const B64URL: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;

fn b64url(bytes: &[u8]) -> String {
    B64URL.encode(bytes)
}

fn cbor_len(major: u8, len: u64) -> Vec<u8> {
    let base = major << 5;
    if len < 24 {
        vec![base | len as u8]
    } else if len <= u8::MAX as u64 {
        vec![base | 24, len as u8]
    } else if len <= u16::MAX as u64 {
        let mut out = vec![base | 25];
        out.extend_from_slice(&(len as u16).to_be_bytes());
        out
    } else {
        let mut out = vec![base | 26];
        out.extend_from_slice(&(len as u32).to_be_bytes());
        out
    }
}

fn cbor_uint(v: u64) -> Vec<u8> {
    cbor_len(0, v)
}

fn cbor_int(v: i64) -> Vec<u8> {
    if v >= 0 {
        cbor_uint(v as u64)
    } else {
        cbor_len(1, (-1 - v) as u64)
    }
}

fn cbor_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = cbor_len(2, bytes.len() as u64);
    out.extend_from_slice(bytes);
    out
}

fn cbor_text(text: &str) -> Vec<u8> {
    let mut out = cbor_len(3, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
    out
}

fn cbor_map(entries: Vec<(Vec<u8>, Vec<u8>)>) -> Vec<u8> {
    let mut out = cbor_len(5, entries.len() as u64);
    for (key, value) in entries {
        out.extend_from_slice(&key);
        out.extend_from_slice(&value);
    }
    out
}

fn cose_es256(public_key: &[u8]) -> Vec<u8> {
    assert_eq!(public_key.len(), 65);
    assert_eq!(public_key[0], 0x04);
    cbor_map(vec![
        (cbor_int(1), cbor_int(2)),
        (cbor_int(3), cbor_int(-7)),
        (cbor_int(-1), cbor_int(1)),
        (cbor_int(-2), cbor_bytes(&public_key[1..33])),
        (cbor_int(-3), cbor_bytes(&public_key[33..65])),
    ])
}

fn client_data(kind: &str, challenge: &str) -> (Vec<u8>, String) {
    let raw = json!({
        "type": kind,
        "challenge": challenge,
        "origin": "http://localhost:8180",
        "crossOrigin": false
    })
    .to_string();
    (raw.clone().into_bytes(), b64url(&raw.into_bytes()))
}

fn authenticator_data(rp_id: &str, flags: u8, sign_count: u32, tail: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&Sha256::digest(rp_id.as_bytes()));
    out.push(flags);
    out.extend_from_slice(&sign_count.to_be_bytes());
    out.extend_from_slice(tail);
    out
}

#[tokio::test]
async fn passkey_registration_login_monotonic_counter_and_delete() {
    let h = harness();
    let email = "passkey@example.test";
    let login_reply = registered_and_logged_in(&h, email).await;
    let access = login_reply.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    let begin = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/passkeys/register/begin",
            None,
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(begin.status, StatusCode::OK, "{:?}", begin.body);
    let challenge = begin.data()["challenge"].as_str().unwrap().to_string();
    assert_eq!(begin.data()["rp"]["id"], "localhost");
    assert_eq!(begin.data()["attestation"], "none");

    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
    let pair =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap();
    let credential_id = b"test-credential-0000000000000001";
    let cose = cose_es256(pair.public_key().as_ref());

    let tail = {
        let mut tail = vec![0u8; 16]; // aaguid
        tail.extend_from_slice(&(credential_id.len() as u16).to_be_bytes());
        tail.extend_from_slice(credential_id);
        tail.extend_from_slice(&cose);
        tail
    };
    let reg_auth_data = authenticator_data("localhost", 0x41, 0, &tail);
    let attestation = cbor_map(vec![
        (cbor_text("fmt"), cbor_text("none")),
        (cbor_text("attStmt"), cbor_map(vec![])),
        (cbor_text("authData"), cbor_bytes(&reg_auth_data)),
    ]);
    let (_, client_data_b64) = client_data("webauthn.create", &challenge);
    let finish = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/passkeys/register/finish",
            Some(json!({
                "challenge": challenge,
                "credential_id": b64url(credential_id),
                "client_data_json": client_data_b64,
                "attestation_object": b64url(&attestation),
                "name": "Laptop",
                "transports": ["internal"]
            })),
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(finish.status, StatusCode::CREATED, "{:?}", finish.body);
    assert_eq!(finish.data()["passkey"]["name"], "Laptop");
    assert_eq!(finish.data()["passkey"]["sign_count"], 0);

    // Challenge is single-use: resubmitting the same registration fails.
    let replay_registration = send(
        &h.router,
        request(
            axum::http::Method::POST,
            "/auth/passkeys/register/finish",
            Some(json!({
                "challenge": challenge,
                "credential_id": b64url(credential_id),
                "client_data_json": client_data("webauthn.create", &challenge).1,
                "attestation_object": b64url(&attestation)
            })),
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(
        replay_registration.status,
        StatusCode::UNAUTHORIZED,
        "{:?}",
        replay_registration.body
    );

    let list = get_json(&h.router, "/auth/passkeys", Some(&access), None).await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    assert_eq!(list.data()["passkeys"].as_array().unwrap().len(), 1);
    assert_eq!(list.data()["passkeys"][0]["id"], b64url(credential_id));

    // Passkey login assertion.
    let login_begin = post_json(
        &h.router,
        "/auth/passkeys/login/begin",
        json!({ "identifier": email, "tenant": "dev" }),
    )
    .await;
    assert_eq!(login_begin.status, StatusCode::OK, "{:?}", login_begin.body);
    let login_challenge = login_begin.data()["challenge"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        login_begin.data()["allow_credentials"][0]["id"],
        b64url(credential_id)
    );

    let assertion_data = authenticator_data("localhost", 0x01, 1, &[]);
    let (client_raw, client_b64) = client_data("webauthn.get", &login_challenge);
    let mut signed = assertion_data.clone();
    signed.extend_from_slice(&Sha256::digest(&client_raw));
    let signature = pair.sign(&rng, &signed).unwrap();
    let finish_login = post_json(
        &h.router,
        "/auth/passkeys/login/finish",
        json!({
            "challenge": login_challenge,
            "credential_id": b64url(credential_id),
            "authenticator_data": b64url(&assertion_data),
            "client_data_json": client_b64,
            "signature": b64url(signature.as_ref()),
            "tenant": "dev"
        }),
    )
    .await;
    assert_eq!(
        finish_login.status,
        StatusCode::OK,
        "{:?}",
        finish_login.body
    );
    let passkey_access = finish_login.data()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let me = get_json(&h.router, "/auth/me", Some(&passkey_access), None).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert_eq!(me.data()["email"], email);

    // A non-increasing sign counter is rejected even with a valid signature.
    let login_begin2 = post_json(
        &h.router,
        "/auth/passkeys/login/begin",
        json!({ "identifier": email, "tenant": "dev" }),
    )
    .await;
    let challenge2 = login_begin2.data()["challenge"]
        .as_str()
        .unwrap()
        .to_string();
    let stale_data = authenticator_data("localhost", 0x01, 1, &[]);
    let (stale_raw, stale_b64) = client_data("webauthn.get", &challenge2);
    let mut stale_signed = stale_data.clone();
    stale_signed.extend_from_slice(&Sha256::digest(&stale_raw));
    let stale_signature = pair.sign(&rng, &stale_signed).unwrap();
    let stale = post_json(
        &h.router,
        "/auth/passkeys/login/finish",
        json!({
            "challenge": challenge2,
            "credential_id": b64url(credential_id),
            "authenticator_data": b64url(&stale_data),
            "client_data_json": stale_b64,
            "signature": b64url(stale_signature.as_ref()),
            "tenant": "dev"
        }),
    )
    .await;
    assert_eq!(stale.status, StatusCode::UNAUTHORIZED, "{:?}", stale.body);

    // Wrong signature is rejected.
    let login_begin3 = post_json(
        &h.router,
        "/auth/passkeys/login/begin",
        json!({ "identifier": email, "tenant": "dev" }),
    )
    .await;
    let challenge3 = login_begin3.data()["challenge"]
        .as_str()
        .unwrap()
        .to_string();
    let next_data = authenticator_data("localhost", 0x01, 2, &[]);
    let (_, next_b64) = client_data("webauthn.get", &challenge3);
    let bad = post_json(
        &h.router,
        "/auth/passkeys/login/finish",
        json!({
            "challenge": challenge3,
            "credential_id": b64url(credential_id),
            "authenticator_data": b64url(&next_data),
            "client_data_json": next_b64,
            "signature": b64url(&[0u8; 64]),
            "tenant": "dev"
        }),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNAUTHORIZED, "{:?}", bad.body);

    let delete = send(
        &h.router,
        request(
            axum::http::Method::DELETE,
            &format!("/auth/passkeys/{}", b64url(credential_id)),
            None,
            Some(&access),
            None,
        ),
    )
    .await;
    assert_eq!(delete.status, StatusCode::OK, "{:?}", delete.body);
    let empty = get_json(&h.router, "/auth/passkeys", Some(&access), None).await;
    assert_eq!(empty.data()["passkeys"].as_array().unwrap().len(), 0);
    assert!(!h.audit.events_named("auth.passkey.registered").is_empty());
}
