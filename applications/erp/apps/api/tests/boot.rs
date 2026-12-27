use axum::body::Body;
use axum::http::{Request, StatusCode};
use erp_api::{router, ApiState};
use tower::ServiceExt;

#[tokio::test]
async fn healthz_is_ok_without_a_database() {
    let app = router(ApiState::default());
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
async fn readyz_is_unavailable_when_database_is_not_configured() {
    let app = router(ApiState::default());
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
