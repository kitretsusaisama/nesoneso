use std::collections::BTreeMap;
use std::path::Path;

use eghil_framework::{AppError, ModuleManifest};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp module registry: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageModule {
    pub module: String,
    pub name: String,
    pub package_name: String,
    pub enabled: bool,
    pub for_admin: bool,
    pub priority: i32,
}

pub async fn package(pool: &PgPool, package_name: &str) -> Result<Option<PackageModule>, AppError> {
    let row: Option<(String, String, String, bool, bool, i32)> = sqlx::query_as(
        "SELECT module, name, package_name, is_enable, for_admin, priority \
         FROM add_ons WHERE module = $1 OR package_name = $1 \
         ORDER BY priority ASC, id ASC LIMIT 1",
    )
    .bind(package_name)
    .fetch_optional(pool)
    .await
    .map_err(pg)?;
    Ok(row.map(
        |(module, name, package_name, enabled, for_admin, priority)| PackageModule {
            module,
            name,
            package_name,
            enabled,
            for_admin,
            priority,
        },
    ))
}

pub async fn is_enabled(pool: &PgPool, user_id: i64, package_name: &str) -> Result<bool, AppError> {
    let Some(module) = package(pool, package_name).await? else {
        return Ok(false);
    };
    if !module.enabled {
        return Ok(false);
    }
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_active_modules WHERE user_id = $1 AND module = $2)",
    )
    .bind(user_id)
    .bind(&module.module)
    .fetch_one(pool)
    .await
    .map_err(pg)?;
    Ok(active)
}

pub fn ensure_enabled(enabled: bool, package_name: &str) -> Result<(), AppError> {
    if enabled {
        Ok(())
    } else {
        Err(AppError::denied(format!(
            "module {package_name} is not enabled"
        )))
    }
}

pub fn load_module_manifests(
    modules_dir: &Path,
) -> Result<BTreeMap<String, ModuleManifest>, AppError> {
    let entries = std::fs::read_dir(modules_dir).map_err(|e| {
        AppError::persistence(format!("read modules dir {}: {e}", modules_dir.display()))
    })?;
    let mut manifests = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(pg)?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let manifest_path = path.join("module.toml");
        if !manifest_path.is_file() {
            continue;
        }
        let raw = std::fs::read_to_string(&manifest_path).map_err(pg)?;
        let manifest = ModuleManifest::from_toml(&raw).map_err(|violation| {
            AppError::validation(format!(
                "invalid module manifest {}: {violation:?}",
                manifest_path.display()
            ))
        })?;
        manifests.insert(manifest.module.name.clone(), manifest);
    }
    Ok(manifests)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_enabled_is_fail_closed() {
        assert!(ensure_enabled(true, "ProductService").is_ok());
        assert!(ensure_enabled(false, "ProductService").is_err());
    }
}
