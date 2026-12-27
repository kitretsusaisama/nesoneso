//! SCIM 2.0 HTTP endpoints (RFC 7643/7644).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use eghil_foundation::{AppError, PrincipalId, TenantId};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::scim::scim_error_body;
use crate::service::AuthService;

pub fn router() -> Router<AuthService> {
    Router::new()
        .route(
            "/scim/v2/ServiceProviderConfig",
            get(service_provider_config),
        )
        .route("/scim/v2/Schemas", get(schemas))
        .route("/scim/v2/ResourceTypes", get(resource_types))
        .route("/scim/v2/Bulk", axum::routing::post(bulk))
        .route("/scim/v2/Users", get(list_users).post(create_user))
        .route(
            "/scim/v2/Users/{id}",
            get(get_user)
                .put(replace_user)
                .patch(patch_user)
                .delete(delete_user),
        )
        .route("/scim/v2/Groups", get(list_groups).post(create_group))
        .route(
            "/scim/v2/Groups/{id}",
            get(get_group)
                .put(replace_group)
                .patch(patch_group)
                .delete(delete_group),
        )
}

fn scim_response(status: StatusCode, body: Value) -> Response {
    let mut response = (status, Json(body)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/scim+json"),
    );
    response
}

fn scim_tenant(service: &AuthService, headers: &HeaderMap) -> Result<TenantId, Response> {
    let token = eghil_http::bearer_token(headers)
        .ok_or_else(|| scim_error(StatusCode::UNAUTHORIZED, "missing SCIM bearer token", None))?;
    service
        .authenticate_scim_token(token)
        .map_err(|_| scim_error(StatusCode::UNAUTHORIZED, "invalid SCIM bearer token", None))
}

fn scim_error(status: StatusCode, detail: &str, scim_type: Option<&str>) -> Response {
    let mut body = scim_error_body(detail, scim_type);
    body["status"] = json!(status.as_u16().to_string());
    scim_response(status, body)
}

fn map_error(error: AppError) -> Response {
    let status = crate::error::status_for(&error);
    match status {
        StatusCode::NOT_FOUND => scim_error(status, &error.public_message, None),
        StatusCode::CONFLICT => scim_error(status, &error.public_message, Some("uniqueness")),
        StatusCode::BAD_REQUEST => scim_error(status, &error.public_message, Some("invalidValue")),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            scim_error(status, &error.public_message, None)
        }
        _ => scim_error(StatusCode::INTERNAL_SERVER_ERROR, "internal error", None),
    }
}

fn parse_scim_id(raw: &str) -> Result<PrincipalId, Response> {
    Uuid::parse_str(raw.trim())
        .map(PrincipalId::from_uuid)
        .map_err(|_| {
            scim_error(
                StatusCode::BAD_REQUEST,
                "resource id must be a uuid",
                Some("invalidValue"),
            )
        })
}

async fn service_provider_config(
    State(service): State<AuthService>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = scim_tenant(&service, &headers) {
        return response;
    }
    scim_response(StatusCode::OK, service.scim_service_provider_config())
}

async fn schemas(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    if let Err(response) = scim_tenant(&service, &headers) {
        return response;
    }
    scim_response(StatusCode::OK, service.scim_schemas())
}

async fn resource_types(State(service): State<AuthService>, headers: HeaderMap) -> Response {
    if let Err(response) = scim_tenant(&service, &headers) {
        return response;
    }
    scim_response(StatusCode::OK, service.scim_resource_types())
}

fn pagination(query: &HashMap<String, String>) -> (Option<usize>, Option<usize>) {
    let start = query
        .get("startIndex")
        .and_then(|value| value.parse::<usize>().ok());
    let count = query
        .get("count")
        .and_then(|value| value.parse::<usize>().ok());
    (start, count)
}

async fn list_users(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    let (start, count) = pagination(&query);
    match service.scim_list_users(
        tenant,
        query.get("filter").map(String::as_str),
        start,
        count,
    ) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn create_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    match service.scim_create_user(tenant, &body) {
        Ok(value) => scim_response(StatusCode::CREATED, value),
        Err(error) => map_error(error),
    }
}

async fn get_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    let id = match parse_scim_id(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.scim_get_user(tenant, id) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn replace_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    let id = match parse_scim_id(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.scim_replace_user(tenant, id, &body) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn patch_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    let id = match parse_scim_id(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.scim_patch_user(tenant, id, &body) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn delete_user(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    let id = match parse_scim_id(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.scim_delete_user(tenant, id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => map_error(error),
    }
}

async fn list_groups(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    let (start, count) = pagination(&query);
    match service.scim_list_groups(
        tenant,
        query.get("filter").map(String::as_str),
        start,
        count,
    ) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn create_group(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    match service.scim_create_group(tenant, &body) {
        Ok(value) => scim_response(StatusCode::CREATED, value),
        Err(error) => map_error(error),
    }
}

async fn get_group(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    if Uuid::parse_str(id.trim()).is_err() {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "resource id must be a uuid",
            Some("invalidValue"),
        );
    }
    match service.scim_get_group(tenant, &id) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn replace_group(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    if Uuid::parse_str(id.trim()).is_err() {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "resource id must be a uuid",
            Some("invalidValue"),
        );
    }
    match service.scim_replace_group(tenant, &id, &body) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn patch_group(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    if Uuid::parse_str(id.trim()).is_err() {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "resource id must be a uuid",
            Some("invalidValue"),
        );
    }
    match service.scim_patch_group(tenant, &id, &body) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}

async fn delete_group(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    if Uuid::parse_str(id.trim()).is_err() {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "resource id must be a uuid",
            Some("invalidValue"),
        );
    }
    match service.scim_delete_group(tenant, &id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => map_error(error),
    }
}

async fn bulk(
    State(service): State<AuthService>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match scim_tenant(&service, &headers) {
        Ok(tenant) => tenant,
        Err(response) => return response,
    };
    match service.scim_bulk(tenant, &body) {
        Ok(value) => scim_response(StatusCode::OK, value),
        Err(error) => map_error(error),
    }
}
