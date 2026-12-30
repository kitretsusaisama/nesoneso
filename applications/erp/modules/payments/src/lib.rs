#![allow(clippy::result_large_err)]

mod adapter;
mod gateways;

use std::collections::HashMap;

use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require_any};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use gateways::{find, FieldSpec, GatewaySpec, GATEWAYS};

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .route("/api/v1/payments/gateways", get(list_gateways))
        .route(
            "/api/v1/payments/gateways/{gateway}/settings",
            get(get_settings).post(update_settings),
        )
        .route(
            "/api/v1/payments/gateways/{gateway}/plan/company/payment",
            post(initiate_payment),
        )
        .route(
            "/api/v1/payments/gateways/{gateway}/plan/company/status",
            get(status_get).post(status_post),
        )
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    Router::new().merge(protected).with_state(state)
}

fn err_uri(slug: &str, suffix: &str) -> String {
    format!("/api/v1/payments/gateways/{slug}/{suffix}")
}

fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.unwrap_or("").split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(k.to_string(), v.replace("%20", " "));
    }
    map
}

fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

async fn load_settings(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    spec: &GatewaySpec,
) -> Result<HashMap<String, String>, AppError> {
    let keys: Vec<String> = spec.fields.iter().map(|f| f.key.to_string()).collect();
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT key, value FROM settings WHERE created_by = $1 AND key = ANY($2) ORDER BY id",
    )
    .bind(company_id)
    .bind(&keys)
    .fetch_all(&mut **tx)
    .await
    .map_err(pg)?;
    let mut map = HashMap::new();
    for (k, v) in rows {
        map.insert(k, v.unwrap_or_default());
    }
    Ok(map)
}

async fn load_global_setting(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    key: &str,
) -> Result<Option<String>, AppError> {
    let row: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE key = $1 AND (created_by = $2 OR created_by IS NULL) \
         ORDER BY (created_by = $2) DESC NULLS LAST, id DESC LIMIT 1",
    )
    .bind(key)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    Ok(row.filter(|v| !v.trim().is_empty()))
}

async fn save_setting(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    key: &str,
    value: &str,
    is_public: bool,
) -> Result<(), AppError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM settings WHERE key = $1 AND created_by = $2 ORDER BY id LIMIT 1",
    )
    .bind(key)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(id) = existing {
        sqlx::query("UPDATE settings SET value = $1, is_public = $2, updated_at = now() WHERE id = $3")
            .bind(value)
            .bind(is_public)
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(pg)?;
    } else {
        sqlx::query(
            "INSERT INTO settings (key, value, is_public, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(key)
        .bind(value)
        .bind(is_public)
        .bind(company_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

async fn list_gateways(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let uri = "/api/v1/payments/gateways";
    let actor = actor.clone();
    let rows = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut out = Vec::new();
                for spec in GATEWAYS {
                    let settings = load_settings(tx, actor.company_id, spec).await?;
                    let enabled = settings.get(spec.enabled_key).map(|v| v == "on").unwrap_or(false);
                    out.push(json!({
                        "slug": spec.slug,
                        "name": spec.name,
                        "enabled": enabled,
                        "settings_fields": spec.fields.iter().map(|f| json!({
                            "key": f.key,
                            "required_when_enabled": f.required_when_enabled,
                            "allowed": f.allowed,
                        })).collect::<Vec<_>>(),
                    }));
                }
                Ok(out)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

fn settings_permissions(spec: &GatewaySpec) -> [&'static str; 4] {
    [spec.perm_edit, spec.perm_manage, "manage-settings", "edit-settings"]
}

async fn get_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(gateway): Path<String>,
) -> Result<Response, Response> {
    let uri = err_uri(&gateway, "settings");
    let Some(spec) = find(&gateway) else {
        return Err(problem_response(&AppError::not_found("payment gateway"), Some(&uri)));
    };
    let perms = settings_permissions(spec);
    require_any(&state, &actor, &perms).map_err(|e| problem_response(&e, Some(&uri)))?;
    let actor = actor.clone();
    let settings = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { load_settings(tx, actor.company_id, spec).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&uri)))?;
    Ok(Json(json!(Envelope::ok(settings))).into_response())
}

fn parse_incoming_settings(
    spec: &GatewaySpec,
    body: &Value,
) -> Result<Vec<(String, String)>, AppError> {
    let obj = body
        .get("settings")
        .and_then(Value::as_object)
        .or_else(|| body.as_object())
        .ok_or_else(|| AppError::validation("settings object is required"))?;
    let mut fields = Map::new();
    let mut out = Vec::new();
    for (key, value) in obj {
        let Some(spec_field) = spec.fields.iter().find(|f| f.key == key) else {
            fields.insert(key.clone(), json!("unknown setting"));
            continue;
        };
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Bool(true) if *key == spec.enabled_key || key.ends_with("_enabled") => "on".to_string(),
            Value::Bool(false) if *key == spec.enabled_key || key.ends_with("_enabled") => "off".to_string(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        if spec_field.key == spec.enabled_key && !matches!(text.as_str(), "on" | "off") {
            fields.insert(key.clone(), json!("must be on or off"));
            continue;
        }
        if !spec_field.allowed.is_empty() && !text.is_empty() && !spec_field.allowed.contains(&text.as_str()) {
            fields.insert(key.clone(), json!(format!("must be one of {}", spec_field.allowed.join(", "))));
            continue;
        }
        out.push((key.clone(), text));
    }
    if !fields.is_empty() {
        return Err(AppError::validation("gateway settings validation failed").with_details(json!({"fields": fields})));
    }
    Ok(out)
}

fn validate_effective(
    spec: &GatewaySpec,
    effective: &HashMap<String, String>,
) -> Result<(), AppError> {
    let enabled = effective.get(spec.enabled_key).map(String::as_str).unwrap_or("off") == "on";
    if !enabled {
        return Ok(());
    }
    let mut fields = Map::new();
    for FieldSpec { key, required_when_enabled, .. } in spec.fields {
        if *required_when_enabled && effective.get(*key).map(|v| v.trim().is_empty()).unwrap_or(true) {
            fields.insert((*key).to_string(), json!("is required when gateway is enabled"));
        }
    }
    if !fields.is_empty() {
        return Err(AppError::validation("gateway settings validation failed").with_details(json!({"fields": fields})));
    }
    Ok(())
}

async fn update_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(gateway): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let uri = err_uri(&gateway, "settings");
    let Some(spec) = find(&gateway) else {
        return Err(problem_response(&AppError::not_found("payment gateway"), Some(&uri)));
    };
    let perms = settings_permissions(spec);
    require_any(&state, &actor, &perms).map_err(|e| problem_response(&e, Some(&uri)))?;
    let incoming = parse_incoming_settings(spec, &body).map_err(|e| problem_response(&e, Some(&uri)))?;
    let actor = actor.clone();
    let settings = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut effective = load_settings(tx, actor.company_id, spec).await?;
                for (k, v) in &incoming {
                    effective.insert(k.clone(), v.clone());
                }
                validate_effective(spec, &effective)?;
                for (k, v) in &incoming {
                    let is_public = k == spec.enabled_key && v == "on";
                    save_setting(tx, actor.company_id, k, v, is_public).await?;
                }
                emit(tx, &actor, "payments.settings.updated", "payments.settings", spec.slug, &json!({
                    "gateway": spec.slug,
                    "keys": incoming.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()
                })).await?;
                load_settings(tx, actor.company_id, spec).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&uri)))?;
    Ok(Json(json!(Envelope::ok(settings))).into_response())
}

async fn apply_coupon_discount(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    user_id: i64,
    code: &str,
    price: f64,
) -> Result<(bool, f64, f64, Option<i64>), AppError> {
    let coupon: Option<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(c) FROM (SELECT * FROM coupons WHERE code = $1 AND created_by = $2 LIMIT 1) c",
    )
    .bind(code)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(coupon) = coupon else { return Ok((false, price, 0.0, None)); };
    if coupon.get("status").and_then(Value::as_bool) != Some(true) {
        return Ok((false, price, 0.0, coupon.get("id").and_then(Value::as_i64)));
    }
    if let Some(expiry) = coupon.get("expiry_date").and_then(Value::as_str) {
        let expired: bool = sqlx::query_scalar("SELECT $1::timestamp < now()")
            .bind(expiry)
            .fetch_one(&mut **tx)
            .await
            .map_err(pg)?;
        if expired {
            return Ok((false, price, 0.0, coupon.get("id").and_then(Value::as_i64)));
        }
    }
    let min = num(coupon.get("minimum_spend"));
    if min > 0.0 && price < min {
        return Ok((false, price, 0.0, coupon.get("id").and_then(Value::as_i64)));
    }
    let max = num(coupon.get("maximum_spend"));
    if max > 0.0 && price > max {
        return Ok((false, price, 0.0, coupon.get("id").and_then(Value::as_i64)));
    }
    let coupon_id = coupon.get("id").and_then(Value::as_i64);
    if let (Some(cid), Some(limit)) = (coupon_id, coupon.get("limit_per_user").and_then(Value::as_i64)) {
        if limit > 0 {
            let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_coupons WHERE coupon_id = $1 AND user_id = $2")
                .bind(cid)
                .bind(user_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
            if used >= limit {
                return Ok((false, price, 0.0, Some(cid)));
            }
        }
    }
    let discount = num(coupon.get("discount"));
    let coupon_type = coupon.get("type").and_then(Value::as_str).unwrap_or("fixed");
    let mut discount_amount = if coupon_type.contains("percent") { price * discount / 100.0 } else { discount };
    discount_amount = discount_amount.clamp(0.0, price);
    Ok((true, (price - discount_amount).max(0.0), discount_amount, coupon_id))
}

async fn assign_plan(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    plan_id: i64,
    duration: &str,
    user_module_input: &str,
    target_user_id: i64,
) -> Result<Value, AppError> {
    let plan: Option<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM (SELECT * FROM plans WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) p",
    )
    .bind(plan_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(plan) = plan else { return Err(AppError::not_found("plan")); };
    let interval = if duration.eq_ignore_ascii_case("year") || duration.eq_ignore_ascii_case("yearly") {
        "INTERVAL '1 year'"
    } else {
        "INTERVAL '1 month'"
    };
    let updated: Option<Value> = sqlx::query_scalar(&format!(
        "UPDATE users SET active_plan = $1, plan_expire_date = (CURRENT_DATE + {interval}), \
         is_trial_done = '1', active_status = true, updated_at = now() \
         WHERE id = $2 AND (created_by = $3 OR id = $3) RETURNING to_jsonb(users)"
    ))
    .bind(plan_id)
    .bind(target_user_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(user) = updated else { return Err(AppError::not_found("user")); };
    let mut modules: Vec<String> = Vec::new();
    if let Some(arr) = plan.get("modules").and_then(Value::as_array) {
        for m in arr {
            if let Some(name) = m.as_str() {
                modules.push(name.to_string());
            } else if let Some(name) = m.get("name").and_then(Value::as_str) {
                modules.push(name.to_string());
            }
        }
    }
    for m in user_module_input.split(',').filter(|s| !s.trim().is_empty()) {
        modules.push(m.trim().to_string());
    }
    for module in modules {
        sqlx::query(
            "INSERT INTO user_active_modules (user_id, module, created_at, updated_at) \
             SELECT $1, $2, now(), now() WHERE NOT EXISTS (SELECT 1 FROM user_active_modules WHERE user_id = $1 AND module = $2)",
        )
        .bind(target_user_id)
        .bind(&module)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    emit(tx, actor, "payments.plan.assigned", "payments.plan", &plan_id.to_string(), &json!({"user_id": target_user_id})).await?;
    Ok(json!({
        "plan": plan,
        "user_id": target_user_id,
        "active_plan": user.get("active_plan"),
        "plan_expire_date": user.get("plan_expire_date"),
    }))
}

async fn record_coupon_usage(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    user_id: i64,
    code: &str,
    order_id: &str,
) -> Result<(), AppError> {
    let coupon_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM coupons WHERE code = $1 AND created_by = $2 LIMIT 1",
    )
    .bind(code)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    if let Some(coupon_id) = coupon_id {
        sqlx::query(
            "INSERT INTO user_coupons (coupon_id, user_id, order_id, created_at, updated_at) VALUES ($1,$2,$3,now(),now())",
        )
        .bind(coupon_id)
        .bind(user_id)
        .bind(order_id)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

fn module_extra_price(plan: &Value, selected: &str, yearly: bool) -> f64 {
    let Some(arr) = plan.get("modules").and_then(Value::as_array) else { return 0.0; };
    let mut total = 0.0;
    for name in selected.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        for module in arr {
            if module.get("name").and_then(Value::as_str) == Some(name) {
                let key = if yearly { "yearly_price" } else { "monthly_price" };
                total += num(module.get(key));
            }
        }
    }
    total
}

async fn module_extra_price_in(
    tx: &mut Transaction<'_, Postgres>,
    plan: &Value,
    selected: &str,
    yearly: bool,
) -> Result<f64, AppError> {
    let mut total = 0.0;
    for name in selected.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let column = if yearly { "yearly_price" } else { "monthly_price" };
        let sql = format!(
            "SELECT {column}::float8 FROM add_ons WHERE module = $1 OR name = $1 LIMIT 1"
        );
        let db_price: Option<f64> = sqlx::query_scalar(&sql)
            .bind(name)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)?;
        total += match db_price {
            Some(price) => price,
            None => module_extra_price(plan, name, yearly),
        };
    }
    Ok(total)
}

#[derive(Debug, Deserialize)]
struct InitiateInput {
    #[serde(alias = "plan")]
    plan_id: i64,
    #[serde(default)]
    user_id: Option<i64>,
    #[serde(default)]
    time_period: Option<String>,
    #[serde(default)]
    duration: Option<String>,
    #[serde(default, alias = "user_module")]
    user_module_input: Option<String>,
    #[serde(default)]
    coupon_code: Option<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

fn build_url(base: &str, path: &str, params: &[(String, String)], return_type: &str) -> String {
    let mut parts: Vec<String> = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
    parts.push(format!("return_type={return_type}"));
    format!("{}{}?{}", base.trim_end_matches('/'), path, parts.join("&"))
}

async fn initiate_payment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(gateway): Path<String>,
    Json(input): Json<InitiateInput>,
) -> Result<Response, Response> {
    let uri = err_uri(&gateway, "plan/company/payment");
    let Some(spec) = find(&gateway) else {
        return Err(problem_response(&AppError::not_found("payment gateway"), Some(&uri)));
    };
    let actor = actor.clone();
    let result = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let settings = load_settings(tx, actor.company_id, spec).await?;
                if settings.get(spec.enabled_key).map(String::as_str) != Some("on") {
                    return Err(AppError::validation(format!("{} is not enabled", spec.name)));
                }
                let plan: Option<Value> = sqlx::query_scalar(
                    "SELECT to_jsonb(p) FROM (SELECT * FROM plans WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) p",
                )
                .bind(input.plan_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(plan) = plan else { return Err(AppError::not_found("plan")); };
                let target_user_id = input.user_id.unwrap_or(actor.user.id);
                let user: Option<(String, String)> = sqlx::query_as(
                    "SELECT name, email FROM users WHERE id = $1 AND (created_by = $2 OR id = $2)",
                )
                .bind(target_user_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((user_name, email)) = user else { return Err(AppError::not_found("user")); };
                let duration = input
                    .time_period
                    .clone()
                    .or_else(|| input.duration.clone())
                    .unwrap_or_else(|| "Month".to_string());
                let yearly = duration.eq_ignore_ascii_case("year") || duration.eq_ignore_ascii_case("yearly");
                let price_key = if yearly { "package_price_yearly" } else { "package_price_monthly" };
                let mut price = num(plan.get(price_key));
                let modules = input.user_module_input.clone().unwrap_or_default();
                price += module_extra_price_in(tx, &plan, &modules, yearly).await?;
                let coupon_code = input.coupon_code.clone().unwrap_or_default();
                let mut discount_amount = 0.0;
                if !coupon_code.is_empty() {
                    let (valid, final_amount, discount, _) =
                        apply_coupon_discount(tx, actor.company_id, target_user_id, &coupon_code, price).await?;
                    if valid {
                        price = final_amount;
                        discount_amount = discount;
                    }
                }
                let currency = load_global_setting(tx, actor.company_id, "defaultCurrency")
                    .await?
                    .unwrap_or_else(|| "USD".to_string());
                let base_url = load_global_setting(tx, actor.company_id, "app_url")
                    .await?
                    .or_else(|| std::env::var("EGHIL_PUBLIC_URL").ok())
                    .unwrap_or_else(|| "http://localhost:3000".to_string());
                let status_path = format!("/api/v1/payments/gateways/{}/plan/company/status", spec.slug);
                let plan_name = plan.get("name").and_then(Value::as_str).unwrap_or("Basic Package").to_string();
                if price <= 0.0 {
                    let assigned = assign_plan(tx, &actor, input.plan_id, &duration, &modules, target_user_id).await?;
                    if !coupon_code.is_empty() {
                        record_coupon_usage(tx, actor.company_id, target_user_id, &coupon_code, "").await?;
                    }
                    return Ok(json!({
                        "gateway": spec.slug,
                        "gateway_name": spec.name,
                        "status": "succeeded",
                        "payment_status": "succeeded",
                        "free": true,
                        "payment_url": Value::Null,
                        "reference": Value::Null,
                        "order": Value::Null,
                        "plan_assigned": true,
                        "plan": assigned["plan"],
                        "user_id": target_user_id,
                    }));
                }
                let order_id = Uuid::new_v4().simple().to_string()[..12].to_ascii_uppercase();
                let base_params: Vec<(String, String)> = vec![
                    ("order_id".to_string(), order_id.clone()),
                    ("plan_id".to_string(), input.plan_id.to_string()),
                    ("user_id".to_string(), target_user_id.to_string()),
                    ("time_period".to_string(), duration.clone()),
                    ("duration".to_string(), duration.clone()),
                    ("user_module_input".to_string(), modules.clone()),
                    ("coupon_code".to_string(), coupon_code.clone()),
                ];
                let success_url = build_url(&base_url, &status_path, &base_params, "success");
                let cancel_url = build_url(&base_url, &status_path, &base_params, "cancel");
                let ctx = adapter::Ctx {
                    slug: spec.slug,
                    settings: &settings,
                    order_id: &order_id,
                    amount: price,
                    currency: &currency,
                    plan_name: &plan_name,
                    email: &email,
                    user_name: &user_name,
                    success_url: &success_url,
                    cancel_url: &cancel_url,
                    extra: &input.extra,
                };
                let initiated = adapter::initiate(&ctx).await?;
                let order: Value = sqlx::query_scalar(
                    "INSERT INTO orders (order_id, name, email, plan_name, plan_id, price, discount_amount, currency, txn_id, payment_type, payment_status, receipt, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,'pending',NULL,$11,now(),now()) RETURNING to_jsonb(orders)",
                )
                .bind(&order_id)
                .bind(&user_name)
                .bind(&email)
                .bind(&plan_name)
                .bind(input.plan_id)
                .bind(price)
                .bind(discount_amount)
                .bind(&currency)
                .bind(&initiated.reference)
                .bind(spec.name)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "payments.checkout.initiated", "payments.order", &order_id, &json!({
                    "gateway": spec.slug, "plan_id": input.plan_id, "amount": price, "currency": currency,
                    "reference": initiated.reference
                })).await?;
                Ok(json!({
                    "gateway": spec.slug,
                    "gateway_name": spec.name,
                    "status": "pending",
                    "order": order,
                    "order_id": order_id,
                    "payment_url": initiated.payment_url,
                    "reference": initiated.reference,
                    "amount": price,
                    "discount_amount": discount_amount,
                    "currency": currency,
                    "plan_id": input.plan_id,
                    "user_id": target_user_id,
                    "time_period": duration,
                    "user_module_input": modules,
                    "coupon_code": coupon_code,
                    "status_url": status_path,
                    "success_url": success_url,
                    "cancel_url": cancel_url,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&uri)))?;
    Ok(Json(json!(Envelope::ok(result))).into_response())
}

fn params_from_request(raw: Option<&str>, body: Option<&Value>) -> HashMap<String, String> {
    let mut params = parse_query(raw);
    if let Some(Value::Object(obj)) = body {
        for (k, v) in obj {
            params.insert(k.clone(), as_text(v));
        }
    }
    params
}

async fn status_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(gateway): Path<String>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    payment_status(state, actor, gateway, raw, None).await
}

async fn status_post(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(gateway): Path<String>,
    RawQuery(raw): RawQuery,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    payment_status(state, actor, gateway, raw, Some(body)).await
}

async fn payment_status(
    state: ErpState,
    actor: AuthenticatedActor,
    gateway: String,
    raw: Option<String>,
    body: Option<Value>,
) -> Result<Response, Response> {
    let uri = err_uri(&gateway, "plan/company/status");
    let Some(spec) = find(&gateway) else {
        return Err(problem_response(&AppError::not_found("payment gateway"), Some(&uri)));
    };
    let params = params_from_request(raw.as_deref(), body.as_ref());
    let order_id = params
        .get("order_id")
        .filter(|v| !v.is_empty())
        .cloned()
        .ok_or_else(|| problem_response(&AppError::validation("order_id is required"), Some(&uri)))?;
    let actor = actor.clone();
    let result = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let order: Option<Value> = sqlx::query_scalar(
                    "SELECT to_jsonb(o) FROM orders o WHERE o.order_id = $1 AND o.created_by = $2",
                )
                .bind(&order_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(order) = order else { return Err(AppError::not_found("order")); };
                if order.get("payment_status").and_then(Value::as_str) == Some("succeeded") {
                    return Ok(json!({
                        "payment_status": "succeeded",
                        "order": order,
                        "plan_assigned": true,
                        "already_processed": true,
                    }));
                }
                let settings = load_settings(tx, actor.company_id, spec).await?;
                let reference = order
                    .get("txn_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&order_id)
                    .to_string();
                let outcome = adapter::verify(spec.slug, &settings, &reference, &params).await?;
                if !outcome.paid {
                    let failed: Value = sqlx::query_scalar(
                        "UPDATE orders SET payment_status = 'failed', updated_at = now() WHERE order_id = $1 AND created_by = $2 RETURNING to_jsonb(orders)",
                    )
                    .bind(&order_id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    emit(tx, &actor, "payments.checkout.failed", "payments.order", &order_id, &json!({"gateway": spec.slug})).await?;
                    return Ok(json!({
                        "payment_status": "failed",
                        "order": failed,
                        "plan_assigned": false,
                        "message": "Payment was not successful",
                    }));
                }
                let succeeded: Value = sqlx::query_scalar(
                    "UPDATE orders SET payment_status = 'succeeded', txn_id = COALESCE(NULLIF(txn_id, ''), $1), receipt = COALESCE($2, receipt), updated_at = now() \
                     WHERE order_id = $3 AND created_by = $4 RETURNING to_jsonb(orders)",
                )
                .bind(outcome.reference.as_deref().unwrap_or(&reference))
                .bind(outcome.receipt.as_deref())
                .bind(&order_id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let plan_id: i64 = params
                    .get("plan_id")
                    .and_then(|v| v.parse().ok())
                    .or_else(|| order.get("plan_id").and_then(Value::as_i64))
                    .ok_or_else(|| AppError::validation("plan_id is missing from order status parameters"))?;
                let target_user_id: i64 = params
                    .get("user_id")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(actor.user.id);
                let duration = params
                    .get("time_period")
                    .or_else(|| params.get("duration"))
                    .cloned()
                    .unwrap_or_else(|| "Month".to_string());
                let modules = params
                    .get("user_module_input")
                    .or_else(|| params.get("user_module"))
                    .cloned()
                    .unwrap_or_default();
                let coupon_code = params.get("coupon_code").cloned().unwrap_or_default();
                let assigned = assign_plan(tx, &actor, plan_id, &duration, &modules, target_user_id).await?;
                if !coupon_code.is_empty() {
                    record_coupon_usage(tx, actor.company_id, target_user_id, &coupon_code, &order_id).await?;
                }
                emit(tx, &actor, "payments.checkout.succeeded", "payments.order", &order_id, &json!({
                    "gateway": spec.slug, "plan_id": plan_id, "user_id": target_user_id,
                    "reference": outcome.reference
                })).await?;
                Ok(json!({
                    "payment_status": "succeeded",
                    "order": succeeded,
                    "plan_assigned": true,
                    "plan": assigned["plan"],
                    "user_id": target_user_id,
                    "active_plan": assigned["active_plan"],
                    "plan_expire_date": assigned["plan_expire_date"],
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&uri)))?;
    Ok(Json(json!(Envelope::ok(result))).into_response())
}
