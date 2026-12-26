//! Integration tests for Enterprise Connectors, SSRF Defense, and Secret Resolution (Gate P14-CONN).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use platform_services::connectors::{
    ConnectorConfig, ConnectorError, ConnectorOutcome, EnterpriseOutboundConnector,
    InMemorySecretResolver, SecretRef, SsrfError, SsrfGuard,
};
use serde_json::json;

#[test]
fn test_ssrf_guard_blocks_internal_and_cloud_metadata() {
    // Loopback
    assert!(matches!(
        SsrfGuard::validate_url("http://localhost:8080/hook"),
        Err(SsrfError::RestrictedHost(_))
    ));
    assert!(matches!(
        SsrfGuard::validate_url("http://127.0.0.1:3000/api"),
        Err(SsrfError::RestrictedHost(_))
    ));
    assert!(matches!(
        SsrfGuard::validate_url("http://127.255.0.1/status"),
        Err(SsrfError::RestrictedHost(_))
    ));

    // RFC 1918 Private Ranges
    assert!(matches!(
        SsrfGuard::validate_url("http://10.0.1.50/billing"),
        Err(SsrfError::RestrictedHost(_))
    ));
    assert!(matches!(
        SsrfGuard::validate_url("https://172.16.0.1/admin"),
        Err(SsrfError::RestrictedHost(_))
    ));
    assert!(matches!(
        SsrfGuard::validate_url("http://192.168.1.1/router"),
        Err(SsrfError::RestrictedHost(_))
    ));

    // Cloud Metadata endpoint
    assert!(matches!(
        SsrfGuard::validate_url("http://169.254.169.254/latest/meta-data/"),
        Err(SsrfError::RestrictedHost(_))
    ));
    assert!(matches!(
        SsrfGuard::validate_url("http://metadata.google.internal/computeMetadata/v1/"),
        Err(SsrfError::RestrictedHost(_))
    ));

    // IPv6 Loopback
    assert!(matches!(
        SsrfGuard::validate_url("http://[::1]:9000/metrics"),
        Err(SsrfError::RestrictedHost(_))
    ));

    // Public Internet endpoints must succeed
    assert!(SsrfGuard::validate_url("https://api.stripe.com/v1/charges").is_ok());
    assert!(SsrfGuard::validate_url("https://hooks.slack.com/services/T00/B00/X00").is_ok());
    assert!(SsrfGuard::validate_url("https://api.github.com/repos").is_ok());
}

#[test]
fn test_ssrf_guard_normalizes_numeric_hosts_and_rejects_ambiguous_urls() {
    // Userinfo, malformed, and non-http URLs are rejected.
    assert!(SsrfGuard::validate_url("https://user:pass@api.stripe.com/v1").is_err());
    assert!(SsrfGuard::validate_url("http:///etc/passwd").is_err());
    assert!(SsrfGuard::validate_url("ftp://api.stripe.com/file").is_err());
    assert!(SsrfGuard::validate_url("http://api.stripe.com:99999/").is_err());
    assert!(SsrfGuard::validate_url("http://api.stripe.com\\@127.0.0.1/").is_err());
    assert!(SsrfGuard::validate_url("http://exa mple.com/").is_err());

    // Numeric IPv4 aliases resolve to loopback/private and must be blocked.
    for url in [
        "http://2130706433/",
        "http://0x7f000001/",
        "http://0177.0.0.1/",
        "http://127.1/",
        "http://127.0.0.1./",
        "http://[::ffff:127.0.0.1]/",
        "http://localhost./",
        "http://169.254.169.254.nip.io@example.com/",
    ] {
        assert!(
            SsrfGuard::validate_url(url).is_err(),
            "SSRF URL must be rejected: {url}"
        );
    }

    // Malformed numeric host fails closed instead of becoming a DNS name.
    assert!(SsrfGuard::validate_url("http://999.1.1.1/").is_err());
    // Public hosts with ports and trailing FQDN dots remain valid.
    assert!(SsrfGuard::validate_url("https://api.stripe.com.:443/v1").is_ok());
}

#[tokio::test]
async fn test_connector_secret_resolution_and_dispatch() {
    let secret_resolver = Arc::new(InMemorySecretResolver::new());
    secret_resolver.register_vault_secret("stripe_live_key", "sk_live_secret_12345");

    let config = ConnectorConfig {
        endpoint_url: "https://api.stripe.com/v1/charges".to_string(),
        auth_secret: Some(SecretRef::vault("stripe_live_key")),
        max_retries: 2,
        timeout_ms: 5000,
    };

    let connector = EnterpriseOutboundConnector::new(config, secret_resolver)
        .expect("connector initialization must succeed");

    // Token resolved securely without plaintext in config
    let token = connector.resolve_auth_token().unwrap();
    assert_eq!(token, Some("sk_live_secret_12345".to_string()));

    // Successful simulated dispatch
    let payload = json!({ "amount": 2000, "currency": "usd" });
    let outcome = connector
        .dispatch(&payload, |_url, auth, body| async move {
            assert_eq!(auth, Some("sk_live_secret_12345".to_string()));
            assert_eq!(body["amount"], 2000);
            ConnectorOutcome::Success(json!({ "charge_id": "ch_999", "status": "succeeded" }))
        })
        .await
        .unwrap();

    assert_eq!(
        outcome,
        ConnectorOutcome::Success(json!({ "charge_id": "ch_999", "status": "succeeded" }))
    );
}

#[tokio::test]
async fn test_connector_blocks_ssrf_at_construction_and_dispatch() {
    let secret_resolver = Arc::new(InMemorySecretResolver::new());
    let malicious_config = ConnectorConfig {
        endpoint_url: "http://169.254.169.254/latest/meta-data/iam/security-credentials"
            .to_string(),
        auth_secret: None,
        max_retries: 1,
        timeout_ms: 1000,
    };

    let err = EnterpriseOutboundConnector::new(malicious_config, secret_resolver)
        .expect_err("construction with SSRF target must fail fail-closed");

    assert!(matches!(err, ConnectorError::SsrfBlocked(..)));
}

#[tokio::test]
async fn test_connector_transient_retry_and_indeterminate_outcome() {
    let secret_resolver = Arc::new(InMemorySecretResolver::new());
    let config = ConnectorConfig {
        endpoint_url: "https://api.partner.com/webhook".to_string(),
        auth_secret: None,
        max_retries: 2,
        timeout_ms: 3000,
    };

    let connector = EnterpriseOutboundConnector::new(config, secret_resolver).unwrap();

    // 1. Transient error retry exhaustion
    let attempts = Arc::new(AtomicU32::new(0));
    let a1 = Arc::clone(&attempts);
    let outcome = connector
        .dispatch(&json!({}), move |_url, _auth, _body| {
            let a = Arc::clone(&a1);
            async move {
                a.fetch_add(1, Ordering::SeqCst);
                ConnectorOutcome::TransientFailure("503 Service Unavailable".to_string())
            }
        })
        .await
        .unwrap();

    // max_retries = 2 means initial attempt + 2 retries = 3 attempts total
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    assert!(matches!(outcome, ConnectorOutcome::TransientFailure(_)));

    // 2. Indeterminate outcome (e.g. gateway timeout where outcome cannot be confirmed)
    let indet_outcome = connector
        .dispatch(&json!({}), |_url, _auth, _body| async move {
            ConnectorOutcome::Indeterminate("Network socket dropped while awaiting ACK".to_string())
        })
        .await
        .unwrap();

    assert!(matches!(indet_outcome, ConnectorOutcome::Indeterminate(_)));
}
