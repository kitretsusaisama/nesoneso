use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use eghil_framework::eghil_foundation::AppError as WireAppError;
use eghil_framework::AppError;
use eghil_http::{problem_json, status_for_error, ErrorBody, PROBLEM_JSON};

pub fn problem_response(err: &AppError, instance: Option<&str>) -> Response {
    let wire: WireAppError = err.clone().into();
    let status = status_for_error(&wire);
    let body = ErrorBody::from_app_error(&wire);
    let value = problem_json(status, &body, instance);
    let mut response = axum::Json(value).into_response();
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(PROBLEM_JSON));
    response
}
