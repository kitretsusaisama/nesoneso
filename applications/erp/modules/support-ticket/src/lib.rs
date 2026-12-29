#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, require_any, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static SUPPORT_TICKET_SETTINGS: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket-settings",
    table: "support_ticket_settings",
    permission_base: "support-ticket-settings",
    resource_type: "support_ticket.setting",
    fields: &[
        f("key", Text { max: 100000 }),
        f("value", OptText { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["key", "created_at", "id"],
    searchable: &["key", "value"],
    default_sort: "created_at",
    auto_code: None,
};

static SUPPORT_TICKET_CUSTOM_PAGES: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket/custom-pages",
    table: "support_ticket_custom_pages",
    permission_base: "support-ticket-custom-pages",
    resource_type: "support_ticket.custom_page",
    fields: &[
        f("contents", Text { max: 100000 }),
        f("description", OptText { max: 100000 }),
        f("enable_page_footer", OptText { max: 100000 }),
        f("slug", Text { max: 100000 }),
        f("title", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["enable_page_footer", "slug", "title", "created_at", "id"],
    searchable: &["contents", "description", "enable_page_footer", "slug", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static SUPPORT_TICKET_QUICK_LINKS: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket/quick-links",
    table: "support_ticket_quick_links",
    permission_base: "support-ticket-quick-links",
    resource_type: "support_ticket.quick_link",
    fields: &[
        f("icon", Text { max: 100000 }),
        f("link", Text { max: 100000 }),
        f("order", OptInt),
        f("title", Text { max: 100000 }),
    ],
    filterable: &["order"],
    sortable: &["icon", "link", "order", "title", "created_at", "id"],
    searchable: &["icon", "link", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static SUPPORT_CONTACTS: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket-contact",
    table: "support_contacts",
    permission_base: "contact",
    resource_type: "support_ticket.contact",
    fields: &[
        f("email", Text { max: 100000 }),
        f("first_name", Text { max: 100000 }),
        f("last_name", Text { max: 100000 }),
        f("message", Text { max: 100000 }),
        f("name", OptText { max: 100000 }),
        f("subject", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["email", "first_name", "last_name", "name", "subject", "created_at", "id"],
    searchable: &["email", "first_name", "last_name", "message", "name", "subject"],
    default_sort: "created_at",
    auto_code: None,
};

static TICKET_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket/ticket-categories",
    table: "ticket_categories",
    permission_base: "ticket-categories",
    resource_type: "support_ticket.ticket_category",
    fields: &[
        f("color", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["color", "name", "created_at", "id"],
    searchable: &["color", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static TICKETS: CrudSpec = CrudSpec {
    path: "/api/v1/support-tickets",
    table: "tickets",
    permission_base: "support-tickets",
    resource_type: "support_ticket.ticket",
    fields: &[
        f("account_type", Text { max: 100000 }),
        f("attachments", OptText { max: 100000 }),
        f("category", OptInt),
        f("description", OptText { max: 100000 }),
        f("email", Text { max: 100000 }),
        f("name", Text { max: 100000 }),
        f("note", OptText { max: 100000 }),
        f("status", Text { max: 100000 }),
        f("subject", Text { max: 100000 }),
        f("ticket_id", Text { max: 100000 }),
        f("user_id", OptInt),
    ],
    filterable: &["account_type", "category", "status", "user_id"],
    sortable: &["account_type", "category", "email", "name", "status", "subject", "ticket_id", "user_id", "created_at", "id"],
    searchable: &["account_type", "attachments", "description", "email", "name", "note", "status", "subject", "ticket_id"],
    default_sort: "created_at",
    auto_code: None,
};

static SUPPORT_TICKET_CONVERSIONS: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket-conversions",
    table: "support_ticket_conversions",
    permission_base: "support-tickets",
    resource_type: "support_ticket.conversion",
    fields: &[
        f("attachments", OptText { max: 100000 }),
        f("description", Text { max: 100000 }),
        f("sender", Text { max: 100000 }),
        f("ticket_id", Int),
    ],
    filterable: &["ticket_id"],
    sortable: &["sender", "ticket_id", "created_at", "id"],
    searchable: &["attachments", "description", "sender"],
    default_sort: "created_at",
    auto_code: None,
};

static SUPPORT_TICKET_FAQS: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket-faq",
    table: "support_ticket_faqs",
    permission_base: "faq",
    resource_type: "support_ticket.faq",
    fields: &[
        f("description", Text { max: 100000 }),
        f("title", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["title", "created_at", "id"],
    searchable: &["description", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static SUPPORT_TICKET_KNOWLEDGE_BASES: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket-knowledge",
    table: "support_ticket_knowledge_bases",
    permission_base: "knowledge-base",
    resource_type: "support_ticket.knowledge_base",
    fields: &[
        f("category", Text { max: 100000 }),
        f("description", Text { max: 100000 }),
        f("title", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["category", "title", "created_at", "id"],
    searchable: &["category", "description", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static KNOWLEDGE_BASE_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket/knowledge-categories",
    table: "knowledge_base_categories",
    permission_base: "knowledge-base",
    resource_type: "support_ticket.knowledge_base_category",
    fields: &[
        f("title", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["title", "created_at", "id"],
    searchable: &["title"],
    default_sort: "created_at",
    auto_code: None,
};

static TICKET_FIELDS: CrudSpec = CrudSpec {
    path: "/api/v1/support-ticket-fields",
    table: "ticket_fields",
    permission_base: "support-tickets",
    resource_type: "support_ticket.field",
    fields: &[
        f("custom_id", OptInt),
        f("is_required", OptBool),
        f("name", OptText { max: 100000 }),
        f("order", OptInt),
        f("placeholder", OptText { max: 100000 }),
        f("status", OptInt),
        f("type", OptText { max: 100000 }),
        f("width", OptText { max: 100000 }),
    ],
    filterable: &["custom_id", "is_required", "order", "status"],
    sortable: &["custom_id", "is_required", "name", "order", "placeholder", "status", "type", "width", "created_at", "id"],
    searchable: &["name", "placeholder", "type", "width"],
    default_sort: "created_at",
    auto_code: None,
};

async fn dashboard(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/dashboard/support-ticket";
    require_any(&state, &actor, &["manage-dashboard-support-ticket", "view-support-tickets", "manage-support-tickets"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tickets WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tickets WHERE created_by = $1 AND status IN ('open','in-progress','new')").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let closed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tickets WHERE created_by = $1 AND status IN ('closed','resolved')").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let categories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ticket_categories WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let faqs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM support_ticket_faqs WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let knowledge: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM support_ticket_knowledge_bases WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            Ok(json!({"total_tickets": total, "open_tickets": open, "closed_tickets": closed, "categories": categories, "faqs": faqs, "knowledge_bases": knowledge}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn update_settings(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/settings";
    require_any(&state, &actor, &["manage-support-ticket-brand-settings", "edit-support-ticket-brand-settings", "manage-support-tickets"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let settings = body.get("settings").and_then(Value::as_object).cloned().ok_or_else(|| problem_response(&AppError::validation("settings object is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let rows = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            for (key, value) in settings {
                let text = match value { Value::String(s) => s, other => other.to_string() };
                let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM support_ticket_settings WHERE key = $1 AND created_by = $2 LIMIT 1")
                    .bind(&key).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
                if let Some(id) = existing {
                    sqlx::query("UPDATE support_ticket_settings SET value = $1, updated_at = now() WHERE id = $2")
                        .bind(&text).bind(id).execute(&mut **tx).await.map_err(pg)?;
                } else {
                    sqlx::query("INSERT INTO support_ticket_settings (key, value, creator_id, created_by, created_at, updated_at) VALUES ($1, $2, $3, $4, now(), now())")
                        .bind(&key).bind(&text).bind(actor.user.id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
                }
            }
            let rows: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT key, value FROM support_ticket_settings WHERE created_by = $1 ORDER BY key) t")
                .bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
            Ok(rows)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn get_fields(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/fields";
    require(&state, &actor, "manage-support-tickets").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM ticket_fields WHERE created_by = $1 ORDER BY \"order\", id) t")
                .bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn store_note(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket";
    require(&state, &actor, "edit-support-tickets").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let note = body.get("note").and_then(Value::as_str).unwrap_or("").to_string();
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE tickets SET note = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(tickets)")
                .bind(&note).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("ticket"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn send_conversion(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(ticket_id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket";
    require(&state, &actor, "edit-support-tickets").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let sender = body.get("sender").and_then(Value::as_str).unwrap_or("admin").to_string();
    let description = body.get("description").and_then(Value::as_str).ok_or_else(|| problem_response(&AppError::validation("description is required"), Some(err_uri)))?.to_string();
    let attachments = body.get("attachments").and_then(Value::as_str).map(str::to_string);
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM tickets WHERE id = $1 AND created_by = $2").bind(ticket_id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if exists.is_none() { return Err(AppError::not_found("ticket")); }
            let row: Value = sqlx::query_scalar(
                "INSERT INTO support_ticket_conversions (ticket_id, sender, description, attachments, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, now(), now()) RETURNING row_to_json(support_ticket_conversions)")
                .bind(ticket_id).bind(&sender).bind(&description).bind(attachments).bind(actor.user.id).bind(actor.company_id)
                .fetch_one(&mut **tx).await.map_err(pg)?;
            emit(tx, &actor, "support_ticket.conversion.created", "support_ticket.conversion", &ticket_id.to_string(), &json!({"ticket_id": ticket_id})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_reply(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((ticket_id, conversion_id)): Path<(i64, i64)>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket";
    require(&state, &actor, "edit-support-tickets").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let sender = body.get("sender").and_then(Value::as_str).map(str::to_string);
    let description = body.get("description").and_then(Value::as_str).map(str::to_string);
    let attachments = body.get("attachments").and_then(Value::as_str).map(str::to_string);
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar(
                "UPDATE support_ticket_conversions c SET sender = COALESCE($1, c.sender), description = COALESCE($2, c.description), \
                 attachments = COALESCE($3, c.attachments), updated_at = now() \
                 WHERE c.id = $4 AND c.ticket_id = $5 AND c.created_by = $6 RETURNING row_to_json(c)")
                .bind(sender).bind(description).bind(attachments).bind(conversion_id).bind(ticket_id).bind(actor.company_id)
                .fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("conversion"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn delete_reply(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path((ticket_id, conversion_id)): Path<(i64, i64)>) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket";
    require(&state, &actor, "edit-support-tickets").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let deleted: Option<i64> = sqlx::query_scalar("DELETE FROM support_ticket_conversions WHERE id = $1 AND ticket_id = $2 AND created_by = $3 RETURNING id")
                .bind(conversion_id).bind(ticket_id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            if deleted.is_none() { return Err(AppError::not_found("conversion")); }
            Ok(json!({"deleted": true, "id": conversion_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))
    .map(|d| Json(json!(Envelope::ok(d))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&SUPPORT_TICKET_SETTINGS))
        .merge(crud_routes(&SUPPORT_TICKET_CUSTOM_PAGES))
        .merge(crud_routes(&SUPPORT_TICKET_QUICK_LINKS))
        .merge(crud_routes(&SUPPORT_CONTACTS))
        .merge(crud_routes(&TICKET_CATEGORIES))
        .merge(crud_routes(&TICKETS))
        .merge(crud_routes(&SUPPORT_TICKET_CONVERSIONS))
        .merge(crud_routes(&SUPPORT_TICKET_FAQS))
        .merge(crud_routes(&SUPPORT_TICKET_KNOWLEDGE_BASES))
        .merge(crud_routes(&KNOWLEDGE_BASE_CATEGORIES))
        .merge(crud_routes(&TICKET_FIELDS))
        .route("/api/v1/dashboard/support-ticket", get(dashboard))
        .route("/api/v1/support-ticket/settings/update", post(update_settings))
        .route("/api/v1/support-ticket/fields/get", get(get_fields))
        .route("/api/v1/support-ticket/{id}/note", post(store_note))
        .route("/api/v1/support-ticket/{id}/send-conversion", post(send_conversion))
        .route("/api/v1/support-ticket/{ticket_id}/reply/{conversion_id}", put(update_reply).delete(delete_reply))
        .route("/api/v1/support-ticket/settings/store", post(update_settings))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    protected.with_state(state)
}
