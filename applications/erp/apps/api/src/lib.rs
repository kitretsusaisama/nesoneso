#![allow(clippy::result_large_err)]

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use eghil_framework::AppError;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use sqlx::PgPool;

#[derive(Clone)]
pub struct ApiState {
    pub db: PgPool,
    pub erp: ErpState,
}

impl ApiState {
    pub fn from_erp_state(erp: ErpState) -> Self {
        let db = erp.pool.raw().clone();
        Self { db, erp }
    }
}

pub fn router(state: ApiState) -> Router {
    let erp_router = erp_core_platform::router(state.erp.clone());
    let product_router = erp_product_service::router(state.erp.clone());
    let landing_router = erp_landing_page::router(state.erp.clone());
    let account_router = erp_account::router(state.erp.clone());
    let goal_router = erp_goal::router(state.erp.clone());
    let performance_router = erp_performance::router(state.erp.clone());
    let training_router = erp_training::router(state.erp.clone());
    let timesheet_router = erp_timesheet::router(state.erp.clone());
    let zoom_meeting_router = erp_zoom_meeting::router(state.erp.clone());
    let webhook_router = erp_webhook::router(state.erp.clone());
    let hrm_router = erp_hrm::router(state.erp.clone());
    let lead_router = erp_lead::router(state.erp.clone());
    let taskly_router = erp_taskly::router(state.erp.clone());
    let support_ticket_router = erp_support_ticket::router(state.erp.clone());
    let recruitment_router = erp_recruitment::router(state.erp.clone());
    let integrations_router = erp_integrations::router(state.erp.clone());
    let core_admin_router = erp_core_admin::router(state.erp.clone());
    let budget_planner_router = erp_budget_planner::router(state.erp.clone());
    let contract_router = erp_contract::router(state.erp.clone());
    let quotation_router = erp_quotation::router(state.erp.clone());
    let pos_router = erp_pos::router(state.erp.clone());
    let form_builder_router = erp_form_builder::router(state.erp.clone());
    let double_entry_router = erp_double_entry::router(state.erp.clone());
    let inventory_router = erp_inventory::router(state.erp.clone());
    let payments_router = erp_payments::router(state.erp.clone());
    let host = Router::new()
        .route("/healthz", get(eghil_http::healthz))
        .route("/readyz", get(readyz))
        .with_state(state);
    host.merge(erp_router)
        .merge(product_router)
        .merge(landing_router)
        .merge(account_router)
        .merge(goal_router)
        .merge(performance_router)
        .merge(training_router)
        .merge(timesheet_router)
        .merge(zoom_meeting_router)
        .merge(webhook_router)
        .merge(budget_planner_router)
        .merge(contract_router)
        .merge(quotation_router)
        .merge(pos_router)
        .merge(form_builder_router)
        .merge(double_entry_router)
        .merge(hrm_router)
        .merge(lead_router)
        .merge(taskly_router)
        .merge(support_ticket_router)
        .merge(recruitment_router)
        .merge(integrations_router)
        .merge(core_admin_router)
        .merge(inventory_router)
        .merge(payments_router)
}

async fn readyz(State(state): State<ApiState>) -> Response {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.db)
        .await
    {
        Ok(_) => (StatusCode::OK, "ready").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable").into_response(),
    }
}

pub fn _erp_pool_from_url(url: &str) -> Result<ErpTenantPool, AppError> {
    // Production construction entry point kept near the host state type.
    Ok(ErpTenantPool::from_pool(
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(8)
            .connect_lazy(url)
            .map_err(|e| AppError::persistence(e.to_string()))?,
    ))
}
