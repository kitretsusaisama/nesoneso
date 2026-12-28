#![allow(clippy::result_large_err)]

pub mod banking;
pub mod finance;
pub mod ledger;
pub mod masters;
pub mod payments;
pub mod reports;

use axum::Router;
use eghil_framework::ModuleManifest;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::state::ErpState;

pub const MODULE_NAME: &str = "account";

pub fn module_manifest() -> ModuleManifest {
    ModuleManifest::from_toml(include_str!("../module.toml"))
        .expect("account/module.toml is a valid module manifest")
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(masters::routes())
        .merge(finance::routes())
        .merge(banking::routes())
        .merge(payments::routes())
        .merge(reports::routes())
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
