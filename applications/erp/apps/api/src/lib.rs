use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use sqlx::PgPool;

#[derive(Clone, Default)]
pub struct ApiState {
    pub db: Option<PgPool>,
}

pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/healthz", get(eghil_http::healthz))
        .route("/readyz", get(readyz))
        .with_state(state)
}

async fn readyz(State(state): State<ApiState>) -> Response {
    let Some(pool) = state.db else {
        return (StatusCode::SERVICE_UNAVAILABLE, "database not configured").into_response();
    };
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&pool)
        .await
    {
        Ok(_) => (StatusCode::OK, "ready").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable").into_response(),
    }
}
