//! Wire-level error helpers. Framework errors carry stable codes; the auth API
//! maps them onto source-compatible status codes (423 account locked, 429 rate
//! limited) without losing the framework classification.

use axum::http::StatusCode;
use eghil_foundation::{codes, AppError, ErrorCategory, Retryability, Severity};
use serde_json::{json, Value};

pub const AUTH_ACCOUNT_LOCKED: &str = "AUTH_ACCOUNT_LOCKED";
pub const AUTH_RATE_LIMITED: &str = "AUTH_RATE_LIMITED";
pub const AUTH_MFA_REQUIRED: &str = "AUTH_MFA_REQUIRED";
pub const AUTH_INVALID_CREDENTIALS: &str = "AUTH_INVALID_CREDENTIALS";
pub const AUTH_TOKEN_INVALID: &str = "AUTH_TOKEN_INVALID";

pub fn locked() -> AppError {
    AppError::new(
        AUTH_ACCOUNT_LOCKED,
        ErrorCategory::Authorization,
        Severity::Medium,
        Retryability::NotRetryable,
        "account temporarily locked after repeated failed attempts",
    )
}

pub fn rate_limited() -> AppError {
    AppError::new(
        AUTH_RATE_LIMITED,
        ErrorCategory::ResourceExhausted,
        Severity::Low,
        Retryability::Retryable,
        "too many requests",
    )
}

pub fn invalid_credentials() -> AppError {
    AppError::new(
        AUTH_INVALID_CREDENTIALS,
        ErrorCategory::Authentication,
        Severity::Low,
        Retryability::NotRetryable,
        "invalid credentials",
    )
}

pub fn invalid_token() -> AppError {
    AppError::new(
        AUTH_TOKEN_INVALID,
        ErrorCategory::Authentication,
        Severity::Low,
        Retryability::NotRetryable,
        "invalid or expired token",
    )
}

pub fn status_for(err: &AppError) -> StatusCode {
    match err.code.as_str() {
        AUTH_ACCOUNT_LOCKED => StatusCode::LOCKED,
        AUTH_RATE_LIMITED => StatusCode::TOO_MANY_REQUESTS,
        AUTH_INVALID_CREDENTIALS | AUTH_TOKEN_INVALID | codes::UNAUTHENTICATED => {
            StatusCode::UNAUTHORIZED
        }
        codes::VALIDATION => StatusCode::BAD_REQUEST,
        codes::DENIED => StatusCode::FORBIDDEN,
        codes::NOT_FOUND => StatusCode::NOT_FOUND,
        codes::CONFLICT => StatusCode::CONFLICT,
        codes::CAP_LIMIT => StatusCode::PAYLOAD_TOO_LARGE,
        codes::NOT_IMPLEMENTED => StatusCode::NOT_IMPLEMENTED,
        _ => eghil_http::status_for_error(err),
    }
}

/// Source-compatible error body (`{"error": "...", "code": "..."}`) with no
/// internal detail leakage. Framework details stay server-side.
pub fn error_json(err: &AppError) -> (StatusCode, axum::Json<Value>) {
    let status = status_for(err);
    let public = if err.public_message.trim().is_empty() {
        "request failed".to_string()
    } else {
        err.public_message.clone()
    };
    // RFC 7807-style fields are additive; existing clients keep reading
    // `error`/`code`, while problem+json aware clients get type/title/status/
    // detail. Internal error details are never included.
    let type_url = format!("https://auth.eghil.dev/errors/{}", err.code);
    (
        status,
        axum::Json(json!({
            "type": type_url,
            "title": public,
            "status": status.as_u16(),
            "detail": public,
            "message": public,
            "error": public,
            "code": err.code,
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping_is_explicit() {
        assert_eq!(status_for(&locked()), StatusCode::LOCKED);
        assert_eq!(status_for(&rate_limited()), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(status_for(&invalid_credentials()), StatusCode::UNAUTHORIZED);
        assert_eq!(
            status_for(&AppError::validation("bad")),
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn error_body_never_includes_internal_detail() {
        let err = AppError::internal("secret database password leaked")
            .with_internal("pg://user:pass@host");
        let (status, axum::Json(body)) = error_json(&err);
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!body.to_string().contains("password"));
        assert!(!body.to_string().contains("pg://"));
    }
}
