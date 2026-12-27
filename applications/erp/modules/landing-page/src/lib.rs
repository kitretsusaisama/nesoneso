#![allow(clippy::result_large_err)]

use axum::extract::{Path, RawQuery, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use eghil_framework::AppError;
use eghil_http::{Envelope, HttpPage, PageQuery};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::{FromRow, Postgres, Transaction};

use erp_core_platform::audit::record_audit;
use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::error::problem_response;
use erp_core_platform::outbox::enqueue_outbox;
use erp_core_platform::state::ErpState;

fn pg(e: impl std::fmt::Display) -> AppError {
    AppError::persistence(format!("erp landing-page: {e}"))
}

fn validation_error(message: &str, fields: Map<String, Value>) -> AppError {
    AppError::validation(message).with_details(json!({"fields": Value::Object(fields)}))
}

fn field_error(message: &str, field: &str, detail: &str) -> AppError {
    let mut fields = Map::new();
    fields.insert(field.into(), json!(detail));
    validation_error(message, fields)
}

fn require_cap(
    state: &ErpState,
    actor: &AuthenticatedActor,
    capability: &str,
) -> Result<(), AppError> {
    let snapshot = state
        .policy
        .snapshot(actor.principal_id, actor.tenant_id)
        .ok_or_else(|| AppError::denied("authorization snapshot missing"))?;
    if snapshot.has_capability(capability) {
        Ok(())
    } else {
        Err(AppError::denied(format!("missing capability {capability}")))
    }
}

async fn emit_event(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthenticatedActor,
    action: &str,
    resource_type: &str,
    resource_id: &str,
    metadata: &Value,
) -> Result<(), AppError> {
    record_audit(
        tx,
        actor.tenant_id,
        actor.user.id,
        *actor.principal_id.as_uuid(),
        action,
        resource_type,
        resource_id,
        metadata.clone(),
    )
    .await?;
    enqueue_outbox(
        tx,
        actor.tenant_id,
        action,
        "erp.landing-page",
        json!({
            "resource_type": resource_type,
            "resource_id": resource_id,
            "metadata": metadata,
        }),
    )
    .await?;
    Ok(())
}

fn basename(value: &str) -> String {
    value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .trim()
        .to_string()
}

fn process_image_path(value: &Value, key: &str) -> Value {
    match value {
        Value::String(path) => {
            if path.contains("packages/workdo") {
                Value::String(path.clone())
            } else {
                Value::String(basename(path))
            }
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| match item {
                    Value::String(path) if key == "images" && !path.contains("packages/workdo") => {
                        Value::String(basename(path))
                    }
                    other => other.clone(),
                })
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = Map::new();
            for (child_key, child_value) in map {
                out.insert(
                    child_key.clone(),
                    process_image_path(child_value, child_key),
                );
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn process_sections(value: &mut Value) {
    if let Some(sections) = value.get_mut("sections") {
        *sections = process_image_path(sections, "sections");
    }
}

fn slugify(value: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in value.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(ch.to_ascii_lowercase());
        } else {
            dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "page".to_string()
    } else {
        trimmed.to_string()
    }
}

fn query_pairs(raw: Option<&str>) -> Vec<(String, String)> {
    raw.unwrap_or("")
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|part| part.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn query_get<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn page_query(raw: Option<&str>) -> Result<(PageQuery, Vec<(String, String)>), AppError> {
    let pairs = query_pairs(raw);
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let page = PageQuery::from_pairs(borrowed)?;
    Ok((page, pairs))
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Settings {
    pub id: i64,
    pub company_name: Option<String>,
    pub contact_email: Option<String>,
    pub contact_phone: Option<String>,
    pub contact_address: Option<String>,
    pub config_sections: Option<Value>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

const SETTINGS_COLUMNS: &str = "id, company_name, contact_email, contact_phone, contact_address, \
    config_sections, created_at::text AS created_at, updated_at::text AS updated_at";

#[derive(Debug, Deserialize)]
pub struct SettingsInput {
    #[serde(default)]
    pub company_name: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    #[serde(default)]
    pub contact_address: Option<String>,
    #[serde(default)]
    pub config_sections: Option<Value>,
}

impl SettingsInput {
    fn validate(&mut self) -> Result<(), AppError> {
        let mut fields = Map::new();
        if let Some(name) = &self.company_name {
            if name.len() > 255 {
                fields.insert(
                    "company_name".into(),
                    json!("company_name must be at most 255 characters"),
                );
            }
        }
        if let Some(email) = &self.contact_email {
            if !email.trim().is_empty() && (!email.contains('@') || email.len() > 255) {
                fields.insert("contact_email".into(), json!("contact_email must be valid"));
            }
        }
        if let Some(phone) = &self.contact_phone {
            if phone.len() > 255 {
                fields.insert(
                    "contact_phone".into(),
                    json!("contact_phone must be at most 255 characters"),
                );
            }
        }
        if !fields.is_empty() {
            return Err(validation_error(
                "landing page settings validation failed",
                fields,
            ));
        }
        if let Some(sections) = &mut self.config_sections {
            if !sections.is_object() && !sections.is_array() && !sections.is_null() {
                return Err(field_error(
                    "landing page settings validation failed",
                    "config_sections",
                    "config_sections must be an object or array",
                ));
            }
            process_sections(sections);
        }
        Ok(())
    }
}

fn default_settings() -> Value {
    json!({
        "company_name": "",
        "contact_email": "",
        "contact_phone": "",
        "contact_address": "",
        "config_sections": {
            "sections": [],
            "section_visibility": {
                "header": true, "hero": true, "stats": true, "features": true,
                "modules": true, "benefits": true, "gallery": true, "cta": true, "footer": true
            },
            "section_order": ["header", "hero", "stats", "features", "modules", "benefits", "gallery", "cta", "footer"]
        }
    })
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PlanRow {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub package_price_monthly: f64,
    pub package_price_yearly: f64,
    pub number_of_users: i32,
    pub storage_limit: i32,
    pub modules: Option<Value>,
    pub free_plan: bool,
    pub trial: bool,
    pub trial_days: i32,
    pub orders_count: i64,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct AddonRow {
    pub module: String,
    pub alias: String,
    pub image: Option<String>,
    pub monthly_price: f64,
    pub yearly_price: f64,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct MarketplaceSetting {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub module: Option<String>,
    pub config_sections: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct MarketplaceSettingInput {
    pub module: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub config_sections: Option<Value>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct CustomPage {
    pub id: i64,
    pub title: String,
    pub slug: String,
    pub content: String,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub is_active: bool,
    pub is_disabled: bool,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

const PAGE_COLUMNS: &str = "id, title, slug, content, meta_title, meta_description, is_active, \
    is_disabled, created_at::text AS created_at, updated_at::text AS updated_at";

#[derive(Debug, Deserialize)]
pub struct PageInput {
    pub title: String,
    #[serde(default)]
    pub slug: Option<String>,
    pub content: String,
    #[serde(default)]
    pub meta_title: Option<String>,
    #[serde(default)]
    pub meta_description: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

impl PageInput {
    fn validate(&self, slug_required: bool) -> Result<String, AppError> {
        let mut fields = Map::new();
        if self.title.trim().is_empty() || self.title.len() > 255 {
            fields.insert(
                "title".into(),
                json!("title is required and must be at most 255 characters"),
            );
        }
        if self.content.trim().is_empty() {
            fields.insert("content".into(), json!("content is required"));
        }
        if let Some(meta) = &self.meta_title {
            if meta.len() > 255 {
                fields.insert(
                    "meta_title".into(),
                    json!("meta_title must be at most 255 characters"),
                );
            }
        }
        let slug = match self.slug.as_deref().map(str::trim) {
            Some("") | None if slug_required => {
                fields.insert("slug".into(), json!("slug is required"));
                String::new()
            }
            None | Some("") => slugify(&self.title),
            Some(value) => {
                if value.len() > 255 {
                    fields.insert("slug".into(), json!("slug must be at most 255 characters"));
                }
                value.to_string()
            }
        };
        if !fields.is_empty() {
            return Err(validation_error("custom page validation failed", fields));
        }
        Ok(slug)
    }
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Subscriber {
    pub id: i64,
    pub email: String,
    pub subscribed_at: Option<String>,
    pub ip_address: Option<String>,
    pub country: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub country_code: Option<String>,
    pub isp: Option<String>,
    pub org: Option<String>,
    pub timezone: Option<String>,
    pub user_agent: Option<String>,
    pub browser: Option<String>,
    pub os: Option<String>,
    pub device: Option<String>,
}

const SUBSCRIBER_COLUMNS: &str = "id, email, subscribed_at::text AS subscribed_at, ip_address, \
    country, city, region, country_code, isp, org, timezone, user_agent, browser, os, device";

#[derive(Debug, Deserialize)]
pub struct SubscribeInput {
    pub email: String,
}

pub fn router(state: ErpState) -> Router {
    let public = Router::new()
        .route("/api/v1/landing-page", get(public_landing))
        .route("/api/v1/landing-page/pricing", get(public_pricing))
        .route(
            "/api/v1/landing-page/marketplace/{slug}",
            get(public_marketplace),
        )
        .route("/api/v1/landing-page/pages/{slug}", get(public_page))
        .route(
            "/api/v1/landing-page/newsletter/subscribe",
            post(public_subscribe),
        );
    let protected = protected_routes(state.clone());
    Router::new()
        .merge(public)
        .merge(protected)
        .with_state(state)
}

fn protected_routes(state: ErpState) -> Router<ErpState> {
    let inner = Router::new()
        .route(
            "/api/v1/landing-page/settings",
            get(get_settings).put(put_settings),
        )
        .route(
            "/api/v1/landing-page/marketplace/settings",
            get(get_marketplace_settings).put(put_marketplace_settings),
        )
        .route(
            "/api/v1/landing-page/custom-pages",
            get(list_pages).post(create_page),
        )
        .route(
            "/api/v1/landing-page/custom-pages/{id}",
            put(update_page).delete(delete_page),
        )
        .route(
            "/api/v1/landing-page/newsletter-subscribers",
            get(list_subscribers),
        )
        .route(
            "/api/v1/landing-page/newsletter-subscribers/export",
            get(export_subscribers),
        )
        .route(
            "/api/v1/landing-page/newsletter-subscribers/{id}",
            axum::routing::delete(delete_subscriber),
        );
    inner.route_layer(axum::middleware::from_fn_with_state(state, require_auth))
}

async fn public_landing(State(state): State<ErpState>) -> Result<Json<Value>, Response> {
    let settings: Option<Settings> = sqlx::query_as(&format!(
        "SELECT {SETTINGS_COLUMNS} FROM landing_page_settings ORDER BY id ASC LIMIT 1"
    ))
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page")))?;
    let settings_value = settings
        .map(|s| serde_json::to_value(s).unwrap_or_else(|_| default_settings()))
        .unwrap_or_else(default_settings);
    Ok(Json(json!(Envelope::ok(json!({
        "settings": settings_value,
        "seo_data": {}
    })))))
}

async fn public_pricing(State(state): State<ErpState>) -> Result<Json<Value>, Response> {
    let plans: Vec<PlanRow> = sqlx::query_as(
        "SELECT p.id, p.name, p.description, \
            p.package_price_monthly::float8 AS package_price_monthly, \
            p.package_price_yearly::float8 AS package_price_yearly, \
            p.number_of_users, p.storage_limit, p.modules, p.free_plan, p.trial, p.trial_days, \
            count(o.id)::bigint AS orders_count \
         FROM plans p LEFT JOIN orders o ON o.plan_id = p.id \
         WHERE p.status = true GROUP BY p.id ORDER BY p.id ASC",
    )
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/pricing")))?;
    let active_modules: Vec<AddonRow> = sqlx::query_as(
        "SELECT module, name AS alias, image, monthly_price::float8 AS monthly_price, \
                yearly_price::float8 AS yearly_price \
         FROM add_ons WHERE is_enable = true ORDER BY priority ASC, id ASC",
    )
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/pricing")))?;
    let settings: Option<Settings> = sqlx::query_as(&format!(
        "SELECT {SETTINGS_COLUMNS} FROM landing_page_settings ORDER BY id ASC LIMIT 1"
    ))
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/pricing")))?;
    Ok(Json(json!(Envelope::ok(json!({
        "plans": plans,
        "active_modules": active_modules,
        "settings": settings.map(|s| serde_json::to_value(s).unwrap_or(Value::Null)).unwrap_or(Value::Null),
    })))))
}

async fn public_marketplace(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Json<Value>, Response> {
    let packages: Vec<AddonRow> = sqlx::query_as(
        "SELECT module, name AS alias, image, monthly_price::float8 AS monthly_price, \
                yearly_price::float8 AS yearly_price \
         FROM add_ons WHERE is_enable = true ORDER BY priority ASC, id ASC",
    )
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace")))?;
    let matched: Option<(String, String, Option<String>, f64, f64)> = sqlx::query_as(
        "SELECT module, name, image, monthly_price::float8, yearly_price::float8 \
         FROM add_ons WHERE is_enable = true AND package_name = $1 ORDER BY priority ASC, id ASC LIMIT 1",
    )
    .bind(&slug)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace")))?;
    let Some((module, name, image, monthly_price, yearly_price)) = matched else {
        return Err(problem_response(
            &AppError::not_found("marketplace package"),
            Some("/api/v1/landing-page/marketplace"),
        ));
    };
    let settings: Option<MarketplaceSetting> = sqlx::query_as(
        "SELECT id, title, subtitle, module, config_sections FROM marketplace_settings \
         WHERE module = $1 ORDER BY id ASC LIMIT 1",
    )
    .bind(&module)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace")))?;
    let landing: Option<Settings> = sqlx::query_as(&format!(
        "SELECT {SETTINGS_COLUMNS} FROM landing_page_settings ORDER BY id ASC LIMIT 1"
    ))
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace")))?;
    Ok(Json(json!(Envelope::ok(json!({
        "package": {"module": module, "name": name, "image": image, "monthly_price": monthly_price, "yearly_price": yearly_price},
        "packages": packages,
        "settings": settings,
        "landing_page_settings": landing,
    })))))
}

async fn get_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "manage-landing-page")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/settings")))?;
    let settings: Option<Settings> = sqlx::query_as(&format!(
        "SELECT {SETTINGS_COLUMNS} FROM landing_page_settings ORDER BY id ASC LIMIT 1"
    ))
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/settings")))?;
    let pages: Vec<CustomPage> = sqlx::query_as(&format!(
        "SELECT {PAGE_COLUMNS} FROM custom_pages WHERE is_active = true ORDER BY id ASC"
    ))
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/settings")))?;
    Ok(Json(json!(Envelope::ok(json!({
        "settings": settings.map(|s| serde_json::to_value(s).unwrap_or_else(|_| default_settings())).unwrap_or_else(default_settings),
        "custom_pages": pages,
    })))))
}

async fn put_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(mut input): Json<SettingsInput>,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "edit-landing-page")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/settings")))?;
    input
        .validate()
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/settings")))?;
    let row = state
        .pool
        .raw()
        .begin()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/settings")))?;
    let mut tx = row;
    let settings: Settings = sqlx::query_as(&format!(
        "INSERT INTO landing_page_settings \
         (id, company_name, contact_email, contact_phone, contact_address, config_sections) \
         VALUES (1, $1, $2, $3, $4, $5) \
         ON CONFLICT (id) DO UPDATE SET \
            company_name = EXCLUDED.company_name, \
            contact_email = EXCLUDED.contact_email, \
            contact_phone = EXCLUDED.contact_phone, \
            contact_address = EXCLUDED.contact_address, \
            config_sections = EXCLUDED.config_sections, \
            updated_at = CURRENT_TIMESTAMP \
         RETURNING {SETTINGS_COLUMNS}"
    ))
    .bind(input.company_name.as_deref().map(str::trim))
    .bind(input.contact_email.as_deref().map(str::trim))
    .bind(input.contact_phone.as_deref().map(str::trim))
    .bind(input.contact_address.as_deref())
    .bind(&input.config_sections)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/settings")))?;
    emit_event(
        &mut tx,
        &actor,
        "landing-page.settings.updated",
        "landing_page_setting",
        &settings.id.to_string(),
        &json!({"company_name": settings.company_name}),
    )
    .await
    .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/settings")))?;
    tx.commit()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/settings")))?;
    Ok(Json(json!(Envelope::ok(settings))))
}

async fn get_marketplace_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "manage-marketplace-settings")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/marketplace/settings")))?;
    let pairs = query_pairs(raw.as_deref());
    let module = query_get(&pairs, "module").unwrap_or("");
    let settings: Option<MarketplaceSetting> = sqlx::query_as(
        "SELECT id, title, subtitle, module, config_sections FROM marketplace_settings \
         WHERE module = $1 ORDER BY id ASC LIMIT 1",
    )
    .bind(module)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings")))?;
    let active: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT module, name, package_name FROM add_ons WHERE is_enable = true ORDER BY priority ASC, id ASC",
    )
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| {
        problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings"))
    })?;
    let active: Vec<Value> = active
        .into_iter()
        .map(|(module, name, package_name)| {
            json!({"module": module, "name": name, "version": "1.0.0", "package_name": package_name})
        })
        .collect();
    let settings_value = settings.map(|s| serde_json::to_value(s).unwrap_or(Value::Null));
    Ok(Json(json!(Envelope::ok(json!({
        "settings": settings_value,
        "active_modules": active,
        "selected_module": module,
    })))))
}

async fn put_marketplace_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(mut input): Json<MarketplaceSettingInput>,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "manage-marketplace-settings")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/marketplace/settings")))?;
    let mut fields = Map::new();
    let module = input.module.trim().to_string();
    if module.is_empty() || module.len() > 255 {
        fields.insert(
            "module".into(),
            json!("module is required and must be at most 255 characters"),
        );
    }
    if let Some(title) = &input.title {
        if title.len() > 255 {
            fields.insert(
                "title".into(),
                json!("title must be at most 255 characters"),
            );
        }
    }
    if let Some(sections) = &mut input.config_sections {
        if !sections.is_object() && !sections.is_array() && !sections.is_null() {
            fields.insert(
                "config_sections".into(),
                json!("config_sections must be an object or array"),
            );
        }
        process_sections(sections);
    }
    if !fields.is_empty() {
        return Err(problem_response(
            &validation_error("marketplace settings validation failed", fields),
            Some("/api/v1/landing-page/marketplace/settings"),
        ));
    }
    let title = input
        .title
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("Marketplace")
        .to_string();
    let mut tx =
        state.pool.raw().begin().await.map_err(|e| {
            problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings"))
        })?;
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM marketplace_settings WHERE module = $1 ORDER BY id ASC LIMIT 1",
    )
    .bind(&module)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings")))?;
    let settings: MarketplaceSetting = if let Some(id) = existing {
        sqlx::query_as(
            "UPDATE marketplace_settings SET title = $1, subtitle = $2, config_sections = $3 \
             WHERE id = $4 RETURNING id, title, subtitle, module, config_sections",
        )
        .bind(&title)
        .bind(input.subtitle.as_deref())
        .bind(&input.config_sections)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings")))?
    } else {
        sqlx::query_as(
            "INSERT INTO marketplace_settings (title, subtitle, module, config_sections) \
             VALUES ($1, $2, $3, $4) RETURNING id, title, subtitle, module, config_sections",
        )
        .bind(&title)
        .bind(input.subtitle.as_deref())
        .bind(&module)
        .bind(&input.config_sections)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings")))?
    };
    emit_event(
        &mut tx,
        &actor,
        "landing-page.marketplace.updated",
        "marketplace_setting",
        &settings.id.to_string(),
        &json!({"module": module, "title": settings.title}),
    )
    .await
    .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/marketplace/settings")))?;
    tx.commit()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/marketplace/settings")))?;
    Ok(Json(json!(Envelope::ok(settings))))
}

async fn list_pages(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "manage-custom-pages")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let (page, pairs) = page_query(raw.as_deref())
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let title = query_get(&pairs, "title").unwrap_or("").to_string();
    let direction = match query_get(&pairs, "direction")
        .unwrap_or("desc")
        .to_ascii_lowercase()
        .as_str()
    {
        "asc" => "ASC",
        _ => "DESC",
    };
    let sort = match query_get(&pairs, "sort").unwrap_or("created_at") {
        "title" => "title",
        "slug" => "slug",
        "is_active" => "is_active",
        "id" => "id",
        _ => "created_at",
    };
    let limit = page.limit() as i64;
    let offset = page.offset() as i64;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM custom_pages WHERE ($1 = '' OR title ILIKE '%' || $1 || '%')",
    )
    .bind(&title)
    .fetch_one(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    let rows: Vec<CustomPage> = sqlx::query_as(&format!(
        "SELECT {PAGE_COLUMNS} FROM custom_pages \
         WHERE ($1 = '' OR title ILIKE '%' || $1 || '%') \
         ORDER BY {sort} {direction}, id DESC LIMIT $2 OFFSET $3"
    ))
    .bind(&title)
    .bind(limit)
    .bind(offset)
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    let http_page = HttpPage::new(rows, page.page, page.per_page, Some(total as u64));
    let meta = http_page.meta();
    let envelope = Envelope::ok(http_page.items).with_meta(meta);
    Ok(Json(serde_json::to_value(envelope).unwrap_or(Value::Null)))
}

async fn create_page(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(input): Json<PageInput>,
) -> Result<Response, Response> {
    require_cap(&state, &actor, "create-custom-pages")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let slug = input
        .validate(false)
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let mut tx = state
        .pool
        .raw()
        .begin()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    let duplicate: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM custom_pages WHERE slug = $1)")
            .bind(&slug)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    if duplicate {
        return Err(problem_response(
            &field_error(
                "custom page validation failed",
                "slug",
                "slug has already been taken",
            ),
            Some("/api/v1/landing-page/custom-pages"),
        ));
    }
    let page: CustomPage = sqlx::query_as(&format!(
        "INSERT INTO custom_pages (title, slug, content, meta_title, meta_description, is_active) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {PAGE_COLUMNS}"
    ))
    .bind(input.title.trim())
    .bind(&slug)
    .bind(&input.content)
    .bind(input.meta_title.as_deref())
    .bind(input.meta_description.as_deref())
    .bind(input.is_active.unwrap_or(true))
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    emit_event(
        &mut tx,
        &actor,
        "landing-page.page.created",
        "custom_page",
        &page.id.to_string(),
        &json!({"slug": page.slug, "title": page.title}),
    )
    .await
    .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    tx.commit()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    Ok((StatusCode::CREATED, Json(json!(Envelope::ok(page)))).into_response())
}

async fn update_page(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(input): Json<PageInput>,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "edit-custom-pages")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let slug = input
        .validate(true)
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let mut tx = state
        .pool
        .raw()
        .begin()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    let existing: Option<CustomPage> = sqlx::query_as(&format!(
        "SELECT {PAGE_COLUMNS} FROM custom_pages WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    if existing.is_none() {
        return Err(problem_response(
            &AppError::not_found("custom page"),
            Some("/api/v1/landing-page/custom-pages"),
        ));
    }
    let duplicate: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM custom_pages WHERE slug = $1 AND id <> $2)",
    )
    .bind(&slug)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    if duplicate {
        return Err(problem_response(
            &field_error(
                "custom page validation failed",
                "slug",
                "slug has already been taken",
            ),
            Some("/api/v1/landing-page/custom-pages"),
        ));
    }
    let page: CustomPage = sqlx::query_as(&format!(
        "UPDATE custom_pages SET title = $1, slug = $2, content = $3, meta_title = $4, \
            meta_description = $5, is_active = $6 WHERE id = $7 RETURNING {PAGE_COLUMNS}"
    ))
    .bind(input.title.trim())
    .bind(&slug)
    .bind(&input.content)
    .bind(input.meta_title.as_deref())
    .bind(input.meta_description.as_deref())
    .bind(input.is_active.unwrap_or(true))
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    emit_event(
        &mut tx,
        &actor,
        "landing-page.page.updated",
        "custom_page",
        &page.id.to_string(),
        &json!({"slug": page.slug, "title": page.title}),
    )
    .await
    .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    tx.commit()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    Ok(Json(json!(Envelope::ok(page))))
}

async fn delete_page(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "delete-custom-pages")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    let mut tx = state
        .pool
        .raw()
        .begin()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    let existing: Option<CustomPage> = sqlx::query_as(&format!(
        "SELECT {PAGE_COLUMNS} FROM custom_pages WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    let Some(existing) = existing else {
        return Err(problem_response(
            &AppError::not_found("custom page"),
            Some("/api/v1/landing-page/custom-pages"),
        ));
    };
    if existing.is_disabled {
        return Err(problem_response(
            &AppError::conflict("This page cannot be deleted."),
            Some("/api/v1/landing-page/custom-pages"),
        ));
    }
    sqlx::query("DELETE FROM custom_pages WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    emit_event(
        &mut tx,
        &actor,
        "landing-page.page.deleted",
        "custom_page",
        &id.to_string(),
        &json!({"slug": existing.slug}),
    )
    .await
    .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/custom-pages")))?;
    tx.commit()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/custom-pages")))?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true})))))
}

async fn public_page(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Json<Value>, Response> {
    let page: Option<CustomPage> = sqlx::query_as(&format!(
        "SELECT {PAGE_COLUMNS} FROM custom_pages WHERE slug = $1 AND is_active = true LIMIT 1"
    ))
    .bind(&slug)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/pages")))?;
    let Some(page) = page else {
        return Err(problem_response(
            &AppError::not_found("custom page"),
            Some("/api/v1/landing-page/pages"),
        ));
    };
    let settings: Option<Settings> = sqlx::query_as(&format!(
        "SELECT {SETTINGS_COLUMNS} FROM landing_page_settings ORDER BY id ASC LIMIT 1"
    ))
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/pages")))?;
    Ok(Json(json!(Envelope::ok(json!({
        "page": page,
        "landing_page_settings": settings,
    })))))
}

fn parse_user_agent(ua: &str) -> (String, String, String) {
    let lower = ua.to_ascii_lowercase();
    let browser = if lower.contains("edg/") {
        "Edge"
    } else if lower.contains("chrome/") {
        "Chrome"
    } else if lower.contains("firefox/") {
        "Firefox"
    } else if lower.contains("safari/") {
        "Safari"
    } else {
        "Unknown"
    };
    let os = if lower.contains("android") {
        "Android"
    } else if lower.contains("iphone") || lower.contains("ipad") {
        "iOS"
    } else if lower.contains("windows") {
        "Windows"
    } else if lower.contains("mac os") {
        "macOS"
    } else if lower.contains("linux") {
        "Linux"
    } else {
        "Unknown"
    };
    let device =
        if lower.contains("mobile") || lower.contains("android") || lower.contains("iphone") {
            "mobile"
        } else if lower.contains("ipad") || lower.contains("tablet") {
            "tablet"
        } else {
            "desktop"
        };
    (browser.to_string(), os.to_string(), device.to_string())
}

async fn public_subscribe(
    State(state): State<ErpState>,
    headers: HeaderMap,
    Json(input): Json<SubscribeInput>,
) -> Result<Response, Response> {
    let email = input.email.trim().to_ascii_lowercase();
    let mut fields = Map::new();
    if email.is_empty()
        || email.len() > 255
        || !email.contains('@')
        || email.starts_with('@')
        || email.ends_with('@')
    {
        fields.insert("email".into(), json!("email must be a valid address"));
    }
    if !fields.is_empty() {
        return Err(problem_response(
            &validation_error("newsletter validation failed", fields),
            Some("/api/v1/landing-page/newsletter/subscribe"),
        ));
    }
    let duplicate: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM newsletter_subscribers WHERE email = $1)")
            .bind(&email)
            .fetch_one(state.pool.raw())
            .await
            .map_err(|e| {
                problem_response(&pg(e), Some("/api/v1/landing-page/newsletter/subscribe"))
            })?;
    if duplicate {
        return Err(problem_response(
            &field_error(
                "newsletter validation failed",
                "email",
                "This email is already subscribed to our newsletter.",
            ),
            Some("/api/v1/landing-page/newsletter/subscribe"),
        ));
    }
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("127.0.0.1")
        .to_string();
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let (browser, os, device) = parse_user_agent(user_agent.as_deref().unwrap_or(""));
    let local =
        ip == "127.0.0.1" || ip == "::1" || ip.starts_with("192.168.") || ip.starts_with("10.");
    let mut tx =
        state.pool.raw().begin().await.map_err(|e| {
            problem_response(&pg(e), Some("/api/v1/landing-page/newsletter/subscribe"))
        })?;
    let subscriber: Subscriber = sqlx::query_as(&format!(
        "INSERT INTO newsletter_subscribers \
         (email, subscribed_at, ip_address, country, city, region, isp, org, timezone, \
          user_agent, browser, os, device) \
         VALUES ($1, CURRENT_TIMESTAMP, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         RETURNING {SUBSCRIBER_COLUMNS}"
    ))
    .bind(&email)
    .bind(&ip)
    .bind(if local { Some("Local") } else { None })
    .bind(if local { Some("Local") } else { None })
    .bind(if local { Some("Local") } else { None })
    .bind(if local { Some("Local Network") } else { None })
    .bind(if local { Some("Local") } else { None })
    .bind(if local { Some("Local") } else { None })
    .bind(&user_agent)
    .bind(&browser)
    .bind(&os)
    .bind(&device)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/newsletter/subscribe")))?;
    sqlx::query(
        "INSERT INTO erp_audit_log (action, resource_type, resource_id, metadata) \
         VALUES ('landing-page.newsletter.subscribed', 'newsletter_subscriber', $1, $2)",
    )
    .bind(subscriber.id.to_string())
    .bind(json!({"subscriber_id": subscriber.id}))
    .execute(&mut *tx)
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/newsletter/subscribe")))?;
    tx.commit()
        .await
        .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/newsletter/subscribe")))?;
    Ok((
        StatusCode::CREATED,
        Json(json!(Envelope::ok(json!({
            "subscriber": subscriber,
            "message": "Thank you for subscribing to our newsletter!"
        })))),
    )
        .into_response())
}

async fn list_subscribers(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "manage-newsletter-subscribers")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/newsletter-subscribers")))?;
    let (page, pairs) = page_query(raw.as_deref())
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/newsletter-subscribers")))?;
    let email = query_get(&pairs, "email").unwrap_or("").to_string();
    let direction = match query_get(&pairs, "direction")
        .unwrap_or("desc")
        .to_ascii_lowercase()
        .as_str()
    {
        "asc" => "ASC",
        _ => "DESC",
    };
    let sort = match query_get(&pairs, "sort").unwrap_or("subscribed_at") {
        "email" => "email",
        "id" => "id",
        _ => "subscribed_at",
    };
    let limit = page.limit() as i64;
    let offset = page.offset() as i64;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM newsletter_subscribers WHERE ($1 = '' OR email ILIKE '%' || $1 || '%')",
    )
    .bind(&email)
    .fetch_one(state.pool.raw())
    .await
    .map_err(|e| {
        problem_response(&pg(e), Some("/api/v1/landing-page/newsletter-subscribers"))
    })?;
    let rows: Vec<Subscriber> = sqlx::query_as(&format!(
        "SELECT {SUBSCRIBER_COLUMNS} FROM newsletter_subscribers \
         WHERE ($1 = '' OR email ILIKE '%' || $1 || '%') \
         ORDER BY {sort} {direction}, id DESC LIMIT $2 OFFSET $3"
    ))
    .bind(&email)
    .bind(limit)
    .bind(offset)
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some("/api/v1/landing-page/newsletter-subscribers")))?;
    let http_page = HttpPage::new(rows, page.page, page.per_page, Some(total as u64));
    let meta = http_page.meta();
    let envelope = Envelope::ok(http_page.items).with_meta(meta);
    Ok(Json(serde_json::to_value(envelope).unwrap_or(Value::Null)))
}

async fn delete_subscriber(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, Response> {
    require_cap(&state, &actor, "delete-newsletter-subscribers")
        .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/newsletter-subscribers")))?;
    let mut tx = state.pool.raw().begin().await.map_err(|e| {
        problem_response(&pg(e), Some("/api/v1/landing-page/newsletter-subscribers"))
    })?;
    let deleted: Option<i64> =
        sqlx::query_scalar("DELETE FROM newsletter_subscribers WHERE id = $1 RETURNING id")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| {
                problem_response(&pg(e), Some("/api/v1/landing-page/newsletter-subscribers"))
            })?;
    let Some(deleted) = deleted else {
        return Err(problem_response(
            &AppError::not_found("newsletter subscriber"),
            Some("/api/v1/landing-page/newsletter-subscribers"),
        ));
    };
    emit_event(
        &mut tx,
        &actor,
        "landing-page.subscriber.deleted",
        "newsletter_subscriber",
        &deleted.to_string(),
        &json!({}),
    )
    .await
    .map_err(|e| problem_response(&e, Some("/api/v1/landing-page/newsletter-subscribers")))?;
    tx.commit().await.map_err(|e| {
        problem_response(&pg(e), Some("/api/v1/landing-page/newsletter-subscribers"))
    })?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true})))))
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

async fn export_subscribers(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    require_cap(&state, &actor, "export-newsletter-subscribers").map_err(|e| {
        problem_response(
            &e,
            Some("/api/v1/landing-page/newsletter-subscribers/export"),
        )
    })?;
    let pairs = query_pairs(raw.as_deref());
    let email = query_get(&pairs, "email").unwrap_or("").to_string();
    let rows: Vec<Subscriber> = sqlx::query_as(&format!(
        "SELECT {SUBSCRIBER_COLUMNS} FROM newsletter_subscribers \
         WHERE ($1 = '' OR email ILIKE '%' || $1 || '%') ORDER BY subscribed_at DESC, id DESC"
    ))
    .bind(&email)
    .fetch_all(state.pool.raw())
    .await
    .map_err(|e| {
        problem_response(
            &pg(e),
            Some("/api/v1/landing-page/newsletter-subscribers/export"),
        )
    })?;
    let mut out = String::from(
        "Email,Subscribed At,IP Address,Country,City,Region,ISP,Organization,Timezone,Browser,OS,Device\n",
    );
    for s in rows {
        let fields = [
            s.email.as_str(),
            s.subscribed_at.as_deref().unwrap_or(""),
            s.ip_address.as_deref().unwrap_or(""),
            s.country.as_deref().unwrap_or(""),
            s.city.as_deref().unwrap_or(""),
            s.region.as_deref().unwrap_or(""),
            s.isp.as_deref().unwrap_or(""),
            s.org.as_deref().unwrap_or(""),
            s.timezone.as_deref().unwrap_or(""),
            s.browser.as_deref().unwrap_or(""),
            s.os.as_deref().unwrap_or(""),
            s.device.as_deref().unwrap_or(""),
        ];
        out.push_str(
            &fields
                .iter()
                .map(|field| csv_escape(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    let mut response = Response::new(axum::body::Body::from(out));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"newsletter_subscribers.csv\""),
    );
    Ok(response)
}
