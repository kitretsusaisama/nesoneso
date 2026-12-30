use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::crud::{emit, pg, require, require_any};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use crate::helpers::{err_response, ok_page, parse_pagination};

fn order_number() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("ORD{:012X}", nanos % 0xFFFF_FFFF_FFFF_u128)
}

fn duration_sql(duration: &str) -> &'static str {
    if duration.eq_ignore_ascii_case("year") || duration.eq_ignore_ascii_case("yearly") {
        "INTERVAL '1 year'"
    } else {
        "INTERVAL '1 month'"
    }
}

async fn apply_coupon_discount(
    tx: &mut Transaction<'_, Postgres>,
    company_id: i64,
    user_id: i64,
    code: &str,
    price: f64,
) -> Result<(bool, f64, f64, Option<i64>, Option<String>), AppError> {
    let coupon: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM coupons WHERE code = $1 AND created_by = $2 LIMIT 1) t",
    )
    .bind(code)
    .bind(company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(coupon) = coupon else {
        return Ok((false, price, 0.0, None, Some("Invalid coupon code".into())));
    };
    if coupon.get("status").and_then(Value::as_bool) != Some(true) {
        return Ok((false, price, 0.0, None, Some("Coupon is inactive".into())));
    }
    if let Some(expiry) = coupon.get("expiry_date").and_then(Value::as_str) {
        let expired: bool = sqlx::query_scalar("SELECT $1::timestamp < now()")
            .bind(expiry)
            .fetch_one(&mut **tx)
            .await
            .map_err(pg)?;
        if expired {
            return Ok((false, price, 0.0, None, Some("Coupon has expired".into())));
        }
    }
    if let Some(min) = coupon.get("minimum_spend").and_then(Value::as_f64) {
        if min > 0.0 && price < min {
            return Ok((false, price, 0.0, None, Some(format!("Minimum spend is {min}"))));
        }
    }
    if let Some(max) = coupon.get("maximum_spend").and_then(Value::as_f64) {
        if max > 0.0 && price > max {
            return Ok((false, price, 0.0, None, Some(format!("Maximum spend is {max}"))));
        }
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
                return Ok((false, price, 0.0, Some(cid), Some("Coupon usage limit reached".into())));
            }
        }
    }
    let discount = coupon.get("discount").and_then(Value::as_f64).unwrap_or(0.0);
    let coupon_type = coupon.get("type").and_then(Value::as_str).unwrap_or("fixed");
    let mut discount_amount = if coupon_type.contains("percent") {
        price * discount / 100.0
    } else {
        discount
    };
    discount_amount = discount_amount.clamp(0.0, price);
    let final_amount = (price - discount_amount).max(0.0);
    Ok((true, final_amount, discount_amount, coupon_id, None))
}

async fn apply_coupon(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/plans/apply-coupon";
    let code = body.get("coupon_code").and_then(Value::as_str).unwrap_or("").to_string();
    let price = body.get("price").and_then(Value::as_f64).unwrap_or(0.0);
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let (valid, final_amount, discount_amount, coupon_id, message) =
                    apply_coupon_discount(tx, actor.company_id, actor.user.id, &code, price).await?;
                Ok(json!({
                    "valid": valid, "final_amount": final_amount, "discount_amount": discount_amount,
                    "coupon_id": coupon_id, "message": message.unwrap_or_else(|| "Coupon applied".into()),
                }))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn assign_plan_inner(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    plan_id: i64,
    duration: &str,
    user_module_input: &str,
    target_user_id: i64,
) -> Result<Value, AppError> {
    let plan: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM plans WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) t",
    )
    .bind(plan_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(plan) = plan else { return Err(AppError::not_found("plan")); };
    let interval = duration_sql(duration);
    let user: Option<Value> = sqlx::query_scalar(&format!(
        "UPDATE users SET active_plan = $1, plan_expire_date = (CURRENT_DATE + {interval}), \
         is_trial_done = '1', active_status = true, updated_at = now() \
         WHERE id = $2 AND (created_by = $3 OR id = $3) RETURNING row_to_json(users)"
    ))
    .bind(plan_id)
    .bind(target_user_id)
    .bind(actor.company_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(pg)?;
    let Some(user) = user else { return Err(AppError::not_found("user")); };
    let mut modules: Vec<String> = Vec::new();
    if let Some(arr) = plan.get("modules").and_then(Value::as_array) {
        for m in arr {
            if let Some(s) = m.as_str() {
                modules.push(s.to_string());
            } else if let Some(s) = m.get("name").and_then(Value::as_str) {
                modules.push(s.to_string());
            }
        }
    }
    for m in user_module_input.split(',').filter(|s| !s.trim().is_empty()) {
        modules.push(m.trim().to_string());
    }
    for module in modules {
        sqlx::query(
            "INSERT INTO user_active_modules (user_id, module) SELECT $1, $2 \
             WHERE NOT EXISTS (SELECT 1 FROM user_active_modules WHERE user_id = $1 AND module = $2)",
        )
        .bind(target_user_id)
        .bind(&module)
        .execute(&mut **tx)
        .await
        .map_err(pg)?;
    }
    emit(tx, actor, "core.plan.assigned", "core.plan", &plan_id.to_string(), &json!({"user_id": target_user_id})).await?;
    Ok(json!({"success": true, "plan": plan, "user_id": target_user_id, "user": {
        "active_plan": user.get("active_plan"), "plan_expire_date": user.get("plan_expire_date")
    }}))
}

async fn assign_free(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/plans";
    require_any(&state, &actor, &["manage-plans", "edit-plans"]).map_err(|e| err_response(&e, err_uri))?;
    let user_id = body.get("user_id").and_then(Value::as_i64).unwrap_or(actor.user.id);
    let duration = body.get("time_period").and_then(Value::as_str).unwrap_or("Month").to_string();
    let modules = body.get("user_module_input").and_then(Value::as_str).unwrap_or("").to_string();
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move { assign_plan_inner(tx, &actor, id, &duration, &modules, user_id).await })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn start_trial(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/plans";
    let user_id = body.get("user_id").and_then(Value::as_i64).unwrap_or(actor.user.id);
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let plan: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM plans WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(plan) = plan else { return Err(AppError::not_found("plan")); };
                let trial_days = plan.get("trial_days").and_then(Value::as_i64).unwrap_or(0);
                let trial_done: Option<String> = sqlx::query_scalar(
                    "SELECT is_trial_done FROM users WHERE id = $1 AND (created_by = $2 OR id = $2)",
                )
                .bind(user_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(trial_done) = trial_done else { return Err(AppError::not_found("user")); };
                if trial_done == "1" {
                    return Err(AppError::conflict("trial has already been used"));
                }
                let updated: Value = sqlx::query_scalar(
                    "UPDATE users SET active_plan = $1, trial_expire_date = (CURRENT_DATE + ($2 || ' days')::interval), \
                     is_trial_done = '1', active_status = true, updated_at = now() WHERE id = $3 RETURNING row_to_json(users)",
                )
                .bind(id)
                .bind(trial_days)
                .bind(user_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "core.plan.trial_started", "core.plan", &id.to_string(), &json!({"user_id": user_id, "trial_days": trial_days})).await?;
                Ok(json!({"success": true, "plan": plan, "trial_days": trial_days, "user_id": user_id, "trial_expire_date": updated.get("trial_expire_date")}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn plan_subscribe_info(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/plans";
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let plan: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM plans WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let plan = plan.ok_or_else(|| AppError::not_found("plan"))?;
                let addons: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM add_ons WHERE is_enable = true ORDER BY priority, id) t",
                )
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(json!({"plan": plan, "addons": addons, "default_currency": "USD"}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn store_subscription(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/subscriptions";
    let plan_id = body.get("plan_id").and_then(Value::as_i64).ok_or_else(|| problem_response(&AppError::validation("plan_id is required"), Some(err_uri)))?;
    let user_id = body.get("user_id").and_then(Value::as_i64).unwrap_or(actor.user.id);
    let duration = body.get("time_period").and_then(Value::as_str).unwrap_or("Month").to_string();
    let user_modules = body.get("user_module_input").and_then(Value::as_str).unwrap_or("").to_string();
    let coupon_code = body.get("coupon_code").and_then(Value::as_str).unwrap_or("").to_string();
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let plan: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM plans WHERE id = $1 AND (created_by = $2 OR created_by IS NULL)) t",
                )
                .bind(plan_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(plan) = plan else { return Err(AppError::not_found("plan")); };
                let plan_price = if duration.eq_ignore_ascii_case("year") || duration.eq_ignore_ascii_case("yearly") {
                    plan.get("package_price_yearly").and_then(Value::as_f64).unwrap_or(0.0)
                } else {
                    plan.get("package_price_monthly").and_then(Value::as_f64).unwrap_or(0.0)
                };
                let mut module_price = 0.0_f64;
                for module in user_modules.split(',').filter(|s| !s.trim().is_empty()) {
                    let price: Option<f64> = sqlx::query_scalar(
                        "SELECT CASE WHEN $2 THEN yearly_price::float8 ELSE monthly_price::float8 END \
                         FROM add_ons WHERE (package_name = $1 OR module = $1 OR name = $1) LIMIT 1",
                    )
                    .bind(module.trim())
                    .bind(duration.eq_ignore_ascii_case("year") || duration.eq_ignore_ascii_case("yearly"))
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    module_price += price.unwrap_or(0.0);
                }
                let price = plan_price + module_price;
                let mut final_amount = price;
                let mut discount_amount = 0.0;
                let mut coupon_id = None;
                if !coupon_code.is_empty() {
                    let (valid, final_amt, disc_amt, cid, _) =
                        apply_coupon_discount(tx, actor.company_id, user_id, &coupon_code, price).await?;
                    if valid {
                        final_amount = final_amt;
                        discount_amount = disc_amt;
                        coupon_id = cid;
                    }
                }
                if final_amount <= 0.0 {
                    let assigned = assign_plan_inner(tx, &actor, plan_id, &duration, &user_modules, user_id).await?;
                    return Ok(json!({"success": true, "price": 0.0, "assigned": assigned}));
                }
                let order_id = order_number();
                let user_email: Option<String> = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
                    .bind(user_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                let order: Value = sqlx::query_scalar(
                    "INSERT INTO orders (order_id, name, email, plan_name, plan_id, price, discount_amount, \
                     currency, payment_type, payment_status, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6::float8::numeric, $7::float8::numeric, 'USD', 'onetime', 'pending', $8, now(), now()) \
                     RETURNING row_to_json(orders)",
                )
                .bind(&order_id)
                .bind(plan.get("name").and_then(Value::as_str))
                .bind(&user_email)
                .bind(plan.get("name").and_then(Value::as_str))
                .bind(plan_id)
                .bind(final_amount)
                .bind(discount_amount)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(cid) = coupon_id {
                    sqlx::query("INSERT INTO user_coupons (coupon_id, user_id, order_id, created_at, updated_at) VALUES ($1, $2, $3, now(), now())")
                        .bind(cid)
                        .bind(user_id)
                        .bind(&order_id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                }
                Ok(json!({
                    "success": true, "order": order, "price": final_amount,
                    "discount_amount": discount_amount, "plan_id": plan_id,
                    "user_id": user_id, "duration": duration, "user_module_input": user_modules,
                    "coupon_code": coupon_code,
                }))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn orders_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/orders";
    require(&state, &actor, "manage-orders").map_err(|e| err_response(&e, err_uri))?;
    let (page, per_page) = parse_pagination(&q);
    let search = q.get("search").cloned().unwrap_or_default();
    let status = q.get("payment_status").cloned().unwrap_or_default();
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM orders WHERE created_by = $1 \
                     AND ($2 = '' OR order_id ILIKE '%' || $2 || '%' OR name ILIKE '%' || $2 || '%' OR email ILIKE '%' || $2 || '%') \
                     AND ($3 = '' OR payment_status = $3)",
                )
                .bind(actor.company_id)
                .bind(&search)
                .bind(&status)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM orders WHERE created_by = $1 \
                     AND ($2 = '' OR order_id ILIKE '%' || $2 || '%' OR name ILIKE '%' || $2 || '%' OR email ILIKE '%' || $2 || '%') \
                     AND ($3 = '' OR payment_status = $3) ORDER BY id DESC LIMIT $4 OFFSET $5) t",
                )
                .bind(actor.company_id)
                .bind(&search)
                .bind(&status)
                .bind(per_page)
                .bind((page - 1) * per_page)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok((rows, total))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(ok_page(rows, page, per_page, total))
}

async fn order_show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/orders";
    require(&state, &actor, "manage-orders").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM orders WHERE id = $1 AND created_by = $2) t")
                    .bind(id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    let row = row.ok_or_else(|| problem_response(&AppError::not_found("order"), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_module_price(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/plans/add-on/update-price";
    require(&state, &actor, "manage-add-on").map_err(|e| err_response(&e, err_uri))?;
    let module_id = body.get("module_id").or_else(|| body.get("id")).and_then(Value::as_i64);
    let module = body.get("module").and_then(Value::as_str).map(str::to_string);
    let monthly = body.get("monthly_price").and_then(Value::as_f64);
    let yearly = body.get("yearly_price").and_then(Value::as_f64);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE add_ons SET monthly_price = COALESCE($1::float8::numeric, monthly_price), \
                     yearly_price = COALESCE($2::float8::numeric, yearly_price), updated_at = now() \
                     WHERE ($3::bigint IS NOT NULL AND id = $3) OR ($4::text IS NOT NULL AND (module = $4 OR package_name = $4 OR name = $4)) \
                     RETURNING row_to_json(add_ons)",
                )
                .bind(monthly)
                .bind(yearly)
                .bind(module_id)
                .bind(module)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("add-on"))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn bank_transfer_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/bank-transfer";
    require(&state, &actor, "manage-bank-transfer-requests").map_err(|e| err_response(&e, err_uri))?;
    let (page, per_page) = parse_pagination(&q);
    let actor = actor.clone();
    let (rows, total) = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bank_transfer_payments WHERE created_by = $1")
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let rows: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM bank_transfer_payments WHERE created_by = $1 ORDER BY id DESC LIMIT $2 OFFSET $3) t",
                )
                .bind(actor.company_id)
                .bind(per_page)
                .bind((page - 1) * per_page)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok((rows, total))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(ok_page(rows, page, per_page, total))
}

async fn bank_transfer_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/bank-transfer";
    let order_id = body.get("order_id").and_then(Value::as_str).ok_or_else(|| problem_response(&AppError::validation("order_id is required"), Some(err_uri)))?.to_string();
    let price = body.get("price").and_then(Value::as_f64).unwrap_or(0.0);
    let currency = body.get("price_currency").and_then(Value::as_str).unwrap_or("USD").to_string();
    let attachment = body.get("attachment").and_then(Value::as_str).map(str::to_string);
    let request = body.get("request").and_then(Value::as_str).map(str::to_string);
    let user_id = body.get("user_id").and_then(Value::as_i64).unwrap_or(actor.user.id);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Value = sqlx::query_scalar(
                    "INSERT INTO bank_transfer_payments (order_id, user_id, price, price_currency, attachment, request, status, type, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3::float8::numeric, $4, $5, $6, 'pending', 'bank_transfer', $7, now(), now()) RETURNING row_to_json(bank_transfer_payments)",
                )
                .bind(&order_id)
                .bind(user_id)
                .bind(price)
                .bind(&currency)
                .bind(attachment)
                .bind(request)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "core.bank_transfer.created", "core.bank_transfer", &order_id, &json!({"order_id": order_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn bank_transfer_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/bank-transfer";
    require(&state, &actor, "manage-bank-transfer-requests").map_err(|e| err_response(&e, err_uri))?;
    let request = body.get("request").and_then(Value::as_str).map(str::to_string);
    let attachment = body.get("attachment").and_then(Value::as_str).map(str::to_string);
    let status = body.get("status").and_then(Value::as_str).map(str::to_string);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE bank_transfer_payments SET request = COALESCE($1, request), attachment = COALESCE($2, attachment), \
                     status = COALESCE($3, status), updated_at = now() WHERE id = $4 AND created_by = $5 RETURNING row_to_json(bank_transfer_payments)",
                )
                .bind(request)
                .bind(attachment)
                .bind(status)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("bank transfer"))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn bank_transfer_decide(
    state: ErpState,
    actor: AuthenticatedActor,
    id: i64,
    approve: bool,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/bank-transfer";
    require(&state, &actor, if approve { "approve-bank-transfer-requests" } else { "reject-bank-transfer-requests" })
        .map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let payment: Option<Value> = sqlx::query_scalar(
                    "UPDATE bank_transfer_payments SET status = $1, updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING row_to_json(bank_transfer_payments)",
                )
                .bind(if approve { "approved" } else { "rejected" })
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(payment) = payment else { return Err(AppError::not_found("bank transfer")); };
                let order_id = payment.get("order_id").and_then(Value::as_str).unwrap_or("");
                let new_status = if approve { "succeeded" } else { "failed" };
                let order: Option<Value> = sqlx::query_scalar(
                    "UPDATE orders SET payment_status = $1, updated_at = now() \
                     WHERE order_id = $2 AND created_by = $3 RETURNING row_to_json(orders)",
                )
                .bind(new_status)
                .bind(order_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if approve {
                    if let Some(plan_id) = order.as_ref().and_then(|o| o.get("plan_id")).and_then(Value::as_i64) {
                        let user_id = payment.get("user_id").and_then(Value::as_i64).unwrap_or(actor.user.id);
                        let _ = assign_plan_inner(tx, &actor, plan_id, "Month", "", user_id).await?;
                    }
                }
                emit(tx, &actor, if approve { "core.bank_transfer.approved" } else { "core.bank_transfer.rejected" }, "core.bank_transfer", &id.to_string(), &json!({"id": id})).await?;
                Ok(json!({"payment": payment, "order": order}))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn bank_transfer_approve(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    bank_transfer_decide(state, actor, id, true).await
}
async fn bank_transfer_reject(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    bank_transfer_decide(state, actor, id, false).await
}

async fn bank_transfer_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/bank-transfer";
    require(&state, &actor, "delete-bank-transfer-requests").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM bank_transfer_payments WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() { return Err(AppError::not_found("bank transfer")); }
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"id": id})))).into_response())
}

async fn addons_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/add-ons";
    require(&state, &actor, "manage-add-on").map_err(|e| err_response(&e, err_uri))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM add_ons ORDER BY priority, id) t")
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn addons_install(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/add-ons";
    require(&state, &actor, "manage-add-on").map_err(|e| err_response(&e, err_uri))?;
    let items: Vec<Value> = if let Some(arr) = body.as_array() {
        arr.clone()
    } else if let Some(arr) = body.get("addons").and_then(Value::as_array) {
        arr.clone()
    } else {
        vec![body]
    };
    let actor = actor.clone();
    let rows = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut out = Vec::new();
                for item in items {
                    let module = item.get("module").and_then(Value::as_str).unwrap_or("");
                    let package_name = item.get("package_name").and_then(Value::as_str).or_else(|| item.get("name").and_then(Value::as_str)).unwrap_or(module);
                    let name = item.get("name").and_then(Value::as_str).unwrap_or(package_name);
                    let monthly = item.get("monthly_price").and_then(Value::as_f64).unwrap_or(0.0);
                    let yearly = item.get("yearly_price").and_then(Value::as_f64).unwrap_or(0.0);
                    let row: Value = sqlx::query_scalar(
                        "INSERT INTO add_ons (name, package_name, module, monthly_price, yearly_price, is_enable, for_admin, priority, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4::float8::numeric, $5::float8::numeric, true, false, 0, now(), now()) RETURNING row_to_json(add_ons)",
                    )
                    .bind(name)
                    .bind(package_name)
                    .bind(module)
                    .bind(monthly)
                    .bind(yearly)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    out.push(row);
                }
                Ok(out)
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn addon_enable(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/add-on";
    require(&state, &actor, "manage-add-on").map_err(|e| err_response(&e, err_uri))?;
    let enabled = body.get("enabled").or_else(|| body.get("is_enable")).and_then(Value::as_bool);
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE add_ons SET is_enable = COALESCE($1, NOT is_enable), updated_at = now() \
                     WHERE module = $2 OR package_name = $2 OR name = $2 RETURNING row_to_json(add_ons)",
                )
                .bind(enabled)
                .bind(&name)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("add-on"))
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn user_active_modules(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM user_active_modules WHERE user_id = $1 ORDER BY id) t")
                    .bind(actor.user.id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)
            })
        })
        .await
        .map_err(|e| err_response(&e, "/api/v1/user/active-modules"))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn user_active_module_remove(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(module): Path<String>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/user/active-modules";
    let actor = actor.clone();
    let module_value = module.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query("DELETE FROM user_active_modules WHERE user_id = $1 AND (module = $2 OR id::text = $2)")
                    .bind(actor.user.id)
                    .bind(&module_value)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                Ok(())
            })
        })
        .await
        .map_err(|e| err_response(&e, err_uri))?;
    Ok(Json(json!(Envelope::ok(json!({"removed": module})))).into_response())
}

pub fn routes() -> Router<ErpState> {
    Router::new()
        .route("/api/v1/plans/apply-coupon", post(apply_coupon))
        .route("/api/v1/plans/{id}/assign-free", post(assign_free))
        .route("/api/v1/plans/{id}/start-trial", post(start_trial))
        .route("/api/v1/plans/{id}/subscribe", get(plan_subscribe_info))
        .route("/api/v1/plans/add-on/update-price", post(update_module_price))
        .route("/api/v1/subscriptions", post(store_subscription))
        .route("/api/v1/orders", get(orders_list))
        .route("/api/v1/orders/{id}", get(order_show))
        .route("/api/v1/bank-transfer", get(bank_transfer_list).post(bank_transfer_store))
        .route("/api/v1/bank-transfer/update/{id}", post(bank_transfer_update))
        .route("/api/v1/bank-transfer/{id}/approve", post(bank_transfer_approve))
        .route("/api/v1/bank-transfer/{id}/reject", post(bank_transfer_reject))
        .route("/api/v1/bank-transfer/{id}", delete(bank_transfer_delete))
        .route("/api/v1/add-ons", get(addons_list))
        .route("/api/v1/add-ons/install", post(addons_install))
        .route("/api/v1/add-on/{name}/enable", post(addon_enable))
        .route("/api/v1/user/active-modules", get(user_active_modules))
        .route("/api/v1/user/active-modules/{module}", delete(user_active_module_remove))
}
