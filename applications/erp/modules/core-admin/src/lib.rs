#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::Router;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{routes as crud_routes, AutoCode, CrudSpec, Field, FieldKind};
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static PLANS: CrudSpec = CrudSpec {
    path: "/api/v1/plans",
    table: "plans",
    permission_base: "plans",
    resource_type: "core.plan",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("free_plan", OptBool),
        f("modules", OptJson),
        f("name", Text { max: 100000 }),
        f("number_of_users", OptInt),
        f("package_price_monthly", OptFloat),
        f("package_price_yearly", OptFloat),
        f("status", OptBool),
        f("storage_limit", OptInt),
        f("trial", OptBool),
        f("trial_days", OptInt),
    ],
    filterable: &["free_plan", "number_of_users", "package_price_monthly", "package_price_yearly", "status", "storage_limit", "trial", "trial_days"],
    sortable: &["free_plan", "name", "number_of_users", "package_price_monthly", "package_price_yearly", "status", "storage_limit", "trial", "trial_days", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static COUPONS: CrudSpec = CrudSpec {
    path: "/api/v1/coupons",
    table: "coupons",
    permission_base: "coupons",
    resource_type: "core.coupon",
    fields: &[
        f("code", Text { max: 100000 }),
        f("description", OptText { max: 100000 }),
        f("discount", Float),
        f("excluded_module", OptJson),
        f("expiry_date", OptTimestamp),
        f("included_module", OptJson),
        f("limit", OptInt),
        f("limit_per_user", OptInt),
        f("maximum_spend", OptFloat),
        f("minimum_spend", OptFloat),
        f("name", Text { max: 100000 }),
        f("status", OptBool),
        f("type", Text { max: 100000 }),
    ],
    filterable: &["discount", "limit", "limit_per_user", "maximum_spend", "minimum_spend", "status", "type"],
    sortable: &["code", "discount", "expiry_date", "limit", "limit_per_user", "maximum_spend", "minimum_spend", "name", "status", "type", "created_at", "id"],
    searchable: &["code", "description", "name", "type"],
    default_sort: "created_at",
    auto_code: None,
};

static HELPDESK_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/helpdesk-categories",
    table: "helpdesk_categories",
    permission_base: "helpdesk-categories",
    resource_type: "core.helpdesk_category",
    fields: &[
        f("color", OptText { max: 100000 }),
        f("description", OptText { max: 100000 }),
        f("is_active", OptBool),
        f("name", Text { max: 100000 }),
    ],
    filterable: &["is_active"],
    sortable: &["color", "is_active", "name", "created_at", "id"],
    searchable: &["color", "description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static HELPDESK_TICKETS: CrudSpec = CrudSpec {
    path: "/api/v1/helpdesk-tickets",
    table: "helpdesk_tickets",
    permission_base: "helpdesk-tickets",
    resource_type: "core.helpdesk_ticket",
    fields: &[
        f("category_id", OptInt),
        f("description", Text { max: 100000 }),
        f("priority", OptText { max: 100000 }),
        f("resolved_at", OptTimestamp),
        f("status", OptText { max: 100000 }),
        f("ticket_id", Text { max: 100000 }),
        f("title", Text { max: 100000 }),
    ],
    filterable: &["category_id", "priority", "status"],
    sortable: &["category_id", "priority", "resolved_at", "status", "ticket_id", "title", "created_at", "id"],
    searchable: &["description", "priority", "status", "ticket_id", "title"],
    default_sort: "created_at",
    auto_code: Some(AutoCode { column: "ticket_id", prefix: "HD-", width: 5 }),
};

static HELPDESK_REPLIES: CrudSpec = CrudSpec {
    path: "/api/v1/helpdesk-replies",
    table: "helpdesk_replies",
    permission_base: "helpdesk-replies",
    resource_type: "core.helpdesk_reply",
    fields: &[
        f("attachments", OptJson),
        f("is_internal", OptBool),
        f("message", Text { max: 100000 }),
        f("ticket_id", Int),
    ],
    filterable: &["is_internal", "ticket_id"],
    sortable: &["is_internal", "ticket_id", "created_at", "id"],
    searchable: &["message"],
    default_sort: "created_at",
    auto_code: None,
};

static EMAIL_TEMPLATES: CrudSpec = CrudSpec {
    path: "/api/v1/email-templates",
    table: "email_templates",
    permission_base: "email-templates",
    resource_type: "core.email_template",
    fields: &[
        f("from", OptText { max: 100000 }),
        f("module_name", OptText { max: 100000 }),
        f("name", OptText { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["from", "module_name", "name", "created_at", "id"],
    searchable: &["from", "module_name", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static MEDIA_DIRECTORIES: CrudSpec = CrudSpec {
    path: "/api/v1/media/directories",
    table: "media_directories",
    permission_base: "media-directories",
    resource_type: "core.media_directory",
    fields: &[
        f("name", Text { max: 100000 }),
        f("parent_id", OptInt),
        f("slug", Text { max: 100000 }),
    ],
    filterable: &["parent_id"],
    sortable: &["name", "parent_id", "slug", "created_at", "id"],
    searchable: &["name", "slug"],
    default_sort: "created_at",
    auto_code: None,
};

pub mod helpers;
pub mod users;
pub mod settings;
pub mod billing_core;
pub mod content;

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&PLANS))
        .merge(crud_routes(&COUPONS))
        .merge(crud_routes(&HELPDESK_CATEGORIES))
        .merge(crud_routes(&HELPDESK_TICKETS))
        .merge(crud_routes(&HELPDESK_REPLIES))
        .merge(crud_routes(&EMAIL_TEMPLATES))
        .merge(crud_routes(&MEDIA_DIRECTORIES))
        .merge(users::routes())
        .merge(settings::routes())
        .merge(billing_core::routes())
        .merge(content::routes())
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    let public = content::public_routes();
    protected.with_state(state.clone()).merge(public.with_state(state))
}
