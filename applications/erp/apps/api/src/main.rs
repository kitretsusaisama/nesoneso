use std::path::Path;
use std::time::Duration;

use axum::middleware;
use eghil_framework::eghil_config::Environment;
use eghil_framework::SecurityHeaders;
use eghil_observability::{ObservabilityRuntime, ServiceIdentity, TelemetryConfig};
use erp_api::{router, ApiState};
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg_path = std::env::var("EGHIL_CONFIG").unwrap_or_else(|_| "config/dev.toml".into());
    let cfg = eghil_framework::PlatformConfig::load(Some(Path::new(&cfg_path)))?.freeze();

    let mut telemetry_config = TelemetryConfig::from_section(cfg.telemetry());
    if cfg.telemetry().and_then(|s| s.get("format")).is_none() {
        telemetry_config.format =
            if cfg.app().env.is_prod() || matches!(cfg.app().env, Environment::Staging) {
                "json".into()
            } else {
                "pretty".into()
            };
    }
    if let Ok(level) = std::env::var("RUST_LOG") {
        telemetry_config.level = level;
    }
    telemetry_config.apply_env();
    telemetry_config.rebase(&std::env::current_dir()?);
    let telemetry = ObservabilityRuntime::new(
        telemetry_config,
        ServiceIdentity::new("eghil-erp-api", cfg.app().env.as_str()),
        &[],
    )?;
    telemetry.start()?;

    let skip_db = std::env::var("EGHIL_ERP_SKIP_DB").ok().as_deref() == Some("1");
    let pool = if skip_db {
        ErpTenantPool::lazy("postgres://invalid:invalid@127.0.0.1:1/none")?
    } else {
        match cfg.database() {
            Some(database) => {
                ErpTenantPool::connect(&database.url, database.max_connections).await?
            }
            None => {
                return Err(
                    "config [database] section is required unless EGHIL_ERP_SKIP_DB=1".into(),
                )
            }
        }
    };
    let erp = ErpState::new(pool);
    let app_state = ApiState::from_erp_state(erp);

    let security = cfg.security();
    let headers = SecurityHeaders {
        enabled: security.headers.enabled,
        hsts_max_age_secs: security.headers.hsts_max_age_secs,
        hsts_include_subdomains: security.headers.hsts_include_subdomains,
        csp: security.headers.csp.clone(),
        referrer_policy: security.headers.referrer_policy.clone(),
    };
    let app = router(app_state).layer(middleware::from_fn_with_state(
        headers,
        eghil_http::security_headers_fn,
    ));

    let addr: std::net::SocketAddr = cfg.app().listen.parse()?;
    tracing::info!(%addr, "eghil-erp-api listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    telemetry.shutdown(Duration::from_secs(5));
    Ok(())
}
