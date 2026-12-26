//! Layered configuration resolution.
//!
//! Precedence: schema defaults < file/source values < environment overrides <
//! tenant/dynamic overlay values. The merged result is validated before return.

use super::config_source::ConfigSource;
use super::overlay::ConfigOverlay;
use super::schema::PlatformConfigSchema;
use kernel::error::AppError;

/// Resolves configuration through layered defaults, files, env, and tenant overlays.
pub struct ConfigResolver;

impl ConfigResolver {
    pub fn resolve_toml(
        source: &ConfigSource,
        overlay: Option<&ConfigOverlay>,
    ) -> Result<PlatformConfigSchema, AppError> {
        let raw = source.read_to_string()?;
        let mut cfg: PlatformConfigSchema = if raw.trim().is_empty() {
            PlatformConfigSchema::default()
        } else {
            toml::from_str(&raw)
                .map_err(|e| AppError::validation(format!("Configuration parse error: {e}")))?
        };

        apply_environment(&mut cfg)?;
        if let Some(overlay) = overlay {
            apply_overlay(&mut cfg, overlay)?;
        }
        cfg.validate()?;
        Ok(cfg)
    }
}

fn apply_environment(cfg: &mut PlatformConfigSchema) -> Result<(), AppError> {
    if let Some(value) = lookup_env(&[
        "EGHIL_ENVIRONMENT",
        "EGHIL_APP_ENV",
        "PLATFORM_ENVIRONMENT",
        "PLATFORM_APP_ENV",
        "APP_ENV",
        "ENVIRONMENT",
    ]) {
        cfg.environment = value;
    }
    if let Some(value) = lookup_env(&[
        "EGHIL_SERVICE_NAME",
        "EGHIL_APP_NAME",
        "PLATFORM_SERVICE_NAME",
        "SERVICE_NAME",
    ]) {
        cfg.service_name = value;
    }
    if let Some(value) = lookup_env(&[
        "EGHIL_HTTP_PORT",
        "EGHIL_PORT",
        "PLATFORM_HTTP_PORT",
        "PLATFORM_PORT",
        "HTTP_PORT",
        "PORT",
    ]) {
        cfg.http_port = parse_port(&value, "environment")?;
    }
    Ok(())
}

fn apply_overlay(cfg: &mut PlatformConfigSchema, overlay: &ConfigOverlay) -> Result<(), AppError> {
    for (key, value) in &overlay.values {
        let normalized = normalize_key(key);
        let canonical = normalized
            .strip_prefix("eghil_")
            .or_else(|| normalized.strip_prefix("platform_"))
            .unwrap_or(normalized.as_str());
        match canonical {
            "environment" | "appenv" | "app_env" => {
                cfg.environment = value.clone();
            }
            "service_name" | "servicename" | "appname" => {
                cfg.service_name = value.clone();
            }
            "http_port" | "httpport" | "port" => {
                cfg.http_port = parse_port(value, key)?;
            }
            _ => {
                return Err(AppError::validation(format!(
                    "Unknown configuration overlay key: '{key}'"
                )));
            }
        }
    }
    Ok(())
}

fn lookup_env(keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        std::env::var(key)
            .ok()
            .filter(|value| !value.trim().is_empty())
    })
}

fn parse_port(value: &str, source: &str) -> Result<u16, AppError> {
    value.trim().parse::<u16>().map_err(|_| {
        AppError::validation(format!("Invalid HTTP port value '{value}' from {source}"))
    })
}

fn normalize_key(key: &str) -> String {
    key.trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' | '.' => '_',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}
