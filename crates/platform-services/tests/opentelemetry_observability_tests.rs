//! Integration tests for OpenTelemetry Distributed Tracing, Redaction & Prometheus Metrics (OBS-001, OBS-002, P9.5).

use platform_services::observability::{
    redact_sensitive_data, PrometheusMetricsRegistry, W3cTraceContext,
};

#[test]
fn test_w3c_trace_context_propagation() {
    let root = W3cTraceContext::new();
    let header_str = root.to_traceparent();
    assert!(header_str.starts_with("00-"));

    // Parse incoming traceparent header
    let parsed =
        W3cTraceContext::from_traceparent(&header_str).expect("Valid W3C traceparent parsing");
    assert_eq!(parsed.trace_id, root.trace_id);
    assert_eq!(parsed.span_id, root.span_id);
    assert!(parsed.sampled);

    // Create child span: same trace ID, new span ID, parent referenced
    let (child, parent_span) = root.create_child_span();
    assert_eq!(child.trace_id, root.trace_id);
    assert_ne!(child.span_id, root.span_id);
    assert_eq!(parent_span, root.span_id);
}

#[test]
fn test_telemetry_sensitive_data_redaction_obs_001() {
    // 1. Bearer token in authorization header or logs
    let raw_header =
        "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.secretpayload rest_of_line";
    let redacted_header = redact_sensitive_data(raw_header);
    assert!(redacted_header.contains("Authorization: Bearer [REDACTED] rest_of_line"));
    assert!(!redacted_header.contains("secretpayload"));

    // 2. Sensitive JSON fields
    let raw_json =
        r#"{"username": "alice", "password": "SuperSecretPassword123!", "role": "admin"}"#;
    let redacted_json = redact_sensitive_data(raw_json);
    assert!(redacted_json.contains(r#""password": "[REDACTED]""#));
    assert!(!redacted_json.contains("SuperSecretPassword123!"));
}

#[test]
fn test_telemetry_redacts_all_occurrences_and_json_variants() {
    let raw = concat!(
        "first: Bearer token-one, second: bearer token-two, ",
        r#"{"Password" : "p1", "api_key": "k1", "apiKey": "k2", "secret" : "s1", "ssn": 123456789}"#
    );
    let redacted = redact_sensitive_data(raw);
    for secret in [
        "token-one",
        "token-two",
        "p1",
        "k1",
        "k2",
        "s1",
        "123456789",
    ] {
        assert!(!redacted.contains(secret), "leaked {secret}: {redacted}");
    }
    assert_eq!(redacted.matches("[REDACTED]").count(), 7);

    let kv = redact_sensitive_data("user=alice password=hidden secret: also-hidden");
    assert!(!kv.contains("hidden"));
    assert!(kv.contains("user=alice"));
}

#[tokio::test]
async fn test_prometheus_metrics_bounded_cardinality_obs_002() {
    let registry = PrometheusMetricsRegistry::new();

    // Increment standard bounded metrics
    registry
        .increment_counter(
            "eghil_http_requests_total",
            &[("method", "GET"), ("status", "200")],
            10,
        )
        .await;
    registry
        .increment_counter(
            "eghil_http_requests_total",
            &[("method", "POST"), ("status", "201")],
            5,
        )
        .await;
    registry
        .increment_counter("eghil_cache_hits_total", &[("cache", "identity")], 42)
        .await;

    let exposition = registry.render_prometheus_exposition().await;

    assert!(exposition.contains("# HELP eghil_metrics"));
    assert!(exposition.contains("# TYPE eghil_metrics counter"));
    assert!(exposition.contains(r#"eghil_http_requests_total{method="GET",status="200"} 10"#));
    assert!(exposition.contains(r#"eghil_http_requests_total{method="POST",status="201"} 5"#));
    assert!(exposition.contains(r#"eghil_cache_hits_total{cache="identity"} 42"#));
}
