#![allow(clippy::result_large_err)]
#![allow(clippy::too_many_arguments)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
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

static JOB_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/job-types",
    table: "job_types",
    permission_base: "job-types",
    resource_type: "recruitment.job_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("is_active", OptBool),
        f("name", Text { max: 100000 }),
    ],
    filterable: &["is_active"],
    sortable: &["is_active", "name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static CANDIDATE_SOURCES: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/candidate-sources",
    table: "candidate_sources",
    permission_base: "candidate-sources",
    resource_type: "recruitment.candidate_source",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("is_active", OptBool),
        f("name", Text { max: 100000 }),
    ],
    filterable: &["is_active"],
    sortable: &["is_active", "name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static INTERVIEW_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/interview-types",
    table: "interview_types",
    permission_base: "interview-types",
    resource_type: "recruitment.interview_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("is_active", OptBool),
        f("name", Text { max: 100000 }),
    ],
    filterable: &["is_active"],
    sortable: &["is_active", "name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static OFFER_LETTERS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/offer-letters",
    table: "offer_letters",
    permission_base: "offers",
    resource_type: "recruitment.offer_letter",
    fields: &[
        f("content", Text { max: 100000 }),
        f("lang", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["lang", "created_at", "id"],
    searchable: &["content", "lang"],
    default_sort: "created_at",
    auto_code: None,
};

static JOB_LOCATIONS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/job-locations",
    table: "job_locations",
    permission_base: "job-locations",
    resource_type: "recruitment.job_location",
    fields: &[
        f("address", OptText { max: 100000 }),
        f("city", OptText { max: 100000 }),
        f("country", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
        f("postal_code", OptText { max: 100000 }),
        f("remote_work", OptBool),
        f("state", OptText { max: 100000 }),
        f("status", OptBool),
    ],
    filterable: &["remote_work", "status"],
    sortable: &["city", "country", "name", "postal_code", "remote_work", "state", "status", "created_at", "id"],
    searchable: &["address", "city", "country", "name", "postal_code", "state"],
    default_sort: "created_at",
    auto_code: None,
};

static CUSTOM_QUESTIONS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/custom-questions",
    table: "custom_questions",
    permission_base: "custom-questions",
    resource_type: "recruitment.custom_question",
    fields: &[
        f("is_active", OptBool),
        f("is_required", OptBool),
        f("options", OptText { max: 100000 }),
        f("question", Text { max: 100000 }),
        f("sort_order", OptInt),
        f("type", OptText { max: 100000 }),
    ],
    filterable: &["is_active", "is_required", "sort_order", "type"],
    sortable: &["is_active", "is_required", "question", "sort_order", "type", "created_at", "id"],
    searchable: &["options", "question", "type"],
    default_sort: "created_at",
    auto_code: None,
};

static JOB_POSTINGS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/job-postings",
    table: "job_postings",
    permission_base: "job-postings",
    resource_type: "recruitment.job_posting",
    fields: &[
        f("applicant", OptJson),
        f("application_deadline", OptText { max: 100000 }),
        f("application_url", OptText { max: 100000 }),
        f("benefits", OptText { max: 100000 }),
        f("branch_id", OptInt),
        f("code", Text { max: 100000 }),
        f("custom_questions", OptJson),
        f("description", OptText { max: 100000 }),
        f("is_featured", OptBool),
        f("is_published", OptBool),
        f("job_application", OptText { max: 100000 }),
        f("job_type_id", OptInt),
        f("location_id", OptInt),
        f("max_experience", OptFloat),
        f("max_salary", OptFloat),
        f("min_experience", OptFloat),
        f("min_salary", OptFloat),
        f("position", OptInt),
        f("posting_code", Text { max: 100000 }),
        f("priority", OptText { max: 100000 }),
        f("publish_date", OptText { max: 100000 }),
        f("requirements", OptText { max: 100000 }),
        f("show_terms_condition", OptBool),
        f("skills", OptText { max: 100000 }),
        f("status", OptText { max: 100000 }),
        f("terms_condition", OptText { max: 100000 }),
        f("title", Text { max: 100000 }),
        f("visibility", OptJson),
    ],
    filterable: &["branch_id", "is_featured", "is_published", "job_type_id", "location_id", "max_experience", "max_salary", "min_experience", "min_salary", "position", "priority", "show_terms_condition", "status"],
    sortable: &["application_deadline", "application_url", "branch_id", "code", "is_featured", "is_published", "job_application", "job_type_id", "location_id", "max_experience", "max_salary", "min_experience", "min_salary", "position", "posting_code", "priority", "publish_date", "show_terms_condition", "status", "title", "created_at", "id"],
    searchable: &["application_deadline", "application_url", "benefits", "code", "description", "job_application", "posting_code", "priority", "publish_date", "requirements", "skills", "status", "terms_condition", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static CANDIDATES: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/candidates",
    table: "candidates",
    permission_base: "candidates",
    resource_type: "recruitment.candidate",
    fields: &[
        f("address", OptText { max: 100000 }),
        f("application_date", OptDate),
        f("city", OptText { max: 100000 }),
        f("country", OptText { max: 100000 }),
        f("cover_letter_path", OptText { max: 100000 }),
        f("current_company", OptText { max: 100000 }),
        f("current_position", OptText { max: 100000 }),
        f("current_salary", OptFloat),
        f("custom_question", OptText { max: 100000 }),
        f("dob", OptDate),
        f("education", OptText { max: 100000 }),
        f("email", Text { max: 100000 }),
        f("expected_salary", OptFloat),
        f("experience_years", OptFloat),
        f("first_name", Text { max: 100000 }),
        f("gender", OptText { max: 100000 }),
        f("job_id", OptInt),
        f("last_name", Text { max: 100000 }),
        f("linkedin_url", OptText { max: 100000 }),
        f("notice_period", OptText { max: 100000 }),
        f("phone", OptText { max: 100000 }),
        f("portfolio_url", OptText { max: 100000 }),
        f("profile_path", OptText { max: 100000 }),
        f("resume_path", OptText { max: 100000 }),
        f("skills", OptText { max: 100000 }),
        f("source_id", OptInt),
        f("state", OptText { max: 100000 }),
        f("status", OptText { max: 100000 }),
        f("tracking_id", OptText { max: 100000 }),
        f("user_id", OptInt),
        f("zip_code", OptText { max: 100000 }),
    ],
    filterable: &["application_date", "current_salary", "dob", "expected_salary", "experience_years", "job_id", "source_id", "status", "user_id"],
    sortable: &["address", "application_date", "city", "country", "cover_letter_path", "current_company", "current_position", "current_salary", "dob", "email", "expected_salary", "experience_years", "first_name", "gender", "job_id", "last_name", "linkedin_url", "notice_period", "phone", "portfolio_url", "profile_path", "resume_path", "source_id", "state", "status", "tracking_id", "user_id", "zip_code", "created_at", "id"],
    searchable: &["address", "city", "country", "cover_letter_path", "current_company", "current_position", "custom_question", "education", "email", "first_name", "gender", "last_name", "linkedin_url", "notice_period", "phone", "portfolio_url", "profile_path", "resume_path", "skills", "state", "status", "tracking_id", "zip_code"],
    default_sort: "created_at",
    auto_code: None,
};

static INTERVIEW_ROUNDS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/interview-rounds",
    table: "interview_rounds",
    permission_base: "interview-rounds",
    resource_type: "recruitment.interview_round",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("job_id", OptInt),
        f("name", Text { max: 100000 }),
        f("sequence_number", OptInt),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["job_id", "sequence_number", "status"],
    sortable: &["job_id", "name", "sequence_number", "status", "created_at", "id"],
    searchable: &["description", "name", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static INTERVIEWS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/interviews",
    table: "interviews",
    permission_base: "interviews",
    resource_type: "recruitment.interview",
    fields: &[
        f("candidate_id", OptInt),
        f("duration", OptInt),
        f("feedback_submitted", OptBool),
        f("interview_type_id", OptInt),
        f("interviewer_ids", OptJson),
        f("job_id", OptInt),
        f("location", OptText { max: 100000 }),
        f("meeting_link", OptText { max: 100000 }),
        f("round_id", OptInt),
        f("scheduled_date", Text { max: 100000 }),
        f("scheduled_time", Text { max: 100000 }),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["candidate_id", "duration", "feedback_submitted", "interview_type_id", "job_id", "round_id", "status"],
    sortable: &["candidate_id", "duration", "feedback_submitted", "interview_type_id", "job_id", "location", "meeting_link", "round_id", "scheduled_date", "scheduled_time", "status", "created_at", "id"],
    searchable: &["location", "meeting_link", "scheduled_date", "scheduled_time", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static INTERVIEW_FEEDBACKS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/interview-feedbacks",
    table: "interview_feedbacks",
    permission_base: "interview-feedbacks",
    resource_type: "recruitment.interview_feedback",
    fields: &[
        f("comments", OptText { max: 100000 }),
        f("communication_rating", OptInt),
        f("cultural_fit_rating", OptInt),
        f("interview_id", OptInt),
        f("interviewer_id", OptInt),
        f("interviewer_ids", OptJson),
        f("overall_rating", OptInt),
        f("recommendation", OptText { max: 100000 }),
        f("strengths", OptText { max: 100000 }),
        f("technical_rating", OptInt),
        f("weaknesses", OptText { max: 100000 }),
    ],
    filterable: &["communication_rating", "cultural_fit_rating", "interview_id", "interviewer_id", "overall_rating", "technical_rating"],
    sortable: &["communication_rating", "cultural_fit_rating", "interview_id", "interviewer_id", "overall_rating", "recommendation", "technical_rating", "created_at", "id"],
    searchable: &["comments", "recommendation", "strengths", "weaknesses"],
    default_sort: "created_at",
    auto_code: None,
};

static CANDIDATE_ASSESSMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/candidate-assessments",
    table: "candidate_assessments",
    permission_base: "candidate-assessments",
    resource_type: "recruitment.candidate_assessment",
    fields: &[
        f("assessment_date", Text { max: 100000 }),
        f("assessment_name", Text { max: 100000 }),
        f("candidate_id", OptInt),
        f("comments", OptText { max: 100000 }),
        f("conducted_by", OptInt),
        f("max_score", OptInt),
        f("pass_fail_status", OptText { max: 100000 }),
        f("score", OptInt),
    ],
    filterable: &["candidate_id", "conducted_by", "max_score", "score"],
    sortable: &["assessment_date", "assessment_name", "candidate_id", "conducted_by", "max_score", "pass_fail_status", "score", "created_at", "id"],
    searchable: &["assessment_date", "assessment_name", "comments", "pass_fail_status"],
    default_sort: "created_at",
    auto_code: None,
};

static OFFERS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/offers",
    table: "offers",
    permission_base: "offers",
    resource_type: "recruitment.offer",
    fields: &[
        f("approval_status", OptText { max: 100000 }),
        f("approved_by", OptInt),
        f("benefits", OptText { max: 100000 }),
        f("bonus", OptFloat),
        f("candidate_id", Int),
        f("converted_to_employee", OptBool),
        f("decline_reason", OptText { max: 100000 }),
        f("department_id", OptInt),
        f("employee_id", OptInt),
        f("equity", OptText { max: 100000 }),
        f("expiration_date", Date),
        f("job_id", OptInt),
        f("offer_date", Date),
        f("offer_letter_path", OptText { max: 100000 }),
        f("position", Text { max: 100000 }),
        f("response_date", OptDate),
        f("salary", Float),
        f("start_date", Date),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["approval_status", "approved_by", "bonus", "candidate_id", "converted_to_employee", "department_id", "employee_id", "expiration_date", "job_id", "offer_date", "response_date", "salary", "start_date", "status"],
    sortable: &["approval_status", "approved_by", "bonus", "candidate_id", "converted_to_employee", "department_id", "employee_id", "equity", "expiration_date", "job_id", "offer_date", "offer_letter_path", "position", "response_date", "salary", "start_date", "status", "created_at", "id"],
    searchable: &["approval_status", "benefits", "decline_reason", "equity", "offer_letter_path", "position", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static ONBOARDING_CHECKLISTS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/onboarding-checklists",
    table: "onboarding_checklists",
    permission_base: "onboarding-checklists",
    resource_type: "recruitment.onboarding_checklist",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("is_default", OptBool),
        f("name", Text { max: 100000 }),
        f("status", OptBool),
    ],
    filterable: &["is_default", "status"],
    sortable: &["is_default", "name", "status", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static CHECKLIST_ITEMS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/checklist-items",
    table: "checklist_items",
    permission_base: "checklist-items",
    resource_type: "recruitment.checklist_item",
    fields: &[
        f("assigned_to_role", OptText { max: 100000 }),
        f("category", OptText { max: 100000 }),
        f("checklist_id", Int),
        f("description", OptText { max: 100000 }),
        f("due_day", OptInt),
        f("is_required", OptBool),
        f("status", OptBool),
        f("task_name", Text { max: 100000 }),
    ],
    filterable: &["checklist_id", "due_day", "is_required", "status"],
    sortable: &["assigned_to_role", "category", "checklist_id", "due_day", "is_required", "status", "task_name", "created_at", "id"],
    searchable: &["assigned_to_role", "category", "description", "task_name"],
    default_sort: "created_at",
    auto_code: None,
};

static CANDIDATE_ONBOARDINGS: CrudSpec = CrudSpec {
    path: "/api/v1/recruitment/candidate-onboardings",
    table: "candidate_onboardings",
    permission_base: "candidate-onboardings",
    resource_type: "recruitment.candidate_onboarding",
    fields: &[
        f("buddy_employee_id", OptInt),
        f("candidate_id", Int),
        f("checklist_id", Int),
        f("start_date", Date),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["buddy_employee_id", "candidate_id", "checklist_id", "start_date", "status"],
    sortable: &["buddy_employee_id", "candidate_id", "checklist_id", "start_date", "status", "created_at", "id"],
    searchable: &["status"],
    default_sort: "created_at",
    auto_code: None,
};

async fn dashboard(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/dashboard/recruitment";
    require_any(&state, &actor, &["manage-recruitment-dashboard", "manage-job-postings"]).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let jobs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM job_postings WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let published: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM job_postings WHERE created_by = $1 AND is_published = true").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let candidates: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM candidates WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let interviews: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM interviews WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let offers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM offers WHERE created_by = $1").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            let hired: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM offers WHERE created_by = $1 AND converted_to_employee = true").bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            Ok(json!({"job_postings": jobs, "published_jobs": published, "candidates": candidates, "interviews": interviews, "offers": offers, "hired": hired}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn settings_get(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/settings";
    require(&state, &actor, "manage-recruitment-brand-settings").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT key, value FROM recruitment_settings WHERE created_by = $1 ORDER BY key) t")
                .bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn settings_update(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/settings";
    require(&state, &actor, "manage-recruitment-brand-settings").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let settings = body.get("settings").and_then(Value::as_object).cloned().ok_or_else(|| problem_response(&AppError::validation("settings object is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let rows = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            for (key, value) in settings {
                let text = match value { Value::String(s) => s, other => other.to_string() };
                let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM recruitment_settings WHERE key = $1 AND created_by = $2 LIMIT 1")
                    .bind(&key).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
                if let Some(id) = existing {
                    sqlx::query("UPDATE recruitment_settings SET value = $1, updated_at = now() WHERE id = $2").bind(&text).bind(id).execute(&mut **tx).await.map_err(pg)?;
                } else {
                    sqlx::query("INSERT INTO recruitment_settings (key, value, created_by, created_at, updated_at) VALUES ($1, $2, $3, now(), now())")
                        .bind(&key).bind(&text).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
                }
            }
            let rows: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT key, value FROM recruitment_settings WHERE created_by = $1 ORDER BY key) t")
                .bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
            Ok(rows)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn toggle_publish(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/job-postings";
    require(&state, &actor, "publish-job-postings").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE job_postings SET is_published = NOT is_published, updated_at = now() WHERE id = $1 AND created_by = $2 RETURNING row_to_json(job_postings)")
                .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("job posting"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn update_status_generic(state: ErpState, actor: AuthenticatedActor, table: &'static str, resource: &'static str, permission: &'static str, id: i64, body: &Value) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    let status = body.get("status").and_then(Value::as_str).ok_or_else(|| problem_response(&AppError::validation("status is required"), Some(err_uri)))?.to_string();
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar(&format!("UPDATE {table} SET status = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json({table})"))
                .bind(&status).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(row) = row else { return Err(AppError::not_found("recruitment record")); };
            emit(tx, &actor, &format!("{resource}.{status}"), resource, &id.to_string(), &json!({"status": status})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}
async fn job_posting_status(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    update_status_generic(state, actor, "job_postings", "recruitment.job_posting", "edit-job-postings", id, &body).await
}
async fn candidate_status(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    update_status_generic(state, actor, "candidates", "recruitment.candidate", "edit-candidates", id, &body).await
}
async fn interview_status(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    update_status_generic(state, actor, "interviews", "recruitment.interview", "edit-interviews", id, &body).await
}
async fn offer_status(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    update_status_generic(state, actor, "offers", "recruitment.offer", "edit-offers", id, &body).await
}

async fn offer_approval(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>, Json(body): Json<Value>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/offers";
    require(&state, &actor, "approve-offers").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let approval_status = body.get("approval_status").and_then(Value::as_str).unwrap_or("approved").to_string();
    if !matches!(approval_status.as_str(), "approved" | "rejected" | "pending") {
        return Err(problem_response(&AppError::validation("invalid approval_status"), Some(err_uri)));
    }
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar(
                "UPDATE offers SET approval_status = $1, approved_by = CASE WHEN $1 = 'approved' THEN $2 ELSE approved_by END, updated_at = now() \
                 WHERE id = $3 AND created_by = $4 RETURNING row_to_json(offers)")
                .bind(&approval_status).bind(actor.user.id).bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            row.ok_or_else(|| AppError::not_found("offer"))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn offer_send_email(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/offers";
    require(&state, &actor, "send-offer-emails").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let row: Option<Value> = sqlx::query_scalar("UPDATE offers SET status = 'sent', updated_at = now() WHERE id = $1 AND created_by = $2 RETURNING row_to_json(offers)")
                .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(row) = row else { return Err(AppError::not_found("offer")); };
            emit(tx, &actor, "recruitment.offer.email_sent", "recruitment.offer", &id.to_string(), &json!({"id": id})).await?;
            Ok(row)
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn offer_convert_to_employee(State(state): State<ErpState>, Extension(actor): Extension<AuthenticatedActor>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/offers";
    require(&state, &actor, "convert-offers-to-employees").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state.pool.with_tenant(actor.tenant_id, move |tx| {
        Box::pin(async move {
            let offer: Option<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM offers WHERE id = $1 AND created_by = $2) t")
                .bind(id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(offer) = offer else { return Err(AppError::not_found("offer")); };
            if offer.get("converted_to_employee").and_then(Value::as_bool) == Some(true) {
                return Err(AppError::conflict("offer already converted to employee"));
            }
            let candidate_id = offer.get("candidate_id").and_then(Value::as_i64).unwrap_or(0);
            let candidate: Option<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM candidates WHERE id = $1 AND created_by = $2) t")
                .bind(candidate_id).bind(actor.company_id).fetch_optional(&mut **tx).await.map_err(pg)?;
            let Some(candidate) = candidate else { return Err(AppError::not_found("candidate")); };
            let emp_code = format!("EMP-REC-{id}");
            let salary = offer.get("salary").and_then(Value::as_f64).unwrap_or(0.0);
            let start_date = offer.get("start_date").and_then(Value::as_str);
            let candidate_user = candidate.get("user_id").and_then(Value::as_i64);
            let emp_id: i64 = sqlx::query_scalar(
                "INSERT INTO employees (employee_id, gender, employment_type, date_of_joining, user_id, department_id, basic_salary, creator_id, created_by, created_at, updated_at) \
                 VALUES ($1, COALESCE($2, 'Male'), 'Full Time', $3::date, $4, $5, $6::float8::numeric, $7, $8, now(), now()) RETURNING id")
                .bind(&emp_code)
                .bind(candidate.get("gender").and_then(Value::as_str))
                .bind(start_date)
                .bind(candidate_user)
                .bind(offer.get("department_id").and_then(Value::as_i64))
                .bind(salary)
                .bind(actor.user.id).bind(actor.company_id)
                .fetch_one(&mut **tx).await.map_err(pg)?;
            let updated: Value = sqlx::query_scalar(
                "UPDATE offers SET converted_to_employee = true, employee_id = $1, updated_at = now() WHERE id = $2 AND created_by = $3 RETURNING row_to_json(offers)")
                .bind(emp_id).bind(id).bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
            sqlx::query("UPDATE candidates SET status = 'hired', updated_at = now() WHERE id = $1 AND created_by = $2")
                .bind(candidate_id).bind(actor.company_id).execute(&mut **tx).await.map_err(pg)?;
            emit(tx, &actor, "recruitment.offer.converted", "recruitment.offer", &id.to_string(), &json!({"employee_id": emp_id})).await?;
            Ok(json!({"offer": updated, "employee_id": emp_id}))
        })
    }).await.map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn public_jobs(State(state): State<ErpState>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/careers/jobs";
    let rows: Vec<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT id, title, description, requirements, benefits, location_id, job_type_id, min_salary, max_salary, publish_date, application_deadline, posting_code FROM job_postings WHERE is_published = true ORDER BY id DESC) t")
        .fetch_all(state.pool.raw()).await.map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn public_job_show(State(state): State<ErpState>, Path(id): Path<i64>) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/careers/jobs";
    let row: Option<Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT * FROM job_postings WHERE id = $1 AND is_published = true) t")
        .bind(id).fetch_optional(state.pool.raw()).await.map_err(|e| problem_response(&pg(e), Some(err_uri)))?;
    let Some(row) = row else { return Err(problem_response(&AppError::not_found("job posting"), Some(err_uri))); };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&JOB_TYPES))
        .merge(crud_routes(&CANDIDATE_SOURCES))
        .merge(crud_routes(&INTERVIEW_TYPES))
        .merge(crud_routes(&OFFER_LETTERS))
        .merge(crud_routes(&JOB_LOCATIONS))
        .merge(crud_routes(&CUSTOM_QUESTIONS))
        .merge(crud_routes(&JOB_POSTINGS))
        .merge(crud_routes(&CANDIDATES))
        .merge(crud_routes(&INTERVIEW_ROUNDS))
        .merge(crud_routes(&INTERVIEWS))
        .merge(crud_routes(&INTERVIEW_FEEDBACKS))
        .merge(crud_routes(&CANDIDATE_ASSESSMENTS))
        .merge(crud_routes(&OFFERS))
        .merge(crud_routes(&ONBOARDING_CHECKLISTS))
        .merge(crud_routes(&CHECKLIST_ITEMS))
        .merge(crud_routes(&CANDIDATE_ONBOARDINGS))
        .route("/api/v1/dashboard/recruitment", get(dashboard))
        .route("/api/v1/recruitment/settings", get(settings_get).post(settings_update))
        .route("/api/v1/recruitment/job-postings/{id}/toggle-publish", post(toggle_publish))
        .route("/api/v1/recruitment/job-postings/{id}/update-status", patch(job_posting_status))
        .route("/api/v1/recruitment/candidates/{id}/update-status", patch(candidate_status))
        .route("/api/v1/recruitment/interviews/{id}/update-status", patch(interview_status))
        .route("/api/v1/recruitment/offers/{id}/update-status", patch(offer_status))
        .route("/api/v1/recruitment/offers/{id}/approval-status", post(offer_approval))
        .route("/api/v1/recruitment/offers/{id}/send-email", post(offer_send_email))
        .route("/api/v1/recruitment/offers/{id}/convert-to-employee", post(offer_convert_to_employee))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    let public = Router::new()
        .route("/api/v1/recruitment/careers/jobs", get(public_jobs))
        .route("/api/v1/recruitment/careers/jobs/{id}", get(public_job_show));
    protected.with_state(state.clone()).merge(public.with_state(state))
}
