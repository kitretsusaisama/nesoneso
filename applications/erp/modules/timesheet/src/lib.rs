#![allow(clippy::result_large_err)]

use axum::Router;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static TIMESHEETS: CrudSpec = CrudSpec {
    path: "/api/v1/timesheet",
    table: "timesheets",
    permission_base: "timesheet",
    resource_type: "timesheet.entry",
    fields: &[
        f("user_id", Int),
        f("date", Date),
        f("hours", Int),
        f("minutes", Int),
        f("type", Text { max: 20 }),
        f("project_id", OptInt),
        f("task_id", OptInt),
        f("notes", OptText { max: 100000 }),
    ],
    filterable: &["user_id", "type", "project_id", "task_id", "date"],
    sortable: &["date", "hours", "created_at", "id"],
    searchable: &["type", "notes"],
    default_sort: "date",
    auto_code: None,
};

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&TIMESHEETS))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
