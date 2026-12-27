#![allow(clippy::result_large_err)]

pub mod auth;
pub mod auth_http;
pub mod compat_pool;
pub mod error;
pub mod module_registry;
pub mod openapi;
pub mod state;
pub mod tenant;

use eghil_framework::ModuleManifest;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_warehouse_routes() {
        let manifest = module_manifest();
        assert_eq!(manifest.module.name, MODULE_NAME);
        assert!(manifest
            .routes
            .iter()
            .any(|r| r.path == "/api/v1/warehouses"));
        assert!(manifest
            .routes
            .iter()
            .any(|r| r.method.eq_ignore_ascii_case("POST")));
    }
}
