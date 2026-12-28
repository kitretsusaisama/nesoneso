#![allow(clippy::result_large_err)]

pub mod audit;
pub mod auth;
pub mod auth_http;
pub mod compat_pool;
pub mod crud;
pub mod error;
pub mod module_registry;
pub mod openapi;
pub mod outbox;
pub mod state;
pub mod tenant;
pub mod warehouses;

use axum::routing::get;
use axum::{Json, Router};
use eghil_framework::ModuleManifest;

use crate::auth_http::{protected_routes, public_routes, require_auth};
use crate::state::ErpState;

pub const MODULE_NAME: &str = "core-platform";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("core-platform/module.toml is a valid module manifest")
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(protected_routes())
        .merge(warehouses::routes())
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    let public = Router::new()
        .merge(public_routes())
        .route("/openapi.json", get(openapi_json));
    Router::new()
        .merge(public)
        .merge(protected)
        .with_state(state)
}

async fn openapi_json() -> Json<serde_json::Value> {
    Json(openapi::build_openapi(&module_manifest()))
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
