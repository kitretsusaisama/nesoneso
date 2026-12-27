use std::path::Path;
use std::time::Duration;

use eghil_framework::eghil_config::Environment;
use eghil_observability::{ObservabilityRuntime, ServiceIdentity, TelemetryConfig};
use erp_api::{router, ApiState};
use sqlx::postgres::{PgPool, PgPoolOptions};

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

    let db: Option<PgPool> = if std::env::var("EGHIL_ERP_SKIP_DB").ok().as_deref() == Some("1") {
        None
    } else {
        match cfg.database() {
            Some(database) => Some(
                PgPoolOptions::new()
                    .max_connections(database.max_connections)
                    .connect(&database.url)
                    .await?,
            ),
            None => None,
        }
    };

    let app = router(ApiState { db });
    let addr: std::net::SocketAddr = cfg.app().listen.parse()?;
    tracing::info!(%addr, "eghil-erp-api listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    telemetry.shutdown(Duration::from_secs(5));
    Ok(())
}
