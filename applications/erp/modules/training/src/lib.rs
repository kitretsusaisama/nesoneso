#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::patch;
use axum::{Json, Router};
use eghil_framework::AppError;
use eghil_http::Envelope;
use serde_json::{json, Value};

use erp_core_platform::auth::AuthenticatedActor;
use erp_core_platform::auth_http::require_auth;
use erp_core_platform::crud::{emit, pg, require, routes as crud_routes, CrudSpec, Field, FieldKind};
use erp_core_platform::error::problem_response;
use erp_core_platform::state::ErpState;

use FieldKind::*;

const fn f(name: &'static str, kind: FieldKind) -> Field {
    Field { name, kind }
}

static TRAINING_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/training/training-types",
    table: "training_types",
    permission_base: "training-types",
    resource_type: "training.type",
    fields: &[
        f("branch_id", OptInt),
        f("department_id", OptInt),
        f("name", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
    ],
    filterable: &["branch_id", "department_id"],
    sortable: &["name", "created_at", "id"],
    searchable: &["name", "description"],
    default_sort: "created_at",
    auto_code: None,
};

static TRAINERS: CrudSpec = CrudSpec {
    path: "/api/v1/training/trainers",
    table: "trainers",
    permission_base: "trainers",
    resource_type: "training.trainer",
    fields: &[
        f("branch_id", OptInt),
        f("department_id", OptInt),
        f("name", Text { max: 255 }),
        f("email", OptEmail),
        f("contact", Text { max: 255 }),
        f("qualification", OptText { max: 100000 }),
        f("expertise", OptText { max: 100000 }),
        f("experience", OptText { max: 255 }),
    ],
    filterable: &["branch_id", "department_id"],
    sortable: &["name", "email", "created_at", "id"],
    searchable: &["name", "email", "contact"],
    default_sort: "created_at",
    auto_code: None,
};

static TRAININGS: CrudSpec = CrudSpec {
    path: "/api/v1/training/trainings",
    table: "trainings",
    permission_base: "trainings",
    resource_type: "training.training",
    fields: &[
        f("branch_id", OptInt),
        f("department_id", OptInt),
        f("training_type_id", OptInt),
        f("trainer_id", OptInt),
        f("title", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("start_date", Date),
        f("end_date", Date),
        f("location", OptText { max: 255 }),
        f("cost", OptFloat),
        f("max_participants", OptInt),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["branch_id", "department_id", "training_type_id", "trainer_id", "status"],
    sortable: &["title", "start_date", "end_date", "created_at", "id"],
    searchable: &["title", "description", "location"],
    default_sort: "created_at",
    auto_code: None,
};

static TASKS: CrudSpec = CrudSpec {
    path: "/api/v1/training/tasks",
    table: "training_tasks",
    permission_base: "training-tasks",
    resource_type: "training.task",
    fields: &[
        f("training_id", Int),
        f("title", Text { max: 255 }),
        f("description", OptText { max: 100000 }),
        f("assigned_to", OptInt),
        f("due_date", OptDate),
        f("status", OptText { max: 20 }),
    ],
    filterable: &["training_id", "assigned_to", "status"],
    sortable: &["title", "due_date", "created_at", "id"],
    searchable: &["title", "description"],
    default_sort: "created_at",
    auto_code: None,
};

static FEEDBACKS: CrudSpec = CrudSpec {
    path: "/api/v1/training/feedbacks",
    table: "training_feedback",
    permission_base: "training-feedbacks",
    resource_type: "training.feedback",
    fields: &[
        f("training_task_id", Int),
        f("user_id", OptInt),
        f("rating", Int),
        f("comments", OptText { max: 100000 }),
    ],
    filterable: &["training_task_id", "user_id", "rating"],
    sortable: &["rating", "created_at", "id"],
    searchable: &["comments"],
    default_sort: "created_at",
    auto_code: None,
};


async fn complete_task(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((training_id, task_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/training/tasks";
    require(&state, &actor, "edit-training-tasks")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE training_tasks SET status = 'completed', updated_at = now() \
                     WHERE id = $1 AND training_id = $2 AND created_by = $3 RETURNING row_to_json(training_tasks)",
                )
                .bind(task_id)
                .bind(training_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(row) = row else {
                    return Err(AppError::not_found("training task"));
                };
                emit(tx, &actor, "training.task.completed", "training.task", &task_id.to_string(), &json!({"training_id": training_id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&TRAINING_TYPES))
        .merge(crud_routes(&TRAINERS))
        .merge(crud_routes(&TRAININGS))
        .merge(crud_routes(&TASKS))
        .merge(crud_routes(&FEEDBACKS))
        .route("/api/v1/training/trainings/{training_id}/tasks/{task_id}/complete", patch(complete_task))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
