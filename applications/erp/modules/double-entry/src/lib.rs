#![allow(clippy::result_large_err)]

pub mod balance;
pub mod journals;
pub mod reports;

use std::collections::BTreeMap;

use axum::Router;
use eghil_framework::AppError;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::state::ErpState;

pub fn valid_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3
        || parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
        || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    match (
        parts[0].parse::<i32>(),
        parts[1].parse::<u8>(),
        parts[2].parse::<u8>(),
    ) {
        (Ok(y), Ok(m), Ok(d)) => time::Month::try_from(m)
            .ok()
            .and_then(|month| time::Date::from_calendar_date(y, month, d).ok())
            .is_some(),
        _ => false,
    }
}

pub fn today() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    )
}

pub fn current_year() -> i32 {
    time::OffsetDateTime::now_utc().year()
}

pub fn parse_query(raw: Option<&str>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in raw.unwrap_or("").split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.replace('+', " ").replace("%20", " "));
        }
    }
    map
}

pub fn date_range(
    params: &BTreeMap<String, String>,
    from_key: &str,
    to_key: &str,
) -> Result<(String, String), AppError> {
    let year = current_year();
    let from = params
        .get(from_key)
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("{year}-01-01"));
    let to = params
        .get(to_key)
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("{year}-12-31"));
    if !valid_date(&from) || !valid_date(&to) {
        return Err(AppError::validation(format!(
            "{from_key} and {to_key} must be YYYY-MM-DD dates"
        )));
    }
    Ok((from, to))
}

pub fn param_i64(params: &BTreeMap<String, String>, key: &str) -> Result<Option<i64>, AppError> {
    match params.get(key) {
        Some(v) if !v.trim().is_empty() => v
            .trim()
            .parse::<i64>()
            .map(Some)
            .map_err(|_| AppError::validation(format!("{key} must be an integer"))),
        _ => Ok(None),
    }
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(balance::routes())
        .merge(journals::routes())
        .merge(reports::routes())
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
