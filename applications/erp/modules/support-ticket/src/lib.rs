#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use eghil_framework::{AppError, TenantId};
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

async fn support_reply_edit(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((ticket_id, conversion_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/{ticket_id}/reply/{conversion_id}/edit";
    require_any(&state, &actor, &["manage-support-tickets", "edit-support-tickets"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_conversions WHERE id = $1 AND ticket_id = $2 AND created_by = $3) t",
                )
                .bind(conversion_id)
                .bind(ticket_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("reply"), Some(err_uri)));
    };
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


fn portal_uri(slug: &str, suffix: &str) -> String {
    format!("/api/v1/support-ticket/portal/{slug}{suffix}")
}

async fn portal_company(
    state: &ErpState,
    slug: &str,
) -> Result<(i64, String, TenantId), Response> {
    let uri = portal_uri(slug, "");
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(NULLIF(slug, ''), id::text) FROM users WHERE slug = $1 OR id::text = $1 LIMIT 1",
    )
    .bind(slug)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(&uri)))?;
    let Some((company_id, user_slug)) = row else {
        return Err(problem_response(&AppError::not_found("support portal"), Some(&uri)));
    };
    let tenant = erp_core_platform::tenant::ensure_company_tenant(state.pool.raw(), company_id)
        .await
        .map_err(|e| problem_response(&e, Some(&uri)))?;
    Ok((company_id, user_slug, tenant))
}

async fn portal_tx<T, F>(state: &ErpState, tenant: TenantId, uri: &str, f: F) -> Result<T, Response>
where
    T: Send,
    F: for<'a, 'b> FnOnce(
            &'a mut sqlx::Transaction<'b, sqlx::Postgres>,
        ) -> erp_core_platform::compat_pool::TxnTask<'a, T>
        + Send,
{
    state
        .pool
        .with_tenant(tenant, f)
        .await
        .map_err(|e| problem_response(&e, Some(uri)))
}

async fn portal_settings_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
) -> Result<serde_json::Map<String, Value>, AppError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT key, value FROM support_ticket_settings WHERE created_by = $1 ORDER BY key",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(pg)?;
    let mut map = serde_json::Map::new();
    for (k, v) in rows {
        map.insert(k, json!(v.unwrap_or_default()));
    }
    Ok(map)
}

async fn portal_conversions_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
    ticket_id: i64,
) -> Result<Vec<Value>, AppError> {
    sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_conversions WHERE ticket_id = $1 AND created_by = $2 ORDER BY id) t",
    )
    .bind(ticket_id)
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(pg)
}

async fn portal_index(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "");
    let data: Value = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let settings = portal_settings_in(tx, company_id).await?;
            let categories: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM ticket_categories WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let faqs: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_faqs WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let knowledge_categories: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM knowledge_base_categories WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let knowledge: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_knowledge_bases WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let quick_links: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_quick_links WHERE created_by = $1 ORDER BY \"order\", id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let custom_pages: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT slug, title, enable_page_footer FROM support_ticket_custom_pages WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let fields: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM ticket_fields WHERE created_by = $1 ORDER BY \"order\", id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            Ok(json!({
                "company_id": company_id,
                "slug": user_slug,
                "settings": settings,
                "categories": categories,
                "faqs": faqs,
                "knowledge_categories": knowledge_categories,
                "knowledge": knowledge,
                "quick_links": quick_links,
                "custom_pages": custom_pages,
                "fields": fields,
            }))
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn portal_create_form(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/create");
    let data: Value = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let settings = portal_settings_in(tx, company_id).await?;
            let categories: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM ticket_categories WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let fields: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM ticket_fields WHERE created_by = $1 ORDER BY \"order\", id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            Ok(json!({
                "categories": categories,
                "fields": fields,
                "settings": settings,
            }))
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

fn portal_text(body: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(s) = v.as_str() {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            } else if !v.is_null() {
                return v.to_string();
            }
        }
    }
    String::new()
}

async fn portal_ticket_create(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/store");
    let email = portal_text(&body, &["email"]);
    let name = portal_text(&body, &["name"]);
    let subject = portal_text(&body, &["subject"]);
    let description = portal_text(&body, &["description"]);
    if email.is_empty() || name.is_empty() || subject.is_empty() {
        return Err(problem_response(
            &AppError::validation("name, email, and subject are required"),
            Some(&uri),
        ));
    }
    let category = body
        .get("category")
        .or_else(|| body.get("category_id"))
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
    let status = {
        let value = portal_text(&body, &["status"]);
        if value.is_empty() { "In Progress".to_string() } else { value }
    };
    let attachments = match body.get("attachments") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) if !v.is_null() => Some(v.to_string()),
        _ => Some("[]".to_string()),
    };
    let ticket_id = {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        format!("{}", nanos / 1_000_000_000)
    };
    let fields: Vec<(String, Value)> = body
        .get("fields")
        .and_then(Value::as_object)
        .map(|obj| obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    let ticket_id_row = ticket_id.clone();
    let ticket: Value = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let ticket: Value = sqlx::query_scalar(
                "INSERT INTO tickets (ticket_id, name, email, account_type, category, subject, status, description, attachments, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1,$2,$3,'custom',$4,$5,$6,$7,$8,$9,$9,now(),now()) RETURNING row_to_json(tickets)",
            )
            .bind(&ticket_id_row)
            .bind(&name)
            .bind(&email)
            .bind(category)
            .bind(&subject)
            .bind(&status)
            .bind(&description)
            .bind(&attachments)
            .bind(company_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(pg)?;
            let record_id = ticket.get("id").and_then(Value::as_i64).unwrap_or_default();
            for (field_key, value) in fields {
                let field_id: Option<i64> = if let Ok(fid) = field_key.parse::<i64>() {
                    Some(fid)
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM ticket_fields WHERE created_by = $1 AND \"name\" = $2 LIMIT 1",
                    )
                    .bind(company_id)
                    .bind(&field_key)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                };
                if let Some(field_id) = field_id {
                    sqlx::query(
                        "INSERT INTO ticket_field_values (field_id, record_id, value, created_at, updated_at) VALUES ($1,$2,$3,now(),now())",
                    )
                    .bind(field_id)
                    .bind(record_id)
                    .bind(value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string()))
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
            }
            Ok(ticket)
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "The Ticket has been created successfully",
        "ticket": ticket,
        "ticket_link": format!("/api/v1/support-ticket/portal/{}/tickets/{}", user_slug, ticket_id),
    })))).into_response())
}

async fn portal_ticket_by_external(
    State(state): State<ErpState>,
    Path((slug, ticket_id)): Path<(String, String)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/tickets");
    let data: Option<Value> = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let ticket: Option<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM tickets WHERE ticket_id = $1 AND created_by = $2 LIMIT 1) t",
            )
            .bind(&ticket_id)
            .bind(company_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)?;
            let Some(ticket) = ticket else { return Ok(None); };
            let id = ticket.get("id").and_then(Value::as_i64).unwrap_or_default();
            let conversions = portal_conversions_in(tx, company_id, id).await?;
            Ok(Some(json!({"ticket": ticket, "conversions": conversions})))
        })
    })
    .await?;
    let Some(data) = data else {
        return Err(problem_response(&AppError::not_found("ticket"), Some(&uri)));
    };
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn portal_search(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/search");
    let ticket_id = portal_text(&body, &["ticket_id"]);
    let email = portal_text(&body, &["email"]);
    if ticket_id.is_empty() || email.is_empty() {
        return Err(problem_response(
            &AppError::validation("Please provide both ticket ID and email."),
            Some(&uri),
        ));
    }
    let ticket_id_link = ticket_id.clone();
    let data: Value = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let ticket: Option<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM tickets WHERE ticket_id = $1 AND LOWER(email) = LOWER($2) AND created_by = $3 LIMIT 1) t",
            )
            .bind(&ticket_id)
            .bind(&email)
            .bind(company_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)?;
            let Some(ticket) = ticket else {
                return Err(AppError::validation("Ticket not found."));
            };
            let id = ticket.get("id").and_then(Value::as_i64).unwrap_or_default();
            let conversions = portal_conversions_in(tx, company_id, id).await?;
            Ok(json!({
                "ticket": ticket,
                "conversions": conversions,
                "ticket_link": format!("/api/v1/support-ticket/portal/{}/tickets/{}", user_slug, ticket_id_link),
            }))
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn portal_search_form(State(_state): State<ErpState>, Path(slug): Path<String>) -> Result<Response, Response> {
    Ok(Json(json!(Envelope::ok(json!({"slug": slug, "search_enabled": true})))).into_response())
}

async fn portal_knowledge(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/knowledge");
    let data: Value = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let categories: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM knowledge_base_categories WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            let articles: Vec<Value> = sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_knowledge_bases WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)?;
            Ok(json!({"categories": categories, "articles": articles}))
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn portal_knowledge_article(
    State(state): State<ErpState>,
    Path((slug, id)): Path<(String, i64)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/knowledge");
    let row: Option<Value> = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_knowledge_bases WHERE id = $1 AND created_by = $2) t",
            )
            .bind(id)
            .bind(company_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)
        })
    })
    .await?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("knowledge article"), Some(&uri))),
    }
}

async fn portal_faq(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/faq");
    let rows: Vec<Value> = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_faqs WHERE created_by = $1 ORDER BY id) t",
            )
            .bind(company_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(pg)
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn portal_contact_info(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/contact");
    let settings = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move { portal_settings_in(tx, company_id).await })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(json!({"settings": settings})))).into_response())
}

async fn portal_contact_page(
    State(state): State<ErpState>,
    Path((slug, pageslug)): Path<(String, String)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/support-page");
    let row: Option<Value> = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(
                "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_custom_pages WHERE slug = $1 AND created_by = $2 LIMIT 1) t",
            )
            .bind(&pageslug)
            .bind(company_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)
        })
    })
    .await?;
    match row {
        Some(row) => Ok(Json(json!(Envelope::ok(row))).into_response()),
        None => Err(problem_response(&AppError::not_found("page"), Some(&uri))),
    }
}

async fn portal_contact_store(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/contact");
    let first_name = portal_text(&body, &["first_name", "firstName"]);
    let last_name = portal_text(&body, &["last_name", "lastName"]);
    let email = portal_text(&body, &["email"]);
    let subject = portal_text(&body, &["subject"]);
    let message = portal_text(&body, &["message", "description"]);
    if first_name.is_empty() || email.is_empty() || message.is_empty() {
        return Err(problem_response(
            &AppError::validation("first_name, email, and message are required"),
            Some(&uri),
        ));
    }
    let name = portal_text(&body, &["name"]);
    let display_name = if name.is_empty() {
        format!("{first_name} {last_name}").trim().to_string()
    } else {
        name
    };
    let row: Value = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(
                "INSERT INTO support_contacts (first_name, last_name, email, subject, message, name, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$7,now(),now()) RETURNING row_to_json(support_contacts)",
            )
            .bind(&first_name)
            .bind(&last_name)
            .bind(&email)
            .bind(&subject)
            .bind(&message)
            .bind(&display_name)
            .bind(company_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(pg)
        })
    })
    .await?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "contact": row})))).into_response())
}

async fn portal_ticket_reply(
    State(state): State<ErpState>,
    Path((slug, ticket_id)): Path<(String, i64)>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = portal_company(&state, &slug).await?;
    let uri = portal_uri(&user_slug, "/reply");
    let description = portal_text(&body, &["description", "message", "body"]);
    if description.is_empty() {
        return Err(problem_response(
            &AppError::validation("description is required"),
            Some(&uri),
        ));
    }
    let sender = {
        let value = portal_text(&body, &["sender"]);
        if value.is_empty() { "customer".to_string() } else { value }
    };
    let attachments = match body.get("attachments") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) if !v.is_null() => Some(v.to_string()),
        _ => None,
    };
    let row: Option<Value> = portal_tx(&state, tenant, &uri, move |tx| {
        Box::pin(async move {
            let exists: Option<i64> =
                sqlx::query_scalar("SELECT id FROM tickets WHERE id = $1 AND created_by = $2")
                    .bind(ticket_id)
                    .bind(company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
            if exists.is_none() {
                return Ok(None);
            }
            sqlx::query_scalar(
                "INSERT INTO support_ticket_conversions (ticket_id, sender, description, attachments, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1,$2,$3,$4,$5,$5,now(),now()) RETURNING row_to_json(support_ticket_conversions)",
            )
            .bind(ticket_id)
            .bind(&sender)
            .bind(&description)
            .bind(&attachments)
            .bind(company_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)
        })
    })
    .await?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("ticket"), Some(&uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn support_contact_show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket-contact/{id}/show";
    require_any(&state, &actor, &["view-contact", "manage-contact"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar(
                "SELECT row_to_json(support_contacts) FROM support_contacts WHERE id = $1 AND created_by = $2",
            )
            .bind(id)
            .bind(actor.company_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(pg)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(contact) = row else {
        return Err(problem_response(&AppError::not_found("contact"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({"contact": contact})))).into_response())
}

fn support_csv_line(line: &str) -> Vec<String> {
    line.split(',')
        .map(|part| part.trim().trim_matches('"').to_string())
        .collect()
}

fn support_import_table(body: &Value) -> (Vec<String>, Vec<Vec<String>>) {
    if let Some(csv) = body
        .get("csv")
        .or_else(|| body.get("data"))
        .and_then(Value::as_str)
    {
        let mut lines = csv.lines().filter(|line| !line.trim().is_empty());
        let headers = lines
            .next()
            .map(support_csv_line)
            .unwrap_or_default();
        let rows = lines.map(support_csv_line).collect();
        return (headers, rows);
    }
    let rows = body
        .get("rows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(first) = rows.first().and_then(Value::as_object) {
        let headers: Vec<String> = first.keys().cloned().collect();
        let data = rows
            .iter()
            .map(|row| {
                headers
                    .iter()
                    .map(|key| {
                        row.get(key)
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .collect();
        return (headers, data);
    }
    let headers: Vec<String> = body
        .get("headers")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let data = rows
        .iter()
        .map(|row| {
            row.as_array()
                .map(|items| {
                    items
                        .iter()
                        .map(|value| value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    (headers, data)
}

fn support_import_lookup<'a>(headers: &'a [String], row: &'a [String], key: &str) -> &'a str {
    headers
        .iter()
        .position(|header| header.trim().eq_ignore_ascii_case(key))
        .and_then(|index| row.get(index))
        .map(String::as_str)
        .unwrap_or("")
        .trim()
}

fn support_html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn support_import_html(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut html = String::from("<table class=\"table table-bordered\"><tr>");
    for header in headers {
        html.push_str(&format!("<th>{}</th>", support_html_escape(header)));
    }
    html.push_str("</tr>");
    for row in rows.iter().take(10) {
        html.push_str("<tr>");
        for cell in row {
            html.push_str(&format!("<td>{}</td>", support_html_escape(cell)));
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    html
}

fn support_import_kind(path: &str) -> Option<(&'static str, &'static [&'static str], &'static str)> {
    if path.starts_with("/api/v1/knowledge-category/") {
        Some(("knowledge-category", &["title"], "manage-knowledge-base"))
    } else if path.starts_with("/api/v1/knowledge/") {
        Some(("knowledge", &["title", "description", "category"], "manage-knowledge-base"))
    } else if path.starts_with("/api/v1/faq/") {
        Some(("faq", &["title", "description"], "manage-faq"))
    } else {
        None
    }
}

async fn support_import_export(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
) -> Result<Response, Response> {
    let path = uri.path().trim_end_matches('/');
    let err_uri = path;
    let Some((kind, columns, permission)) = support_import_kind(path) else {
        return Err(problem_response(&AppError::not_found("import"), Some(err_uri)));
    };
    require_any(&state, &actor, &[permission, "manage-support-tickets"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "kind": kind,
        "columns": columns,
        "samples": columns.iter().map(|c| format!("sample-{c}")).collect::<Vec<_>>(),
        "import_endpoint": format!("/api/v1/{}/import", if kind == "knowledge-category" { "knowledge-category" } else { kind }),
        "data_endpoint": format!("/api/v1/{}/data/import", if kind == "knowledge-category" { "knowledge-category" } else { kind }),
    })))).into_response())
}

async fn support_import_modal(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
) -> Result<Response, Response> {
    support_import_export(State(state), Extension(actor), uri).await
}

async fn support_import_preview(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let path = uri.path().trim_end_matches('/');
    let err_uri = path;
    let Some((kind, _, permission)) = support_import_kind(path) else {
        return Err(problem_response(&AppError::not_found("import"), Some(err_uri)));
    };
    require_any(&state, &actor, &[permission, "manage-support-tickets"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (headers, rows) = support_import_table(&body);
    if headers.is_empty() || rows.is_empty() {
        return Ok(Json(json!(Envelope::ok(json!({
            "status": false,
            "error": "Please select csv file",
            "kind": kind
        })))).into_response());
    }
    Ok(Json(json!(Envelope::ok(json!({
        "status": true,
        "kind": kind,
        "html": support_import_html(&headers, &rows),
        "row_count": rows.len()
    })))).into_response())
}

async fn support_import_data(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let path = uri.path().trim_end_matches('/');
    let err_uri = path;
    let Some((kind, _, permission)) = support_import_kind(path) else {
        return Err(problem_response(&AppError::not_found("import"), Some(err_uri)));
    };
    require_any(&state, &actor, &[permission, "manage-support-tickets"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let (headers, rows) = support_import_table(&body);
    let actor = actor.clone();
    let imported: usize = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut imported = 0usize;
                for row in rows {
                    let title = support_import_lookup(&headers, &row, "title").to_string();
                    if title.is_empty() {
                        continue;
                    }
                    match kind {
                        "knowledge-category" => {
                            sqlx::query(
                                "INSERT INTO knowledge_base_categories (title, creator_id, created_by, created_at, updated_at) \
                                 VALUES ($1, $2, $3, now(), now())",
                            )
                            .bind(&title)
                            .bind(actor.user.id)
                            .bind(actor.company_id)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                            imported += 1;
                        }
                        "knowledge" => {
                            let description = support_import_lookup(&headers, &row, "description").to_string();
                            if description.is_empty() {
                                continue;
                            }
                            let category = support_import_lookup(&headers, &row, "category").to_string();
                            sqlx::query(
                                "INSERT INTO support_ticket_knowledge_bases (category, title, description, creator_id, created_by, created_at, updated_at) \
                                 VALUES ($1, $2, $3, $4, $5, now(), now())",
                            )
                            .bind(&category)
                            .bind(&title)
                            .bind(&description)
                            .bind(actor.user.id)
                            .bind(actor.company_id)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                            imported += 1;
                        }
                        "faq" => {
                            let description = support_import_lookup(&headers, &row, "description").to_string();
                            if description.is_empty() {
                                continue;
                            }
                            sqlx::query(
                                "INSERT INTO support_ticket_faqs (title, description, creator_id, created_by, created_at, updated_at) \
                                 VALUES ($1, $2, $3, $4, now(), now())",
                            )
                            .bind(&title)
                            .bind(&description)
                            .bind(actor.user.id)
                            .bind(actor.company_id)
                            .execute(&mut **tx)
                            .await
                            .map_err(pg)?;
                            imported += 1;
                        }
                        _ => {}
                    }
                }
                Ok(imported)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "imported": imported,
        "message": format!("Imported {imported} items.")
    })))).into_response())
}

async fn support_attachment_destroy(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((ticket_id, attachment_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-tickets-attachment/{tid}/destroy/{id}";
    require_any(&state, &actor, &["delete-support-tickets", "manage-support-tickets"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let updated: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let current: Option<Option<String>> = sqlx::query_scalar(
                    "SELECT attachments FROM tickets WHERE id = $1 AND created_by = $2",
                )
                .bind(ticket_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(raw) = current else {
                    return Ok(None);
                };
                let mut attachments: Vec<Value> = raw
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                    .and_then(|value| match value {
                        Value::Array(items) => Some(items),
                        Value::Object(_) => Some(vec![value]),
                        _ => None,
                    })
                    .unwrap_or_default();
                let before = attachments.len();
                attachments.retain(|item| match item {
                    Value::Object(map) => {
                        let id = map
                            .get("id")
                            .or_else(|| map.get("file_id"))
                            .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
                        id != Some(attachment_id)
                    }
                    Value::Number(n) => n.as_i64() != Some(attachment_id),
                    Value::String(s) => s.parse::<i64>().ok() != Some(attachment_id),
                    _ => true,
                });
                if attachments.len() == before {
                    return Err(AppError::not_found("attachment"));
                }
                let payload = Value::Array(attachments).to_string();
                let row: Value = sqlx::query_scalar(
                    "UPDATE tickets SET attachments = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(tickets)",
                )
                .bind(&payload)
                .bind(ticket_id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(Some(row))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(ticket) = updated else {
        return Err(problem_response(&AppError::not_found("ticket"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({"success": true, "ticket": ticket})))).into_response())
}

async fn support_settings_map_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
) -> Result<std::collections::HashMap<String, String>, AppError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT key, value FROM support_ticket_settings WHERE created_by = $1 ORDER BY key",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(pg)?;
    Ok(rows
        .into_iter()
        .map(|(key, value)| (key, value.unwrap_or_default()))
        .collect())
}

async fn support_setting_upsert_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
    user_id: i64,
    key: &str,
    value: &str,
) -> Result<(), AppError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM support_ticket_settings WHERE key = $1 AND created_by = $2 LIMIT 1",
    )
    .bind(key)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(pg)?;
    if let Some(id) = existing {
        sqlx::query(
            "UPDATE support_ticket_settings SET value = $1, updated_at = now() WHERE id = $2",
        )
        .bind(value)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(pg)?;
    } else {
        sqlx::query(
            "INSERT INTO support_ticket_settings (key, value, creator_id, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(key)
        .bind(value)
        .bind(user_id)
        .bind(company_id)
        .execute(&mut *conn)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

fn support_parsed_json(value: Option<&String>, fallback: Value) -> Value {
    value
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .unwrap_or(fallback)
}

async fn support_section_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
) -> Result<Response, Response> {
    let path = uri.path().trim_end_matches('/').to_string();
    let section = path
        .strip_prefix("/api/v1/support-ticket/")
        .unwrap_or(&path)
        .to_string();
    let err_uri = format!("/api/v1/support-ticket/{section}");
    require_any(
        &state,
        &actor,
        &[
            "manage-support-ticket-settings",
            "manage-support-ticket-brand-settings",
            "manage-support-tickets",
        ],
    )
    .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    let actor = actor.clone();
    let section_key = section.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                match section_key.as_str() {
                    "settings/brand" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "logo_dark": map.get("logo_dark").cloned().unwrap_or_default(),
                                "favicon": map.get("favicon").cloned().unwrap_or_default(),
                                "title_text": map.get("title_text").cloned().unwrap_or_default(),
                                "footer_text": map.get("footer_text").cloned().unwrap_or_default(),
                                "titleText": map.get("title_text").cloned().unwrap_or_default(),
                                "footerText": map.get("footer_text").cloned().unwrap_or_default(),
                            }
                        }))
                    }
                    "seo-settings" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "metaTitle": map.get("meta_title").cloned().unwrap_or_default(),
                                "metaDescription": map.get("meta_description").cloned().unwrap_or_default(),
                                "metaKeywords": map.get("meta_keywords").cloned().unwrap_or_default(),
                                "metaImage": map.get("meta_image").cloned().unwrap_or_default(),
                            }
                        }))
                    }
                    "custom-domain" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "customDomain": map.get("custom_domain").cloned().unwrap_or_default(),
                            "serverIp": "**.**.**.**",
                        }))
                    }
                    "title-sections" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "titleSections": support_parsed_json(map.get("title_sections"), Value::Null)
                        }))
                    }
                    "cta-sections" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "ctaSections": support_parsed_json(map.get("cta_sections"), Value::Null)
                        }))
                    }
                    "support-information" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "supportInformation": support_parsed_json(map.get("support_information"), Value::Null)
                        }))
                    }
                    "contact-information" => {
                        let map = support_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "contactInformation": support_parsed_json(map.get("contact_information"), Value::Null)
                        }))
                    }
                    _ => Err(AppError::not_found("support ticket setting section")),
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn support_section_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let path = uri.path().trim_end_matches('/').to_string();
    let section = path
        .strip_prefix("/api/v1/support-ticket/")
        .unwrap_or(&path)
        .to_string();
    let err_uri = format!("/api/v1/support-ticket/{section}");
    require_any(
        &state,
        &actor,
        &[
            "manage-support-ticket-settings",
            "manage-support-ticket-brand-settings",
            "edit-support-ticket-brand-settings",
            "manage-support-tickets",
        ],
    )
    .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    let actor = actor.clone();
    let section_key = section.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let settings = body
                    .get("settings")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_else(|| body.as_object().cloned().unwrap_or_default());
                let text = |map: &serde_json::Map<String, Value>, key: &str| -> Option<String> {
                    map.get(key).and_then(|v| match v {
                        Value::String(s) => Some(s.clone()),
                        Value::Null => None,
                        other => Some(other.to_string()),
                    })
                };
                match section_key.as_str() {
                    "settings/brand" => {
                        for (input, key) in [
                            ("logo_dark", "logo_dark"),
                            ("favicon", "favicon"),
                            ("title_text", "title_text"),
                            ("titleText", "title_text"),
                            ("footer_text", "footer_text"),
                            ("footerText", "footer_text"),
                        ] {
                            if let Some(value) = text(&settings, input) {
                                support_setting_upsert_in(
                                    tx,
                                    actor.company_id,
                                    actor.user.id,
                                    key,
                                    &value,
                                )
                                .await?;
                            }
                        }
                    }
                    "seo-settings" => {
                        let mut wrote = false;
                        for (input, key) in [
                            ("meta_title", "meta_title"),
                            ("metaTitle", "meta_title"),
                            ("meta_description", "meta_description"),
                            ("metaDescription", "meta_description"),
                            ("meta_keywords", "meta_keywords"),
                            ("metaKeywords", "meta_keywords"),
                            ("meta_image", "meta_image"),
                            ("metaImage", "meta_image"),
                        ] {
                            if let Some(value) = text(&settings, input) {
                                support_setting_upsert_in(
                                    tx,
                                    actor.company_id,
                                    actor.user.id,
                                    key,
                                    &value,
                                )
                                .await?;
                                wrote = true;
                            }
                        }
                        if !wrote {
                            return Err(AppError::validation("settings object is required"));
                        }
                    }
                    "custom-domain" => {
                        let raw = text(&settings, "custom_domain")
                            .or_else(|| text(&settings, "customDomain"))
                            .unwrap_or_default();
                        let normalized = raw
                            .trim()
                            .to_lowercase()
                            .trim_start_matches("https://")
                            .trim_start_matches("http://")
                            .trim_end_matches('/')
                            .to_string();
                        if !normalized.is_empty() {
                            let taken: Option<i64> = sqlx::query_scalar(
                                "SELECT created_by FROM support_ticket_settings WHERE key = 'custom_domain' \
                                 AND value = $1 AND created_by <> $2 LIMIT 1",
                            )
                            .bind(&normalized)
                            .bind(actor.company_id)
                            .fetch_optional(&mut **tx)
                            .await
                            .map_err(pg)?;
                            if taken.is_some() {
                                return Err(AppError::validation(
                                    "This custom domain is already in use.",
                                ));
                            }
                        }
                        support_setting_upsert_in(
                            tx,
                            actor.company_id,
                            actor.user.id,
                            "custom_domain",
                            &normalized,
                        )
                        .await?;
                    }
                    "title-sections" => {
                        let payload = settings
                            .get("title_sections")
                            .cloned()
                            .or_else(|| settings.get("titleSections").cloned())
                            .unwrap_or_else(|| Value::Object(settings.clone()));
                        support_setting_upsert_in(
                            tx,
                            actor.company_id,
                            actor.user.id,
                            "title_sections",
                            &payload.to_string(),
                        )
                        .await?;
                    }
                    "cta-sections" => {
                        let payload = settings
                            .get("cta_sections")
                            .cloned()
                            .or_else(|| settings.get("ctaSections").cloned())
                            .unwrap_or_else(|| Value::Object(settings.clone()));
                        support_setting_upsert_in(
                            tx,
                            actor.company_id,
                            actor.user.id,
                            "cta_sections",
                            &payload.to_string(),
                        )
                        .await?;
                    }
                    "support-information" => {
                        let payload = settings
                            .get("support_information")
                            .cloned()
                            .or_else(|| settings.get("supportInformation").cloned())
                            .unwrap_or_else(|| Value::Object(settings.clone()));
                        support_setting_upsert_in(
                            tx,
                            actor.company_id,
                            actor.user.id,
                            "support_information",
                            &payload.to_string(),
                        )
                        .await?;
                    }
                    "contact-information" => {
                        let payload = settings
                            .get("contact_information")
                            .cloned()
                            .or_else(|| settings.get("contactInformation").cloned())
                            .unwrap_or_else(|| Value::Object(settings.clone()));
                        support_setting_upsert_in(
                            tx,
                            actor.company_id,
                            actor.user.id,
                            "contact_information",
                            &payload.to_string(),
                        )
                        .await?;
                    }
                    _ => return Err(AppError::not_found("support ticket setting section")),
                }
                Ok(json!({"success": true, "message": "Settings updated successfully"}))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "Settings updated successfully"
    })))).into_response())
}

async fn support_categories(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/support-categories";
    require(&state, &actor, "manage-support-tickets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM ticket_categories WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn support_get_user(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/getUser";
    require(&state, &actor, "manage-support-tickets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let user_id = body
        .get("user_id")
        .and_then(Value::as_i64)
        .ok_or_else(|| problem_response(&AppError::validation("user_id is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let user: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT id, name, email FROM users WHERE id = $1 AND (created_by = $2 OR id = $2)) t",
    )
    .bind(user_id)
    .bind(actor.company_id)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    let Some(user) = user else {
        return Err(problem_response(&AppError::not_found("user"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(user))).into_response())
}

async fn support_download_attachment(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/download-attachment";
    require(&state, &actor, "view-support-tickets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let path = body
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if path.is_empty() {
        return Err(problem_response(&AppError::validation("File path required"), Some(err_uri)));
    }
    let file_url = if path.starts_with("http") {
        path
    } else if path.contains("storage/media/") {
        format!("/{}", path.trim_start_matches('/'))
    } else {
        format!("/storage/media/{}", path.trim_start_matches('/'))
    };
    Ok(Json(json!(Envelope::ok(json!({
        "status": true,
        "file_url": file_url,
        "message": "Download ready"
    })))).into_response())
}

async fn support_ticket_grid(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    status: Option<String>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/grid";
    require(&state, &actor, "manage-support-tickets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status_db = match status.as_deref().unwrap_or("") {
        "in-progress" => Some("In Progress"),
        "on-hold" => Some("On Hold"),
        "closed" => Some("Closed"),
        "open" => Some("Open"),
        _ => None,
    }
    .map(str::to_string);
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let sql = if status_db.is_some() {
                    "SELECT row_to_json(t) FROM (\
                     SELECT tk.*, tc.name AS category_name, tc.color \
                     FROM tickets tk LEFT JOIN ticket_categories tc ON tc.id = tk.category \
                     WHERE tk.created_by = $1 AND LOWER(tk.status) = LOWER($2) ORDER BY tk.id DESC) t"
                } else {
                    "SELECT row_to_json(t) FROM (\
                     SELECT tk.*, tc.name AS category_name, tc.color \
                     FROM tickets tk LEFT JOIN ticket_categories tc ON tc.id = tk.category \
                     WHERE tk.created_by = $1 ORDER BY tk.id DESC) t"
                };
                let mut query = sqlx::query_scalar(sql).bind(actor.company_id);
                if let Some(status_db) = status_db {
                    query = query.bind(status_db);
                }
                query.fetch_all(&mut **tx).await.map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn support_ticket_grid_default(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    support_ticket_grid(State(state), Extension(actor), None).await
}

async fn support_ticket_grid_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(status): Path<String>,
) -> Result<Response, Response> {
    support_ticket_grid(State(state), Extension(actor), Some(status)).await
}

async fn support_search_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(status): Path<String>,
) -> Result<Response, Response> {
    support_ticket_grid(State(state), Extension(actor), Some(status)).await
}

async fn support_search_default(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    support_ticket_grid(State(state), Extension(actor), None).await
}

async fn support_custom_fields_noop(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/custom-fields";
    require_any(
        &state,
        &actor,
        &["manage-support-ticket-settings", "manage-support-tickets"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "Settings saved successfully"
    })))).into_response())
}

async fn support_mobile_request_data(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/get-request-data";
    require(&state, &actor, "manage-support-tickets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let categories: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name FROM ticket_categories WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let users: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, email, \"type\" FROM users WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let knowledge_categories: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, title FROM knowledge_base_categories WHERE created_by = $1 ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let staff: Vec<&Value> = users.iter().filter(|u| u["type"] == "staff").collect();
                let clients: Vec<&Value> = users.iter().filter(|u| u["type"] == "client").collect();
                let vendors: Vec<&Value> = users.iter().filter(|u| u["type"] == "vendor").collect();
                Ok(json!({
                    "ticket_categories": categories,
                    "staff": staff,
                    "clients": clients,
                    "vendors": vendors,
                    "knowledges_categories": knowledge_categories,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn support_mobile_tickets(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/tickets";
    require(&state, &actor, "manage-support-tickets")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT tk.*, tc.name AS category_name, tc.color \
                     FROM tickets tk LEFT JOIN ticket_categories tc ON tc.id = tk.category \
                     WHERE tk.created_by = $1 ORDER BY tk.id DESC) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn support_mobile_ticket_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/ticket/store";
    require_any(
        &state,
        &actor,
        &["create-support-tickets", "manage-support-tickets"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let subject = {
        let v = text("subject");
        if v.is_empty() {
            return Err(problem_response(
                &AppError::validation("subject is required"),
                Some(err_uri),
            ));
        }
        v
    };
    let description = text("description");
    let email = text("email");
    let user_id = body.get("user_id").and_then(Value::as_i64);
    let name = text("name");
    let category = body.get("category").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
    let status = {
        let v = text("status");
        if v.is_empty() { "In Progress".to_string() } else { v }
    };
    let account_type = {
        let v = text("account_type");
        if v.is_empty() { "custom".to_string() } else { v }
    };
    let attachments = match body.get("attachments") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) if !v.is_null() => Some(v.to_string()),
        _ => Some("[]".to_string()),
    };
    let ticket_id = body
        .get("ticket_id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            format!("{}", nanos / 1_000_000_000)
        });
    let actor = actor.clone();
    let ticket: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let (resolved_name, resolved_email) = if let Some(user_id) = user_id {
                    let user: Option<(String, String)> = sqlx::query_as(
                        "SELECT name, email FROM users WHERE id = $1 AND created_by = $2",
                    )
                    .bind(user_id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let Some((uname, uemail)) = user else {
                        return Err(AppError::not_found("user"));
                    };
                    (
                        if name.is_empty() { uname } else { name },
                        if email.is_empty() { uemail } else { email },
                    )
                } else {
                    if name.is_empty() {
                        return Err(AppError::validation("name is required"));
                    }
                    (name, email)
                };
                sqlx::query_scalar(
                    "INSERT INTO tickets (ticket_id, name, email, user_id, account_type, category, subject, status, description, attachments, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$11,now(),now()) RETURNING row_to_json(tickets)",
                )
                .bind(&ticket_id)
                .bind(&resolved_name)
                .bind(&resolved_email)
                .bind(user_id)
                .bind(&account_type)
                .bind(category)
                .bind(&subject)
                .bind(&status)
                .bind(&description)
                .bind(&attachments)
                .bind(actor.user.id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "ticket": ticket})))).into_response())
}

async fn support_mobile_ticket_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/ticket/update/{id}";
    require_any(
        &state,
        &actor,
        &["edit-support-tickets", "manage-support-tickets"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let opt_text = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_string);
    let name = opt_text("name");
    let email = opt_text("email");
    let subject = opt_text("subject");
    let description = opt_text("description");
    let status = opt_text("status");
    let account_type = opt_text("account_type");
    let attachments = body.get("attachments").map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    let category = body.get("category").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
    let user_id = body.get("user_id").and_then(Value::as_i64);
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE tickets SET name = COALESCE($1, name), email = COALESCE($2, email), \
                     subject = COALESCE($3, subject), description = COALESCE($4, description), \
                     status = COALESCE($5, status), account_type = COALESCE($6, account_type), \
                     attachments = COALESCE($7, attachments), category = COALESCE($8, category), \
                     user_id = COALESCE($9, user_id), updated_at = now() \
                     WHERE id = $10 AND created_by = $11 RETURNING row_to_json(tickets)",
                )
                .bind(name)
                .bind(email)
                .bind(subject)
                .bind(description)
                .bind(status)
                .bind(account_type)
                .bind(attachments)
                .bind(category)
                .bind(user_id)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("ticket"))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "ticket": row})))).into_response())
}

async fn support_mobile_ticket_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/ticket/delete/{id}";
    require_any(
        &state,
        &actor,
        &["delete-support-tickets", "manage-support-tickets"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "DELETE FROM tickets WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("ticket"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"success": true, "message": "Ticket deleted successfully"})))).into_response())
}

async fn support_mobile_note_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    store_note(State(state), Extension(actor), Path(id), Json(body)).await
}

async fn support_mobile_add_reply(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/ticket/add-reply/{id}";
    require_any(
        &state,
        &actor,
        &["edit-support-tickets", "manage-support-tickets"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let sender = {
        let v = body.get("sender").and_then(Value::as_str).unwrap_or("");
        if v.is_empty() { "customer".to_string() } else { v.to_string() }
    };
    let description = body
        .get("description")
        .and_then(Value::as_str)
        .ok_or_else(|| problem_response(&AppError::validation("description is required"), Some(err_uri)))?
        .to_string();
    let attachments = body.get("attachments").map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let exists: Option<i64> =
                    sqlx::query_scalar("SELECT id FROM tickets WHERE id = $1 AND created_by = $2")
                        .bind(id)
                        .bind(actor.company_id)
                        .fetch_optional(&mut **tx)
                        .await
                        .map_err(pg)?;
                if exists.is_none() {
                    return Ok(None);
                }
                sqlx::query_scalar(
                    "INSERT INTO support_ticket_conversions (ticket_id, sender, description, attachments, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,$5,$6,now(),now()) RETURNING row_to_json(support_ticket_conversions)",
                )
                .bind(id)
                .bind(&sender)
                .bind(&description)
                .bind(&attachments)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("ticket"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({"success": true, "id": row.get("id"), "reply": row})))).into_response())
}

async fn support_mobile_knowledges(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/knowledges";
    require_any(
        &state,
        &actor,
        &["manage-knowledge-base", "create-knowledge-base", "edit-knowledge-base", "manage-support-tickets"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_knowledge_bases WHERE created_by = $1 ORDER BY id DESC) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn support_mobile_knowledge_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/knowledge/store";
    require_any(
        &state,
        &actor,
        &["create-knowledge-base", "manage-knowledge-base"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let category = body.get("category").map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    let title = body.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let description = body.get("description").and_then(Value::as_str).unwrap_or("").to_string();
    if title.is_empty() {
        return Err(problem_response(&AppError::validation("title is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "INSERT INTO support_ticket_knowledge_bases (category, title, description, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,$5,now(),now()) RETURNING row_to_json(support_ticket_knowledge_bases)",
                )
                .bind(category)
                .bind(&title)
                .bind(&description)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "knowledge": row})))).into_response())
}

async fn support_mobile_knowledge_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/knowledge/update/{id}";
    require_any(
        &state,
        &actor,
        &["edit-knowledge-base", "manage-knowledge-base"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let category = body.get("category").map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    let title = body.get("title").and_then(Value::as_str).map(str::to_string);
    let description = body.get("description").and_then(Value::as_str).map(str::to_string);
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "UPDATE support_ticket_knowledge_bases SET category = COALESCE($1, category), \
                     title = COALESCE($2, title), description = COALESCE($3, description), updated_at = now() \
                     WHERE id = $4 AND created_by = $5 RETURNING row_to_json(support_ticket_knowledge_bases)",
                )
                .bind(category)
                .bind(title)
                .bind(description)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("knowledge base"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({"success": true, "knowledge": row})))).into_response())
}

async fn support_mobile_knowledge_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/knowledge/delete/{id}";
    require_any(
        &state,
        &actor,
        &["delete-knowledge-base", "manage-knowledge-base"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "DELETE FROM support_ticket_knowledge_bases WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("knowledge base"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"success": true})))).into_response())
}

async fn support_mobile_faqs(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/faqs";
    require_any(&state, &actor, &["manage-faq", "create-faq", "edit-faq", "manage-support-tickets"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM support_ticket_faqs WHERE created_by = $1 ORDER BY id DESC) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn support_mobile_faq_store(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/faqs/store";
    require_any(&state, &actor, &["create-faq", "manage-faq"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let title = body.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let description = body.get("description").and_then(Value::as_str).unwrap_or("").to_string();
    if title.is_empty() {
        return Err(problem_response(&AppError::validation("title is required"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "INSERT INTO support_ticket_faqs (title, description, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,now(),now()) RETURNING row_to_json(support_ticket_faqs)",
                )
                .bind(&title)
                .bind(&description)
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"success": true, "faq": row})))).into_response())
}

async fn support_mobile_faq_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/faq/update/{id}";
    require_any(&state, &actor, &["edit-faq", "manage-faq"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let title = body.get("title").and_then(Value::as_str).map(str::to_string);
    let description = body.get("description").and_then(Value::as_str).map(str::to_string);
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "UPDATE support_ticket_faqs SET title = COALESCE($1, title), \
                     description = COALESCE($2, description), updated_at = now() \
                     WHERE id = $3 AND created_by = $4 RETURNING row_to_json(support_ticket_faqs)",
                )
                .bind(title)
                .bind(description)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("faq"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({"success": true, "faq": row})))).into_response())
}

async fn support_mobile_faq_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/support-ticket/faq/delete/{id}";
    require_any(&state, &actor, &["delete-faq", "manage-faq"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "DELETE FROM support_ticket_faqs WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("faq"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"success": true})))).into_response())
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
        .route("/api/v1/support-ticket/{ticket_id}/reply/{conversion_id}/edit", get(support_reply_edit))
        .route("/api/v1/support-ticket/settings/store", post(update_settings))
        .route("/api/v1/support-ticket/setting/store", post(update_settings))
        .route("/api/v1/support-tickets-attachment/{tid}/destroy/{id}", delete(support_attachment_destroy))
        .route("/api/v1/knowledge/import/export", get(support_import_export))
        .route("/api/v1/knowledge/import/modal", get(support_import_modal))
        .route("/api/v1/knowledge/import", post(support_import_preview))
        .route("/api/v1/knowledge/data/import", post(support_import_data))
        .route("/api/v1/faq/import/export", get(support_import_export))
        .route("/api/v1/faq/import/modal", get(support_import_modal))
        .route("/api/v1/faq/import", post(support_import_preview))
        .route("/api/v1/faq/data/import", post(support_import_data))
        .route("/api/v1/knowledge-category/import", get(support_import_export).post(support_import_preview))
        .route("/api/v1/knowledge-category/data/import", post(support_import_data))
        .route("/api/v1/dashboard/support-ticket/client", get(dashboard))
        .route("/api/v1/dashboard/support-ticket/vendor", get(dashboard))
        .route("/api/v1/dashboard/support-ticket/staff", get(dashboard))
        .route("/api/v1/support-ticket/support-categories", get(support_categories))
        .route("/api/v1/support-ticket-contact/{id}/show", get(support_contact_show))
        .route("/api/v1/support-ticket/settings/brand", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/seo-settings", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/custom-domain", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/title-sections", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/cta-sections", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/support-information", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/contact-information", get(support_section_get).post(support_section_update))
        .route("/api/v1/support-ticket/getUser", post(support_get_user))
        .route("/api/v1/support-ticket/download-attachment", post(support_download_attachment))
        .route("/api/v1/support-ticket/grid", get(support_ticket_grid_default))
        .route("/api/v1/support-ticket/grid/{status}", get(support_ticket_grid_status))
        .route("/api/v1/support-tickets/list/search", get(support_search_default))
        .route("/api/v1/support-tickets/list/search/{status}", get(support_search_status))
        .route("/api/v1/custom-fields", post(support_custom_fields_noop))
        .route("/api/v1/support-ticket/home", get(dashboard))
        .route("/api/v1/support-ticket/get-request-data", get(support_mobile_request_data))
        .route("/api/v1/support-ticket/tickets", get(support_mobile_tickets))
        .route("/api/v1/support-ticket/ticket/store", post(support_mobile_ticket_store))
        .route("/api/v1/support-ticket/ticket/update/{id}", post(support_mobile_ticket_update))
        .route("/api/v1/support-ticket/ticket/delete/{id}", post(support_mobile_ticket_delete))
        .route("/api/v1/support-ticket/ticket/note/store/{id}", post(support_mobile_note_store))
        .route("/api/v1/support-ticket/ticket/add-reply/{id}", post(support_mobile_add_reply))
        .route("/api/v1/support-ticket/knowledges", get(support_mobile_knowledges))
        .route("/api/v1/support-ticket/knowledge/store", post(support_mobile_knowledge_store))
        .route("/api/v1/support-ticket/knowledge/update/{id}", post(support_mobile_knowledge_update))
        .route("/api/v1/support-ticket/knowledge/delete/{id}", post(support_mobile_knowledge_delete))
        .route("/api/v1/support-ticket/faqs", get(support_mobile_faqs))
        .route("/api/v1/support-ticket/faqs/store", post(support_mobile_faq_store))
        .route("/api/v1/support-ticket/faq/update/{id}", post(support_mobile_faq_update))
        .route("/api/v1/support-ticket/faq/delete/{id}", post(support_mobile_faq_delete))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    let public = Router::new()
        .route("/api/v1/support-ticket/portal/{slug}", get(portal_index))
        .route("/api/v1/support-ticket/portal/{slug}/create", get(portal_create_form))
        .route("/api/v1/support-ticket/portal/{slug}/store", post(portal_ticket_create))
        .route("/api/v1/support-ticket/portal/{slug}/search", get(portal_search_form).post(portal_search))
        .route("/api/v1/support-ticket/portal/{slug}/tickets/{ticket_id}", get(portal_ticket_by_external))
        .route("/api/v1/support-ticket/portal/{slug}/tickets/{id}/reply", post(portal_ticket_reply))
        .route("/api/v1/support-ticket/portal/{slug}/tickets/{id}/send-conversion", post(portal_ticket_reply))
        .route("/api/v1/support-ticket/portal/{slug}/tickets/{id}/send-email", post(portal_ticket_reply))
        .route("/api/v1/support-ticket/portal/{slug}/tickets/{id}/reply-email", post(portal_ticket_reply))
        .route("/api/v1/support-ticket/portal/{slug}/knowledge", get(portal_knowledge))
        .route("/api/v1/support-ticket/portal/{slug}/knowledge/{id}", get(portal_knowledge_article))
        .route("/api/v1/support-ticket/portal/{slug}/faq", get(portal_faq))
        .route("/api/v1/support-ticket/portal/{slug}/contact", get(portal_contact_info).post(portal_contact_store))
        .route("/api/v1/support-ticket/portal/{slug}/privacy-policy", get(portal_privacy_policy))
        .route("/api/v1/support-ticket/portal/{slug}/terms-conditions", get(portal_terms_conditions))
        .route("/api/v1/support-ticket/portal/{slug}/support-page/{pageslug}", get(portal_contact_page));
    protected.with_state(state.clone()).merge(public.with_state(state))
}

async fn portal_privacy_policy(State(state): State<ErpState>, Path(slug): Path<String>) -> Result<Response, Response> {
    portal_contact_page(State(state), Path((slug, "privacy-policy".to_string()))).await
}

async fn portal_terms_conditions(State(state): State<ErpState>, Path(slug): Path<String>) -> Result<Response, Response> {
    portal_contact_page(State(state), Path((slug, "terms-conditions".to_string()))).await
}
