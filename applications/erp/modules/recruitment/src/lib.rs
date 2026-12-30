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

const RECRUITMENT_LANGUAGES: &[(&str, &str, &str)] = &[
    ("en", "English", "GB"),
    ("es", "Español", "ES"),
    ("ar", "العربية", "SA"),
    ("da", "Dansk", "DK"),
    ("de", "Deutsch", "DE"),
    ("fr", "Français", "FR"),
    ("he", "עברית", "IL"),
    ("it", "Italiano", "IT"),
    ("ja", "日本語", "JP"),
    ("nl", "Nederlands", "NL"),
    ("pl", "Polski", "PL"),
    ("pt", "Português", "PT"),
    ("pt-BR", "Português do Brasil", "BR"),
    ("ru", "Русский", "RU"),
    ("tr", "Türkçe", "TR"),
    ("zh", "中文", "CN"),
];

const RECRUITMENT_PLACEHOLDERS: &[(&str, &str)] = &[
    ("{applicant_name}", "Applicant Name"),
    ("{app_name}", "Application Name"),
    ("{company_name}", "Company Name"),
    ("{job_title}", "Job Title"),
    ("{job_type}", "Job Type"),
    ("{start_date}", "Start Date"),
    ("{workplace_location}", "Workplace Location"),
    ("{days_of_week}", "Days of Week"),
    ("{salary}", "Salary"),
    ("{salary_type}", "Salary Type"),
    ("{salary_duration}", "Salary Duration"),
    ("{next_pay_period}", "Next Pay Period"),
    ("{offer_expiration_date}", "Offer Expiration Date"),
];

fn section_uri(section: &str) -> String {
    format!("/api/v1/recruitment/{section}")
}

async fn recruitment_settings_map_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
) -> Result<std::collections::HashMap<String, String>, AppError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT key, value FROM recruitment_settings WHERE created_by = $1 ORDER BY id",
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

async fn recruitment_setting_upsert_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
    key: &str,
    value: &str,
) -> Result<(), AppError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM recruitment_settings WHERE key = $1 AND created_by = $2 LIMIT 1",
    )
    .bind(key)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(pg)?;
    if let Some(id) = existing {
        sqlx::query(
            "UPDATE recruitment_settings SET value = $1, updated_at = now() WHERE id = $2",
        )
        .bind(value)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(pg)?;
    } else {
        sqlx::query(
            "INSERT INTO recruitment_settings (key, value, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, now(), now())",
        )
        .bind(key)
        .bind(value)
        .bind(company_id)
        .execute(&mut *conn)
        .await
        .map_err(pg)?;
    }
    Ok(())
}

fn parsed_json_or(value: Option<&String>, fallback: Value) -> Value {
    value
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .unwrap_or(fallback)
}

async fn recruitment_section_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
) -> Result<Response, Response> {
    let section = uri
        .path()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let err_uri = section_uri(&section);
    require(&state, &actor, "manage-recruitment-settings")
        .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                match section.as_str() {
                    "seo-settings" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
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
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "customDomain": map.get("custom_domain").cloned().unwrap_or_default(),
                            "serverIp": "**.**.**.**",
                        }))
                    }
                    "about-company" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "ourMission": map.get("our_mission").cloned().unwrap_or_default(),
                                "companySize": map.get("company_size").cloned().unwrap_or_default(),
                                "industry": map.get("industry").cloned().unwrap_or_default(),
                            }
                        }))
                    }
                    "application-tips" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "tips": parsed_json_or(map.get("application_tips"), json!([{"title": ""}]))
                            }
                        }))
                    }
                    "what-happens-next" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "steps": parsed_json_or(
                                    map.get("what_happens_next"),
                                    json!([{"title": "", "description": "", "icon": ""}])
                                )
                            }
                        }))
                    }
                    "need-help" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "description": map.get("need_help_description").cloned().unwrap_or_default(),
                                "email": map.get("need_help_email").cloned().unwrap_or_default(),
                                "phone": map.get("need_help_phone").cloned().unwrap_or_default(),
                            }
                        }))
                    }
                    "tracking-faq" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "settings": {
                                "faqs": parsed_json_or(
                                    map.get("tracking_faq"),
                                    json!([{"question": "", "answer": ""}])
                                )
                            }
                        }))
                    }
                    "dashboard-welcome-card" => {
                        let map = recruitment_settings_map_in(tx, actor.company_id).await?;
                        Ok(json!({
                            "dashboardWelcomeCard": parsed_json_or(
                                map.get("dashboard_welcome_card"),
                                json!({"card_title": "", "card_description": "", "button_text": "", "button_icon": ""})
                            )
                        }))
                    }
                    "offer-letter-template" => {
                        let rows: Vec<(String, String)> = sqlx::query_as(
                            "SELECT lang, content FROM offer_letters WHERE created_by = $1 ORDER BY id",
                        )
                        .bind(actor.company_id)
                        .fetch_all(&mut **tx)
                        .await
                        .map_err(pg)?;
                        let mut templates = serde_json::Map::new();
                        for (lang, content) in rows {
                            templates.insert(lang, json!(content));
                        }
                        let mut languages = serde_json::Map::new();
                        for (code, name, country) in RECRUITMENT_LANGUAGES {
                            languages.insert(
                                (*code).to_string(),
                                json!({"name": name, "countryCode": country}),
                            );
                        }
                        Ok(json!({
                            "settings": {
                                "templates": Value::Object(templates),
                                "languages": Value::Object(languages),
                            }
                        }))
                    }
                    "offer-letter-placeholders" => {
                        let mut map = serde_json::Map::new();
                        for (key, label) in RECRUITMENT_PLACEHOLDERS {
                            map.insert((*key).to_string(), json!(label));
                        }
                        Ok(json!({"placeholders": Value::Object(map)}))
                    }
                    _ => Err(AppError::not_found("recruitment setting section")),
                }
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn recruitment_section_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    uri: axum::http::Uri,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let section = uri
        .path()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let err_uri = section_uri(&section);
    require(&state, &actor, "manage-recruitment-settings")
        .map_err(|e| problem_response(&e, Some(&err_uri)))?;
    let settings = body
        .get("settings")
        .and_then(Value::as_object)
        .cloned()
        .or_else(|| body.as_object().cloned())
        .unwrap_or_default();
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let text = |key: &str| -> Option<String> {
                    settings.get(key).and_then(|v| match v {
                        Value::String(s) => Some(s.clone()),
                        Value::Null => None,
                        other => Some(other.to_string()),
                    })
                };
                match section.as_str() {
                    "seo-settings" => {
                        for (input, key, fallback) in [
                            ("metaTitle", "meta_title", "Meta Title is required."),
                            ("metaDescription", "meta_description", "Meta Description is required."),
                        ] {
                            let Some(value) = text(input) else {
                                return Err(AppError::validation(fallback));
                            };
                            if value.trim().is_empty() {
                                return Err(AppError::validation(fallback));
                            }
                            recruitment_setting_upsert_in(tx, actor.company_id, key, &value).await?;
                        }
                        for (input, key) in [
                            ("metaKeywords", "meta_keywords"),
                            ("metaImage", "meta_image"),
                        ] {
                            let value = text(input).unwrap_or_default();
                            recruitment_setting_upsert_in(tx, actor.company_id, key, &value).await?;
                        }
                    }
                    "custom-domain" => {
                        let raw = text("custom_domain")
                            .or_else(|| text("customDomain"))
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
                                "SELECT created_by FROM recruitment_settings WHERE key = 'custom_domain' \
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
                        recruitment_setting_upsert_in(
                            tx,
                            actor.company_id,
                            "custom_domain",
                            &normalized,
                        )
                        .await?;
                    }
                    "about-company" => {
                        for (input, key, message) in [
                            ("ourMission", "our_mission", "Our Mission is required."),
                            ("companySize", "company_size", "Company Size is required."),
                            ("industry", "industry", "Industry is required."),
                        ] {
                            let value = text(input).unwrap_or_default();
                            if value.trim().is_empty() {
                                return Err(AppError::validation(message));
                            }
                            recruitment_setting_upsert_in(tx, actor.company_id, key, &value).await?;
                        }
                    }
                    "application-tips" => {
                        let tips = settings
                            .get("tips")
                            .cloned()
                            .filter(Value::is_array)
                            .unwrap_or_else(|| json!([{"title": ""}]));
                        recruitment_setting_upsert_in(
                            tx,
                            actor.company_id,
                            "application_tips",
                            &tips.to_string(),
                        )
                        .await?;
                    }
                    "what-happens-next" => {
                        let steps = settings
                            .get("steps")
                            .cloned()
                            .filter(Value::is_array)
                            .unwrap_or_else(|| json!([{"title": "", "description": "", "icon": ""}]));
                        recruitment_setting_upsert_in(
                            tx,
                            actor.company_id,
                            "what_happens_next",
                            &steps.to_string(),
                        )
                        .await?;
                    }
                    "need-help" => {
                        for (input, key, message) in [
                            ("description", "need_help_description", "Description is required."),
                            ("email", "need_help_email", "Email is required."),
                            ("phone", "need_help_phone", "Phone is required."),
                        ] {
                            let value = text(input).unwrap_or_default();
                            if value.trim().is_empty() {
                                return Err(AppError::validation(message));
                            }
                            recruitment_setting_upsert_in(tx, actor.company_id, key, &value).await?;
                        }
                    }
                    "tracking-faq" => {
                        let faqs = settings
                            .get("faqs")
                            .cloned()
                            .filter(Value::is_array)
                            .unwrap_or_else(|| json!([{"question": "", "answer": ""}]));
                        recruitment_setting_upsert_in(
                            tx,
                            actor.company_id,
                            "tracking_faq",
                            &faqs.to_string(),
                        )
                        .await?;
                    }
                    "dashboard-welcome-card" => {
                        let card = settings
                            .get("dashboard_welcome_card")
                            .cloned()
                            .or_else(|| settings.get("dashboardWelcomeCard").cloned())
                            .unwrap_or_else(|| {
                                json!({"card_title": "", "card_description": "", "button_text": "", "button_icon": ""})
                            });
                        recruitment_setting_upsert_in(
                            tx,
                            actor.company_id,
                            "dashboard_welcome_card",
                            &card.to_string(),
                        )
                        .await?;
                    }
                    "offer-letter-template" => {
                        let Some(templates) = settings.get("templates").and_then(Value::as_object)
                        else {
                            return Err(AppError::validation("settings.templates is required"));
                        };
                        for (lang, content) in templates {
                            let Some(content) = content.as_str() else {
                                return Err(AppError::validation(
                                    "each offer letter template must be a string",
                                ));
                            };
                            let existing: Option<i64> = sqlx::query_scalar(
                                "SELECT id FROM offer_letters WHERE lang = $1 AND created_by = $2 LIMIT 1",
                            )
                            .bind(lang)
                            .bind(actor.company_id)
                            .fetch_optional(&mut **tx)
                            .await
                            .map_err(pg)?;
                            if let Some(id) = existing {
                                sqlx::query(
                                    "UPDATE offer_letters SET content = $1, creator_id = $2, updated_at = now() WHERE id = $3",
                                )
                                .bind(content)
                                .bind(actor.user.id)
                                .bind(id)
                                .execute(&mut **tx)
                                .await
                                .map_err(pg)?;
                            } else {
                                sqlx::query(
                                    "INSERT INTO offer_letters (lang, content, creator_id, created_by, created_at, updated_at) \
                                     VALUES ($1, $2, $3, $4, now(), now())",
                                )
                                .bind(lang)
                                .bind(content)
                                .bind(actor.user.id)
                                .bind(actor.company_id)
                                .execute(&mut **tx)
                                .await
                                .map_err(pg)?;
                            }
                        }
                    }
                    _ => return Err(AppError::not_found("recruitment setting section")),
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

fn pub_uri_slug(slug: &str, suffix: &str) -> String {
    format!("/api/v1/recruitment/{slug}/careers{suffix}")
}

async fn public_company(
    state: &ErpState,
    slug: &str,
) -> Result<(i64, String, eghil_framework::TenantId), Response> {
    let uri = pub_uri_slug(slug, "");
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(NULLIF(slug, ''), id::text) FROM users WHERE slug = $1 OR id::text = $1 LIMIT 1",
    )
    .bind(slug)
    .fetch_optional(state.pool.raw())
    .await
    .map_err(|e| problem_response(&pg(e), Some(&uri)))?;
    let Some((company_id, user_slug)) = row else {
        return Err(problem_response(&AppError::not_found("recruitment page"), Some(&uri)));
    };
    let tenant = erp_core_platform::tenant::ensure_company_tenant(state.pool.raw(), company_id)
        .await
        .map_err(|e| problem_response(&e, Some(&uri)))?;
    Ok((company_id, user_slug, tenant))
}

async fn public_jobs(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/jobs");
    let rows: Vec<Value> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (\
                     SELECT jp.id, jp.title, jp.description, jp.requirements, jp.benefits, jp.location_id, jp.job_type_id, \
                     jp.min_salary, jp.max_salary, jp.publish_date, jp.application_deadline, jp.posting_code, jp.skills, jp.is_featured, \
                     jp.job_application, jp.application_url, jt.name AS job_type_name, jl.name AS location_name \
                     FROM job_postings jp \
                     LEFT JOIN job_types jt ON jt.id = jp.job_type_id \
                     LEFT JOIN job_locations jl ON jl.id = jp.location_id \
                     WHERE jp.is_published = true AND jp.created_by = $1 \
                     ORDER BY jp.id DESC) t",
                )
                .bind(company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn public_job_show(
    State(state): State<ErpState>,
    Path((slug, id)): Path<(String, i64)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/jobs");
    let row: Option<Value> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (\
                     SELECT jp.*, jt.name AS job_type_name, jl.name AS location_name \
                     FROM job_postings jp \
                     LEFT JOIN job_types jt ON jt.id = jp.job_type_id \
                     LEFT JOIN job_locations jl ON jl.id = jp.location_id \
                     WHERE jp.id = $1 AND jp.is_published = true AND jp.created_by = $2) t",
                )
                .bind(id)
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("job posting"), Some(&err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn public_job_apply_info(
    State(state): State<ErpState>,
    Path((slug, id)): Path<(String, i64)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/jobs");
    let data: Option<Value> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                let job: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (\
                     SELECT jp.*, jt.name AS job_type_name, jl.name AS location_name \
                     FROM job_postings jp \
                     LEFT JOIN job_types jt ON jt.id = jp.job_type_id \
                     LEFT JOIN job_locations jl ON jl.id = jp.location_id \
                     WHERE jp.id = $1 AND jp.is_published = true AND jp.created_by = $2) t",
                )
                .bind(id)
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(job) = job else { return Ok(None); };
                let ids: Vec<i64> = job
                    .get("custom_questions")
                    .and_then(|v| match v {
                        Value::Array(arr) => Some(arr.iter().filter_map(|x| x.as_i64()).collect()),
                        Value::String(s) => serde_json::from_str::<Vec<i64>>(s).ok(),
                        _ => None,
                    })
                    .unwrap_or_default();
                let questions: Vec<Value> = if ids.is_empty() {
                    Vec::new()
                } else {
                    sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, question, \"type\", options, is_required, sort_order \
                         FROM custom_questions WHERE id = ANY($1) AND is_active = true AND created_by = $2 ORDER BY sort_order) t",
                    )
                    .bind(&ids)
                    .bind(company_id)
                    .fetch_all(&mut **tx)
                    .await
                    .map_err(pg)?
                };
                let tips: Option<String> = sqlx::query_scalar(
                    "SELECT value FROM recruitment_settings WHERE key = 'application_tips' AND created_by = $1 LIMIT 1",
                )
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let tips: Value = tips
                    .and_then(|v| serde_json::from_str(&v).ok())
                    .unwrap_or_else(|| json!([]));
                Ok(Some(json!({
                    "job": job,
                    "custom_questions": questions,
                    "application_tips": tips,
                })))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    let Some(data) = data else {
        return Err(problem_response(&AppError::not_found("job posting"), Some(&err_uri)));
    };
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn public_job_terms(
    State(state): State<ErpState>,
    Path((slug, id)): Path<(String, i64)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/jobs");
    let row: Option<(Option<String>, Option<bool>)> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                sqlx::query_as(
                    "SELECT terms_condition, show_terms_condition FROM job_postings \
                     WHERE id = $1 AND is_published = true AND created_by = $2",
                )
                .bind(id)
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    let Some((terms, show)) = row else {
        return Err(problem_response(&AppError::not_found("job posting"), Some(&err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({
        "terms_condition": terms,
        "show_terms_condition": show.unwrap_or(false),
    })))).into_response())
}

fn body_text(body: &Value, keys: &[&str]) -> String {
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

fn body_opt_text(body: &Value, keys: &[&str]) -> Option<String> {
    let value = body_text(body, keys);
    if value.is_empty() { None } else { Some(value) }
}

async fn public_job_submit_application(
    State(state): State<ErpState>,
    Path((slug, id)): Path<(String, i64)>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/jobs");
    let name = body_text(&body, &["name"]);
    let first_name = {
        let from_body = body_text(&body, &["first_name", "firstName"]);
        if !from_body.is_empty() {
            from_body
        } else {
            name.split_whitespace().next().unwrap_or("").to_string()
        }
    };
    let last_name = {
        let from_body = body_text(&body, &["last_name", "lastName"]);
        if !from_body.is_empty() {
            from_body
        } else {
            let mut parts = name.splitn(2, char::is_whitespace);
            parts.next();
            parts.next().unwrap_or("").to_string()
        }
    };
    let email = body_text(&body, &["email"]);
    if first_name.is_empty() || email.is_empty() {
        return Err(problem_response(
            &AppError::validation("first_name and email are required"),
            Some(&err_uri),
        ));
    }
    let phone = body_opt_text(&body, &["phone"]);
    let dob = body_opt_text(&body, &["dob", "dateOfBirth"]);
    let address = body_opt_text(&body, &["address"]);
    let country = body_opt_text(&body, &["country"]);
    let state_name = body_opt_text(&body, &["state"]);
    let city = body_opt_text(&body, &["city"]);
    let zip_code = body_opt_text(&body, &["zip_code", "zipCode"]);
    let gender = body_opt_text(&body, &["gender"]);
    let current_company = body_opt_text(&body, &["current_company", "currentCompany"]);
    let current_position = body_opt_text(&body, &["current_position", "currentPosition"]);
    let experience_years = body
        .get("experience_years")
        .or_else(|| body.get("experienceYears"))
        .and_then(Value::as_i64);
    let current_salary = body
        .get("current_salary")
        .or_else(|| body.get("currentSalary"))
        .and_then(Value::as_f64);
    let expected_salary = body
        .get("expected_salary")
        .or_else(|| body.get("expectedSalary"))
        .and_then(Value::as_f64);
    let notice_period = body_opt_text(&body, &["notice_period", "noticePeriod"]);
    let skills = body_opt_text(&body, &["skills"]);
    let education = body_opt_text(&body, &["education"]);
    let portfolio_url = body_opt_text(&body, &["portfolio_url", "portfolioUrl"]);
    let linkedin_url = body_opt_text(&body, &["linkedin_url", "linkedinUrl"]);
    let profile_path = body_opt_text(&body, &["profile_path", "profilePhoto"]);
    let resume_path = body_opt_text(&body, &["resume_path", "resume"]);
    let cover_letter_path = body_opt_text(&body, &["cover_letter_path", "coverLetter"]);
    let mut custom_answers = serde_json::Map::new();
    if let Some(obj) = body.as_object() {
        for (k, v) in obj {
            if k.starts_with("custom_question_") {
                custom_answers.insert(k.clone(), v.clone());
            }
        }
    }
    let custom_question = if custom_answers.is_empty() {
        None
    } else {
        Some(Value::Object(custom_answers).to_string())
    };
    let tracking_id = {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        format!("TRK{:X}", nanos % 0xFFFF_FFFF_FFFF_u128)
    };
    let tracking_id_for_row = tracking_id.clone();
    let row: Value = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                let available: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM job_postings WHERE id = $1 AND is_published = true AND created_by = $2",
                )
                .bind(id)
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if available.is_none() {
                    return Err(AppError::not_found("job posting"));
                }
                let source_id: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM candidate_sources WHERE created_by = $1 AND is_active = true AND \"name\" = 'Career Portal' LIMIT 1",
                )
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let source_id = match source_id {
                    Some(source_id) => source_id,
                    None => sqlx::query_scalar(
                        "INSERT INTO candidate_sources (\"name\", description, is_active, created_by, creator_id, created_at, updated_at) \
                         VALUES ('Career Portal', 'Applications from career portal', true, $1, $1, now(), now()) RETURNING id",
                    )
                    .bind(company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?,
                };
                sqlx::query_scalar::<_, Value>(
                    "INSERT INTO candidates (first_name, last_name, email, phone, dob, address, country, state, city, zip_code, gender, \
                     current_company, current_position, experience_years, current_salary, expected_salary, notice_period, skills, education, \
                     portfolio_url, linkedin_url, profile_path, resume_path, cover_letter_path, custom_question, tracking_id, status, \
                     application_date, job_id, source_id, created_by, creator_id, created_at, updated_at) \
                     VALUES ($1,$2,$3,$4,$5::date,$6,$7,$8,$9,$10,$11,$12,$13,$14::numeric,$15::numeric,$16::numeric,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,'0',CURRENT_DATE,$27,$28,$29,$29,now(),now()) \
                     RETURNING row_to_json(candidates)",
                )
                .bind(&first_name)
                .bind(&last_name)
                .bind(&email)
                .bind(phone.as_deref())
                .bind(dob.as_deref())
                .bind(address.as_deref())
                .bind(country.as_deref())
                .bind(state_name.as_deref())
                .bind(city.as_deref())
                .bind(zip_code.as_deref())
                .bind(gender.as_deref())
                .bind(current_company.as_deref())
                .bind(current_position.as_deref())
                .bind(experience_years)
                .bind(current_salary)
                .bind(expected_salary)
                .bind(notice_period.as_deref())
                .bind(skills.as_deref())
                .bind(education.as_deref())
                .bind(portfolio_url.as_deref())
                .bind(linkedin_url.as_deref())
                .bind(profile_path.as_deref())
                .bind(resume_path.as_deref())
                .bind(cover_letter_path.as_deref())
                .bind(custom_question.as_deref())
                .bind(&tracking_id_for_row)
                .bind(id)
                .bind(source_id)
                .bind(company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": "Application submitted successfully",
        "tracking_id": tracking_id,
        "candidate": row,
    })))).into_response())
}

async fn public_settings_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
) -> Result<serde_json::Map<String, Value>, AppError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT key, value FROM recruitment_settings WHERE created_by = $1 ORDER BY id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(pg)?;
    let mut map = serde_json::Map::new();
    for (key, value) in rows {
        let parsed = value
            .as_deref()
            .and_then(|v| serde_json::from_str::<Value>(v).ok())
            .unwrap_or_else(|| json!(value.unwrap_or_default()));
        map.insert(key, parsed);
    }
    Ok(map)
}

fn public_need_help(settings: &serde_json::Map<String, Value>) -> Value {
    let desc = settings.get("need_help_description").and_then(Value::as_str);
    let email = settings.get("need_help_email").and_then(Value::as_str);
    let phone = settings.get("need_help_phone").and_then(Value::as_str);
    match (desc, email, phone) {
        (Some(d), Some(e), Some(p)) => json!({"title": "Need Help?", "description": d, "email": e, "phone": p}),
        _ => Value::Null,
    }
}

async fn public_application_success(
    State(state): State<ErpState>,
    Path((slug, tracking_id)): Path<(String, String)>,
) -> Result<Response, Response> {
    application_success_data(&state, &slug, Some(tracking_id)).await
}

async fn public_application_success_bare(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    application_success_data(&state, &slug, None).await
}

async fn application_success_data(
    state: &ErpState,
    slug: &str,
    tracking_id: Option<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(state, slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/application-success");
    let has_tracking = tracking_id.is_some();
    let data: Value = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                let candidate: Option<Value> = match tracking_id.as_deref() {
                    Some(tid) => sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT c.id, c.tracking_id, c.first_name, c.last_name, c.email, c.application_date, j.title AS job_title \
                         FROM candidates c LEFT JOIN job_postings j ON j.id = c.job_id \
                         WHERE c.tracking_id = $1 AND c.created_by = $2 LIMIT 1) t",
                    )
                    .bind(tid)
                    .bind(company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?,
                    None => None,
                };
                let settings = public_settings_in(tx, company_id).await?;
                Ok(json!({
                    "application_data": candidate,
                    "error_message": if has_tracking && candidate.is_none() {
                        Some("Application not found. Please check your tracking ID.")
                    } else {
                        None
                    },
                    "what_happens_next": settings.get("what_happens_next").cloned().unwrap_or(Value::Null),
                    "need_help": public_need_help(&settings),
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn public_tracking_form(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/track");
    let settings = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move { public_settings_in(tx, company_id).await })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    Ok(Json(json!(Envelope::ok(json!({
        "tracking_faq": settings.get("tracking_faq").cloned().unwrap_or(Value::Null)
    })))).into_response())
}

async fn public_tracking_verify(
    State(state): State<ErpState>,
    Path(slug): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/track/verify");
    let tracking_id = body_text(&body, &["tracking_id"]);
    let email = body_text(&body, &["email"]);
    if tracking_id.is_empty() || email.is_empty() {
        return Err(problem_response(
            &AppError::validation("tracking_id and email are required"),
            Some(&err_uri),
        ));
    }
    let details: Option<Value> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                let found: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM candidates WHERE tracking_id = $1 AND LOWER(email) = LOWER($2) AND created_by = $3 LIMIT 1",
                )
                .bind(&tracking_id)
                .bind(&email)
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if found.is_none() {
                    return Err(AppError::validation(
                        "No application found with the provided tracking ID and email address. Please check your details and try again.",
                    ));
                }
                tracking_details_in(tx, company_id, &tracking_id).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    let Some(details) = details else {
        return Err(problem_response(&AppError::not_found("application"), Some(&err_uri)));
    };
    Ok(Json(json!(Envelope::ok(details))).into_response())
}

async fn public_tracking_details(
    State(state): State<ErpState>,
    Path((slug, tracking_id)): Path<(String, String)>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/track");
    let details: Option<Value> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                tracking_details_in(tx, company_id, &tracking_id).await
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    let Some(details) = details else {
        return Err(problem_response(&AppError::not_found("application"), Some(&err_uri)));
    };
    Ok(Json(json!(Envelope::ok(details))).into_response())
}

async fn tracking_details_in(
    conn: &mut sqlx::PgConnection,
    company_id: i64,
    tracking_id: &str,
) -> Result<Option<Value>, AppError> {
    let candidate: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT c.id, c.tracking_id, c.first_name, c.last_name, c.email, c.phone, c.status, c.application_date, c.job_id, c.created_by, \
         j.title AS job_title, j.min_salary, j.max_salary, j.location_id, j.job_type_id \
         FROM candidates c LEFT JOIN job_postings j ON j.id = c.job_id \
         WHERE c.tracking_id = $1 AND c.created_by = $2 LIMIT 1) t",
    )
    .bind(tracking_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(pg)?;
    let Some(candidate) = candidate else {
        return Ok(None);
    };
    let candidate_id = candidate.get("id").and_then(Value::as_i64).unwrap_or_default();
    let interviews: Vec<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM interviews WHERE candidate_id = $1 AND created_by = $2 ORDER BY scheduled_date, scheduled_time) t",
    )
    .bind(candidate_id)
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(pg)?;
    let offer: Option<Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM offers WHERE candidate_id = $1 AND created_by = $2 ORDER BY id DESC LIMIT 1) t",
    )
    .bind(candidate_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(pg)?;
    let settings = public_settings_in(conn, company_id).await?;
    Ok(Some(json!({
        "tracking_id": tracking_id,
        "candidate": candidate,
        "job_details": json!({
            "title": candidate.get("job_title"),
            "salary_from": candidate.get("min_salary"),
            "salary_to": candidate.get("max_salary"),
        }),
        "interviews": interviews,
        "offer_details": offer,
        "need_help": public_need_help(&settings),
    })))
}

async fn public_offer_respond(
    State(state): State<ErpState>,
    Path((slug, offer_id)): Path<(String, i64)>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let (company_id, user_slug, tenant) = public_company(&state, &slug).await?;
    let err_uri = pub_uri_slug(&user_slug, "/offers/{offer_id}/respond");
    let status = body_text(&body, &["status"]);
    if !matches!(status.as_str(), "2" | "4" | "accepted" | "declined") {
        return Err(problem_response(
            &AppError::validation("status must be 2 (accepted) or 4 (declined)"),
            Some(&err_uri),
        ));
    }
    let stored = match status.as_str() {
        "accepted" => "2",
        "declined" => "4",
        other => other,
    }
    .to_string();
    let stored_label = stored.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(tenant, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "UPDATE offers SET status = $1, response_date = now(), updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING row_to_json(offers)",
                )
                .bind(&stored)
                .bind(offer_id)
                .bind(company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri.as_str())))?;
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("offer"), Some(&err_uri)));
    };
    Ok(Json(json!(Envelope::ok(json!({
        "success": true,
        "message": if stored_label == "2" { "Offer accepted successfully!" } else { "Offer declined successfully." },
        "offer": row,
    })))).into_response())
}

async fn job_posting_settings(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/job-postings/{id}/settings";
    require_any(&state, &actor, &["manage-candidates", "create-candidates", "edit-candidates"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT applicant, visibility FROM job_postings \
                     WHERE id = $1 AND created_by = $2) t",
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
    let Some(row) = row else {
        return Err(problem_response(&AppError::not_found("job posting"), Some(err_uri)));
    };
    let applicant = row.get("applicant").cloned().filter(|v| !v.is_null()).unwrap_or_else(|| json!([]));
    let visibility = row.get("visibility").cloned().filter(|v| !v.is_null()).unwrap_or_else(|| json!([]));
    Ok(Json(json!(Envelope::ok(json!({
        "applicant": applicant,
        "visibility": visibility,
    })))).into_response())
}

async fn job_posting_custom_questions(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/job-postings/{id}/custom-questions";
    require_any(
        &state,
        &actor,
        &[
            "manage-custom-questions",
            "create-candidates",
            "edit-candidates",
            "manage-job-postings",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let raw: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT custom_questions FROM job_postings WHERE id = $1 AND created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(raw) = raw else { return Ok(Vec::new()); };
                let raw = raw.get("custom_questions").cloned().unwrap_or(Value::Null);
                let ids: Vec<i64> = match raw {
                    Value::Array(arr) => arr.iter().filter_map(Value::as_i64).collect(),
                    Value::String(s) => serde_json::from_str::<Vec<i64>>(&s).unwrap_or_default(),
                    _ => Vec::new(),
                };
                if ids.is_empty() {
                    return Ok(Vec::new());
                }
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, question, \"type\", options, is_required, sort_order \
                     FROM custom_questions WHERE id = ANY($1) AND is_active = true AND created_by = $2 ORDER BY sort_order) t",
                )
                .bind(&ids)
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

async fn candidate_kanban(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/candidates/kanban";
    require(&state, &actor, "manage-candidates")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT c.*, jp.title AS job_title, cs.name AS source_name \
                     FROM candidates c \
                     LEFT JOIN job_postings jp ON jp.id = c.job_id \
                     LEFT JOIN candidate_sources cs ON cs.id = c.source_id \
                     WHERE c.created_by = $1 ORDER BY c.id DESC) t",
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

async fn interview_kanban(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/interviews/kanban";
    require(&state, &actor, "manage-interviews")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT i.*, c.first_name || ' ' || c.last_name AS candidate_name, \
                     jp.title AS job_title, ir.name AS round_name, it.name AS interview_type_name \
                     FROM interviews i \
                     LEFT JOIN candidates c ON c.id = i.candidate_id \
                     LEFT JOIN job_postings jp ON jp.id = i.job_id \
                     LEFT JOIN interview_rounds ir ON ir.id = i.round_id \
                     LEFT JOIN interview_types it ON it.id = i.interview_type_id \
                     WHERE i.created_by = $1 ORDER BY i.id DESC) t",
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

async fn offer_kanban(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/offers/kanban";
    require(&state, &actor, "manage-offers")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT o.*, c.first_name || ' ' || c.last_name AS candidate_name \
                     FROM offers o LEFT JOIN candidates c ON c.id = o.candidate_id \
                     WHERE o.created_by = $1 ORDER BY o.id DESC) t",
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

async fn candidate_job_location(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/candidates/{id}/job-location";
    require_any(
        &state,
        &actor,
        &["manage-job-locations", "create-candidates", "edit-candidates", "manage-candidates"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let remote_work: Option<bool> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT jl.remote_work FROM candidates c \
                     JOIN job_postings jp ON jp.id = c.job_id \
                     JOIN job_locations jl ON jl.id = jp.location_id \
                     WHERE c.id = $1 AND c.created_by = $2 LIMIT 1",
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
    Ok(Json(json!(Envelope::ok(json!({"remote_work": remote_work.unwrap_or(false)})))).into_response())
}

async fn candidate_interview_rounds(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/candidates/{id}/interview-rounds";
    require_any(
        &state,
        &actor,
        &[
            "manage-interview-rounds",
            "create-interviews",
            "edit-interviews",
            "manage-interviews",
            "manage-candidates",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT r.id, r.name FROM interview_rounds r \
                     JOIN candidates c ON c.job_id = r.job_id \
                     WHERE c.id = $1 AND c.created_by = $2 AND r.created_by = $2 \
                     ORDER BY r.id) t",
                )
                .bind(id)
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

async fn candidate_checklists(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(_id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/candidates/{id}/checklists";
    require_any(
        &state,
        &actor,
        &[
            "manage-onboarding-checklists",
            "create-candidate-onboardings",
            "edit-candidate-onboardings",
            "manage-candidates",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name FROM onboarding_checklists \
                     WHERE created_by = $1 AND status = true ORDER BY id) t",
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

async fn candidate_jobs(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/candidates/{id}/jobs";
    require_any(
        &state,
        &actor,
        &["manage-job-postings", "create-offers", "edit-offers", "manage-candidates"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT jp.id, jp.title FROM candidates c \
                     JOIN job_postings jp ON jp.id = c.job_id \
                     WHERE c.id = $1 AND c.created_by = $2 LIMIT 1) t",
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
    Ok(Json(json!(Envelope::ok(row.unwrap_or(Value::Null)))).into_response())
}

async fn offer_letter_download(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/recruitment/offers/download/{id}";
    require_any(
        &state,
        &actor,
        &["download-offer-letters", "create-offers", "edit-offers", "manage-offers"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let offer: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT o.*, c.first_name, c.last_name, jp.title AS job_title \
                     FROM offers o LEFT JOIN candidates c ON c.id = o.candidate_id \
                     LEFT JOIN job_postings jp ON jp.id = o.job_id \
                     WHERE o.id = $1 AND o.created_by = $2 LIMIT 1) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(offer) = offer else { return Ok(None); };
                let template: Option<String> = sqlx::query_scalar(
                    "SELECT content FROM offer_letters WHERE created_by = $1 ORDER BY (lang = 'en') DESC, id LIMIT 1",
                )
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let first = offer.get("first_name").and_then(Value::as_str).unwrap_or("");
                let last = offer.get("last_name").and_then(Value::as_str).unwrap_or("");
                let applicant_name = format!("{first} {last}").trim().to_string();
                let job_title = offer.get("position").and_then(Value::as_str)
                    .or_else(|| offer.get("job_title").and_then(Value::as_str))
                    .unwrap_or("N/A");
                let start_date = offer.get("start_date").and_then(Value::as_str).unwrap_or("TBD");
                let expiration = offer.get("expiration_date").and_then(Value::as_str).unwrap_or("N/A");
                let salary = offer.get("salary").and_then(Value::as_f64)
                    .map(|s| format!("${s:.0}"))
                    .unwrap_or_else(|| "N/A".to_string());
                let content = template
                    .unwrap_or_default()
                    .replace("{applicant_name}", &applicant_name)
                    .replace("{job_title}", job_title)
                    .replace("{start_date}", start_date)
                    .replace("{salary}", &salary)
                    .replace("{offer_expiration_date}", expiration);
                Ok(Some(json!({
                    "offer": offer,
                    "template_content": content,
                })))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let Some(data) = data else {
        return Err(problem_response(&AppError::not_found("offer"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(data))).into_response())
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
        .route("/api/v1/recruitment/seo-settings", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/custom-domain", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/about-company", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/application-tips", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/what-happens-next", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/need-help", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/tracking-faq", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/dashboard-welcome-card", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/offer-letter-template", get(recruitment_section_get).post(recruitment_section_update))
        .route("/api/v1/recruitment/offer-letter-placeholders", get(recruitment_section_get))
        .route("/api/v1/recruitment/job-postings/{id}/toggle-publish", post(toggle_publish))
        .route("/api/v1/recruitment/job-postings/{id}/update-status", patch(job_posting_status))
        .route("/api/v1/recruitment/job-postings/{id}/settings", get(job_posting_settings))
        .route("/api/v1/recruitment/job-postings/{id}/custom-questions", get(job_posting_custom_questions))
        .route("/api/v1/recruitment/candidates/kanban", get(candidate_kanban))
        .route("/api/v1/recruitment/candidates/{id}/interview-rounds", get(candidate_interview_rounds))
        .route("/api/v1/recruitment/candidates/{id}/job-location", get(candidate_job_location))
        .route("/api/v1/recruitment/candidates/{id}/checklists", get(candidate_checklists))
        .route("/api/v1/recruitment/candidates/{id}/jobs", get(candidate_jobs))
        .route("/api/v1/recruitment/interviews/kanban", get(interview_kanban))
        .route("/api/v1/recruitment/offers/kanban", get(offer_kanban))
        .route("/api/v1/recruitment/offers/download/{id}", get(offer_letter_download))
        .route("/api/v1/recruitment/offer-letter/download/{id}", get(offer_letter_download))
        .route("/api/v1/recruitment/candidates/{id}/update-status", patch(candidate_status))
        .route("/api/v1/recruitment/interviews/{id}/update-status", patch(interview_status))
        .route("/api/v1/recruitment/offers/{id}/update-status", patch(offer_status))
        .route("/api/v1/recruitment/offers/{id}/approval-status", post(offer_approval))
        .route("/api/v1/recruitment/offers/{id}/send-email", post(offer_send_email))
        .route("/api/v1/recruitment/offers/{id}/convert-to-employee", post(offer_convert_to_employee))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), require_auth));
    let public = Router::new()
        .route("/api/v1/recruitment/{slug}/careers/jobs", get(public_jobs))
        .route("/api/v1/recruitment/{slug}/careers/jobs/{id}", get(public_job_show))
        .route("/api/v1/recruitment/{slug}/careers/jobs/{id}/apply", get(public_job_apply_info).post(public_job_submit_application))
        .route("/api/v1/recruitment/{slug}/careers/jobs/{id}/terms", get(public_job_terms))
        .route("/api/v1/recruitment/{slug}/careers/application-success", get(public_application_success_bare))
        .route("/api/v1/recruitment/{slug}/careers/application-success/{tracking_id}", get(public_application_success))
        .route("/api/v1/recruitment/{slug}/careers/track", get(public_tracking_form))
        .route("/api/v1/recruitment/{slug}/careers/track/verify", post(public_tracking_verify))
        .route("/api/v1/recruitment/{slug}/careers/track/{tracking_id}", get(public_tracking_details))
        .route("/api/v1/recruitment/{slug}/careers/offers/{offer_id}/respond", post(public_offer_respond));
    protected.with_state(state.clone()).merge(public.with_state(state))
}
