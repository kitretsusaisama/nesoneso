//! Layered configuration resolution: defaults < file < env < overlay.

use platform_services::configuration::{ConfigOverlay, ConfigResolver, ConfigSource};

#[test]
fn test_config_resolver_merges_partial_file_and_overlay_with_validation() {
    let source = ConfigSource::InMemory("http_port = 9000\n".to_string());
    let mut overlay = ConfigOverlay::new();
    overlay.set("service_name", "billing");
    overlay.set("http_port", "9100");

    let cfg = ConfigResolver::resolve_toml(&source, Some(&overlay)).unwrap();
    assert_eq!(cfg.environment, "development");
    assert_eq!(cfg.service_name, "billing");
    assert_eq!(cfg.http_port, 9100);
}

#[test]
fn test_config_resolver_rejects_invalid_and_unknown_overlay_values() {
    let source = ConfigSource::InMemory(String::new());

    let mut bad_port = ConfigOverlay::new();
    bad_port.set("http_port", "not-a-port");
    assert!(ConfigResolver::resolve_toml(&source, Some(&bad_port)).is_err());

    let mut zero_port = ConfigOverlay::new();
    zero_port.set("http_port", "0");
    assert!(ConfigResolver::resolve_toml(&source, Some(&zero_port)).is_err());

    let mut unknown = ConfigOverlay::new();
    unknown.set("not_a_setting", "value");
    assert!(ConfigResolver::resolve_toml(&source, Some(&unknown)).is_err());

    let mut empty_env = ConfigOverlay::new();
    empty_env.set("environment", " ");
    assert!(ConfigResolver::resolve_toml(&source, Some(&empty_env)).is_err());
}

#[test]
fn test_config_resolver_overlay_takes_precedence_over_file() {
    let source = ConfigSource::InMemory(
        "environment = \"staging\"\nservice_name = \"api\"\nhttp_port = 8081\n".to_string(),
    );
    let mut overlay = ConfigOverlay::for_tenant(kernel::identity::TenantId::new());
    overlay.set("environment", "production");

    let cfg = ConfigResolver::resolve_toml(&source, Some(&overlay)).unwrap();
    assert_eq!(cfg.environment, "production");
    assert_eq!(cfg.service_name, "api");
    assert_eq!(cfg.http_port, 8081);
}
