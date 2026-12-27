use axum::body::Body;
use axum::http::{Request, StatusCode};
use erp_api::{router, ApiState};
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use tower::ServiceExt;

fn unlived_state() -> ErpState {
    ErpState::new(
        ErpTenantPool::lazy("postgres://invalid:invalid@127.0.0.1:1/none")
            .expect("lazy pool construction does not connect"),
    )
}

#[tokio::test]
async fn healthz_is_ok_without_a_database() {
    let app = router(ApiState::from_erp_state(unlived_state()));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(&body[..], b"ok");
}

#[tokio::test]
async fn readyz_is_unavailable_when_database_cannot_be_reached() {
    let app = router(ApiState::from_erp_state(unlived_state()));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
