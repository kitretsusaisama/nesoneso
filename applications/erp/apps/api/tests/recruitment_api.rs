mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "approve-offers", "convert-offers-to-employees", "create-candidate-assessments",
    "create-candidate-onboardings", "create-candidate-sources", "create-candidates",
    "create-checklist-items", "create-custom-questions", "create-interview-feedbacks",
    "create-interview-rounds", "create-interview-types", "create-interviews", "create-job-locations",
    "create-job-postings", "create-job-types", "create-offers", "create-onboarding-checklists",
    "create-recruitment-settings", "delete-candidate-assessments", "delete-candidate-onboardings",
    "delete-candidate-sources", "delete-candidates", "delete-checklist-items", "delete-custom-questions",
    "delete-interview-feedbacks", "delete-interview-rounds", "delete-interview-types", "delete-interviews",
    "delete-job-locations", "delete-job-postings", "delete-job-types", "delete-offers",
    "delete-onboarding-checklists", "delete-recruitment-settings", "edit-candidate-assessments",
    "edit-candidate-onboardings", "edit-candidate-sources", "edit-candidates", "edit-checklist-items",
    "edit-custom-questions", "edit-interview-feedbacks", "edit-interview-rounds", "edit-interview-types",
    "edit-interviews", "edit-job-locations", "edit-job-postings", "edit-job-types", "edit-offers",
    "edit-onboarding-checklists", "edit-recruitment-settings", "manage-candidate-assessments",
    "manage-candidate-onboardings", "manage-candidate-sources", "manage-candidates",
    "manage-checklist-items", "manage-custom-questions", "manage-interview-feedbacks",
    "manage-interview-rounds", "manage-interview-types", "manage-interviews", "manage-job-locations",
    "manage-job-postings", "manage-job-types", "manage-offers", "manage-onboarding-checklists",
    "manage-recruitment-brand-settings", "manage-recruitment-dashboard", "manage-recruitment-settings",
    "publish-job-postings", "send-offer-emails",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar("INSERT INTO users (name, email, password, \"type\") VALUES ($1, $2, $3, 'company') RETURNING id")
        .bind(email).bind(email).bind(hash).fetch_one(pool).await.unwrap();
    let role_id: i64 = sqlx::query_scalar("INSERT INTO roles (name, label, guard_name, editable) VALUES ($1, $1, 'web', true) RETURNING id")
        .bind(role).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ($1, 'App\\Models\\User', $2)").bind(role_id).bind(user_id).execute(pool).await.unwrap();
    for perm in perms {
        let perm_id: i64 = sqlx::query_scalar("INSERT INTO permissions (add_on, module, label, name, guard_name) VALUES ('Test', 'test', $1, $1, 'web') ON CONFLICT (name, guard_name) DO UPDATE SET label = EXCLUDED.label RETURNING id").bind(perm).fetch_one(pool).await.unwrap();
        sqlx::query("INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING").bind(perm_id).bind(role_id).execute(pool).await.unwrap();
    }
    user_id
}
async fn send(app: Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(req).await.unwrap(); let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}
async fn login(app: &Router, email: &str) -> String {
    let req = Request::builder().method("POST").uri("/api/v1/auth/login").header("content-type", "application/json")
        .body(Body::from(json!({"email": email, "password": "password123"}).to_string())).unwrap();
    let response = app.clone().oneshot(req).await.unwrap(); assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    body["data"]["token"].as_str().unwrap().to_string()
}
fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri).header("authorization", format!("Bearer {token}"));
    if body.is_some() { b = b.header("content-type", "application/json"); }
    b.body(body.map_or_else(Body::empty, |v| Body::from(v.to_string()))).unwrap()
}
fn public(method: &str, uri: &str) -> Request<Body> {
    Request::builder().method(method).uri(uri).body(Body::empty()).unwrap()
}
fn public_post(uri: &str, body: Value) -> Request<Body> {
    Request::builder().method("POST").uri(uri).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()
}
async fn ok(app: Router, req: Request<Body>, label: &str) -> Value {
    let (status, body) = send(app, req).await; assert_eq!(status, StatusCode::OK, "{label}: {body}"); body
}

#[tokio::test]
async fn recruitment_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "recruit-admin@example.test", "recruit-admin", PERMISSIONS).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()));
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let token = login(&app, "recruit-admin@example.test").await;
    let app = || app.clone();
    sqlx::query("UPDATE users SET slug = 'acme' WHERE id = $1").bind(admin_id).execute(&db.pool).await.unwrap();

    let dash = ok(app(), authed("GET", "/api/v1/dashboard/recruitment", &token, None), "dashboard").await;
    assert_eq!(dash["data"]["job_postings"], 0);
    let settings = ok(app(), authed("POST", "/api/v1/recruitment/settings", &token, Some(json!({"settings": {"career_prefix": "careers", "offer_letter_template": "default"}}))), "settings update").await;
    assert_eq!(settings["data"].as_array().unwrap().len(), 2);
    let settings_get = ok(app(), authed("GET", "/api/v1/recruitment/settings", &token, None), "settings get").await;
    assert_eq!(settings_get["data"].as_array().unwrap().len(), 2);

    // Split settings sections.
    let seo = ok(app(), authed("GET", "/api/v1/recruitment/seo-settings", &token, None), "seo get").await;
    assert_eq!(seo["data"]["settings"]["metaTitle"], "");
    ok(app(), authed("POST", "/api/v1/recruitment/seo-settings", &token, Some(json!({
        "settings": {"metaTitle": "Acme Careers", "metaDescription": "Find jobs", "metaKeywords": "jobs", "metaImage": "/logo.png"}
    }))), "seo update").await;
    let seo = ok(app(), authed("GET", "/api/v1/recruitment/seo-settings", &token, None), "seo get 2").await;
    assert_eq!(seo["data"]["settings"]["metaTitle"], "Acme Careers");
    ok(app(), authed("POST", "/api/v1/recruitment/about-company", &token, Some(json!({
        "settings": {"ourMission": "Ship it", "companySize": "50", "industry": "Software"}
    }))), "about company update").await;
    let about = ok(app(), authed("GET", "/api/v1/recruitment/about-company", &token, None), "about company get").await;
    assert_eq!(about["data"]["settings"]["industry"], "Software");
    ok(app(), authed("POST", "/api/v1/recruitment/application-tips", &token, Some(json!({
        "settings": {"tips": [{"title": "Bring your CV"}]}
    }))), "application tips update").await;
    let tips = ok(app(), authed("GET", "/api/v1/recruitment/application-tips", &token, None), "application tips get").await;
    assert_eq!(tips["data"]["settings"]["tips"][0]["title"], "Bring your CV");
    ok(app(), authed("POST", "/api/v1/recruitment/custom-domain", &token, Some(json!({
        "custom_domain": "https://Careers.Example.Test/"
    }))), "custom domain update").await;
    let domain = ok(app(), authed("GET", "/api/v1/recruitment/custom-domain", &token, None), "custom domain get").await;
    assert_eq!(domain["data"]["customDomain"], "careers.example.test");
    ok(app(), authed("POST", "/api/v1/recruitment/need-help", &token, Some(json!({
        "settings": {"description": "We are here", "email": "help@example.test", "phone": "555-0100"}
    }))), "need help update").await;
    let help = ok(app(), authed("GET", "/api/v1/recruitment/need-help", &token, None), "need help get").await;
    assert_eq!(help["data"]["settings"]["email"], "help@example.test");
    ok(app(), authed("POST", "/api/v1/recruitment/tracking-faq", &token, Some(json!({
        "settings": {"faqs": [{"question": "How?", "answer": "Track it"}]}
    }))), "tracking faq update").await;
    let faq = ok(app(), authed("GET", "/api/v1/recruitment/tracking-faq", &token, None), "tracking faq get").await;
    assert_eq!(faq["data"]["settings"]["faqs"][0]["answer"], "Track it");
    ok(app(), authed("POST", "/api/v1/recruitment/offer-letter-template", &token, Some(json!({
        "settings": {"templates": {"en": "Hello {applicant_name}"}}
    }))), "offer letter template update").await;
    let template = ok(app(), authed("GET", "/api/v1/recruitment/offer-letter-template", &token, None), "offer letter template get").await;
    assert_eq!(template["data"]["settings"]["templates"]["en"], "Hello {applicant_name}");
    assert_eq!(template["data"]["settings"]["languages"]["en"]["name"], "English");
    let placeholders = ok(app(), authed("GET", "/api/v1/recruitment/offer-letter-placeholders", &token, None), "offer letter placeholders").await;
    assert_eq!(placeholders["data"]["placeholders"]["{applicant_name}"], "Applicant Name");

    let jt = ok(app(), authed("POST", "/api/v1/recruitment/job-types", &token, Some(json!({"name": "Full Time", "is_active": true, "description": "Permanent"}))), "job type").await;
    let jt_id = jt["data"]["id"].as_i64().unwrap();
    let src = ok(app(), authed("POST", "/api/v1/recruitment/candidate-sources", &token, Some(json!({"name": "LinkedIn", "is_active": true}))), "candidate source").await;
    let src_id = src["data"]["id"].as_i64().unwrap();
    let itype = ok(app(), authed("POST", "/api/v1/recruitment/interview-types", &token, Some(json!({"name": "Technical", "is_active": true}))), "interview type").await;
    let itype_id = itype["data"]["id"].as_i64().unwrap();
    let loc = ok(app(), authed("POST", "/api/v1/recruitment/job-locations", &token, Some(json!({"name": "Remote", "remote_work": true, "status": true, "city": "Anywhere"}))), "job location").await;
    let loc_id = loc["data"]["id"].as_i64().unwrap();
    let q = ok(app(), authed("POST", "/api/v1/recruitment/custom-questions", &token, Some(json!({"question": "Notice period?", "type": "text", "is_active": true, "is_required": false, "sort_order": 1}))), "custom question").await;
    assert!(q["data"]["id"].as_i64().unwrap() > 0);

    let job = ok(app(), authed("POST", "/api/v1/recruitment/job-postings", &token, Some(json!({
        "title": "Rust Engineer", "code": "JOB-001", "posting_code": "RUST-2026",
        "job_type_id": jt_id, "location_id": loc_id, "branch_id": null,
        "priority": "High", "status": "active", "job_application": "existing",
        "is_featured": false, "is_published": false, "show_terms_condition": false,
        "description": "Build ERP", "requirements": "Rust, SQL", "benefits": "Health",
        "skills": "Rust", "min_salary": 50000, "max_salary": 80000, "position": 1,
        "publish_date": "2026-12-01", "application_deadline": "2027-01-15"
    }))), "job posting").await;
    let job_id = job["data"]["id"].as_i64().unwrap();
    let pub_toggle = ok(app(), authed("POST", &format!("/api/v1/recruitment/job-postings/{job_id}/toggle-publish"), &token, None), "toggle publish").await;
    assert_eq!(pub_toggle["data"]["is_published"], true);
    ok(app(), authed("PATCH", &format!("/api/v1/recruitment/job-postings/{job_id}/update-status"), &token, Some(json!({"status": "open"}))), "job status").await;
    let public_jobs = ok(app(), public("GET", "/api/v1/recruitment/acme/careers/jobs"), "public jobs").await;
    assert_eq!(public_jobs["data"].as_array().unwrap().len(), 1);
    ok(app(), public("GET", &format!("/api/v1/recruitment/acme/careers/jobs/{job_id}")), "public job show").await;
    let apply_info = ok(app(), public("GET", &format!("/api/v1/recruitment/acme/careers/jobs/{job_id}/apply")), "public job apply info").await;
    assert_eq!(apply_info["data"]["job"]["id"], job_id);
    let terms = ok(app(), public("GET", &format!("/api/v1/recruitment/acme/careers/jobs/{job_id}/terms")), "public job terms").await;
    assert!(terms["data"].get("terms_condition").is_some());
    let apply_body = json!({
        "name": "Grace Hopper", "email": "grace.public@example.test", "phone": "555-0111",
        "experienceYears": 8, "currentCompany": "Navy", "skills": "Rust, SQL", "custom_question_1": "Immediate"
    });
    let applied = ok(app(), public_post(&format!("/api/v1/recruitment/acme/careers/jobs/{job_id}/apply"), apply_body), "public apply").await;
    let tracking_id = applied["data"]["tracking_id"].as_str().unwrap().to_string();
    assert!(tracking_id.starts_with("TRK"));
    assert_eq!(applied["data"]["candidate"]["tracking_id"], tracking_id);
    let success = ok(app(), public("GET", &format!("/api/v1/recruitment/acme/careers/application-success/{tracking_id}")), "application success").await;
    assert_eq!(success["data"]["application_data"]["tracking_id"], tracking_id);
    let verify = ok(app(), public_post("/api/v1/recruitment/acme/careers/track/verify", json!({"tracking_id": tracking_id, "email": "grace.public@example.test"})), "tracking verify").await;
    assert_eq!(verify["data"]["candidate"]["email"], "grace.public@example.test");
    let details = ok(app(), public("GET", &format!("/api/v1/recruitment/acme/careers/track/{tracking_id}")), "tracking details").await;
    assert_eq!(details["data"]["tracking_id"], tracking_id);
    ok(app(), public("GET", "/api/v1/recruitment/acme/careers/track"), "tracking form").await;
    ok(app(), public("GET", "/api/v1/recruitment/acme/careers/application-success"), "application success bare").await;

    let candidate = ok(app(), authed("POST", "/api/v1/recruitment/candidates", &token, Some(json!({
        "first_name": "Linus", "last_name": "Torvalds", "email": "linus@example.test",
        "status": "applied", "job_id": job_id, "source_id": src_id, "phone": "555-0102",
        "application_date": "2026-12-05", "experience_years": 10, "current_salary": 60000, "expected_salary": 75000
    }))), "candidate").await;
    let candidate_id = candidate["data"]["id"].as_i64().unwrap();
    ok(app(), authed("PATCH", &format!("/api/v1/recruitment/candidates/{candidate_id}/update-status"), &token, Some(json!({"status": "interview"}))), "candidate status").await;

    let round = ok(app(), authed("POST", "/api/v1/recruitment/interview-rounds", &token, Some(json!({"name": "Round 1", "job_id": job_id, "sequence_number": 1, "status": "active", "description": "Technical screen"}))), "interview round").await;
    let round_id = round["data"]["id"].as_i64().unwrap();
    let interview = ok(app(), authed("POST", "/api/v1/recruitment/interviews", &token, Some(json!({
        "candidate_id": candidate_id, "job_id": job_id, "round_id": round_id,
        "interview_type_id": itype_id, "scheduled_date": "2026-12-10", "scheduled_time": "10:00",
        "duration": 60, "location": "Room A", "meeting_link": "https://meet.example.test/abc",
        "interviewer_ids": [admin_id], "feedback_submitted": false, "status": "scheduled"
    }))), "interview").await;
    let interview_id = interview["data"]["id"].as_i64().unwrap();
    ok(app(), authed("PATCH", &format!("/api/v1/recruitment/interviews/{interview_id}/update-status"), &token, Some(json!({"status": "completed"}))), "interview status").await;
    let fb = ok(app(), authed("POST", "/api/v1/recruitment/interview-feedbacks", &token, Some(json!({
        "interview_id": interview_id, "interviewer_id": admin_id, "technical_rating": 5,
        "communication_rating": 4, "cultural_fit_rating": 4, "overall_rating": 5,
        "strengths": "Deep systems knowledge", "weaknesses": "Limited frontend", "recommendation": "hire",
        "comments": "Strong candidate"
    }))), "interview feedback").await;
    assert!(fb["data"]["id"].as_i64().unwrap() > 0);
    let assess = ok(app(), authed("POST", "/api/v1/recruitment/candidate-assessments", &token, Some(json!({
        "candidate_id": candidate_id, "assessment_name": "Coding Test", "assessment_date": "2026-12-08",
        "score": 85, "max_score": 100, "pass_fail_status": "pass", "conducted_by": admin_id, "comments": "Solid"
    }))), "assessment").await;
    assert!(assess["data"]["id"].as_i64().unwrap() > 0);

    let offer = ok(app(), authed("POST", "/api/v1/recruitment/offers", &token, Some(json!({
        "candidate_id": candidate_id, "job_id": job_id, "position": "Rust Engineer",
        "salary": 75000, "bonus": 5000, "benefits": "Health",
        "offer_date": "2026-12-12", "start_date": "2027-01-05", "expiration_date": "2026-12-25",
        "approval_status": "pending", "status": "pending", "converted_to_employee": false
    }))), "offer").await;
    let offer_id = offer["data"]["id"].as_i64().unwrap();
    let post_settings = ok(app(), authed("GET", &format!("/api/v1/recruitment/job-postings/{job_id}/settings"), &token, None), "job posting settings").await;
    assert!(post_settings["data"]["applicant"].is_array());
    let post_questions = ok(app(), authed("GET", &format!("/api/v1/recruitment/job-postings/{job_id}/custom-questions"), &token, None), "job posting custom questions").await;
    assert!(post_questions["data"].is_array());
    let cand_kanban = ok(app(), authed("GET", "/api/v1/recruitment/candidates/kanban", &token, None), "candidate kanban").await;
    assert!(cand_kanban["data"].as_array().unwrap().iter().any(|c| c["id"] == candidate_id));
    let int_kanban = ok(app(), authed("GET", "/api/v1/recruitment/interviews/kanban", &token, None), "interview kanban").await;
    assert!(int_kanban["data"].as_array().unwrap().iter().any(|i| i["id"] == interview_id));
    let off_kanban = ok(app(), authed("GET", "/api/v1/recruitment/offers/kanban", &token, None), "offer kanban").await;
    assert!(off_kanban["data"].as_array().unwrap().iter().any(|o| o["id"] == offer_id));
    let cand_location = ok(app(), authed("GET", &format!("/api/v1/recruitment/candidates/{candidate_id}/job-location"), &token, None), "candidate job location").await;
    assert_eq!(cand_location["data"]["remote_work"], true);
    let cand_rounds = ok(app(), authed("GET", &format!("/api/v1/recruitment/candidates/{candidate_id}/interview-rounds"), &token, None), "candidate interview rounds").await;
    assert!(cand_rounds["data"].as_array().unwrap().iter().any(|r| r["id"] == round_id));
    let cand_jobs = ok(app(), authed("GET", &format!("/api/v1/recruitment/candidates/{candidate_id}/jobs"), &token, None), "candidate jobs").await;
    assert_eq!(cand_jobs["data"]["id"], job_id);
    let download = ok(app(), authed("GET", &format!("/api/v1/recruitment/offers/download/{offer_id}"), &token, None), "offer download").await;
    assert!(download["data"]["template_content"].as_str().unwrap().contains("Linus"));
    ok(app(), authed("GET", &format!("/api/v1/recruitment/offer-letter/download/{offer_id}"), &token, None), "offer letter download alias").await;
    let approved = ok(app(), authed("POST", &format!("/api/v1/recruitment/offers/{offer_id}/approval-status"), &token, Some(json!({"approval_status": "approved"}))), "offer approval").await;
    assert_eq!(approved["data"]["approval_status"], "approved");
    ok(app(), authed("POST", &format!("/api/v1/recruitment/offers/{offer_id}/send-email"), &token, None), "offer send email").await;
    let converted = ok(app(), authed("POST", &format!("/api/v1/recruitment/offers/{offer_id}/convert-to-employee"), &token, None), "offer convert").await;
    let emp_id = converted["data"]["employee_id"].as_i64().unwrap();
    let responded = ok(app(), public_post(&format!("/api/v1/recruitment/acme/careers/offers/{offer_id}/respond"), json!({"status": "2"})), "offer respond").await;
    assert_eq!(responded["data"]["offer"]["status"], "2");
    assert_eq!(responded["data"]["success"], true);
    let emp_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees WHERE id = $1 AND created_by = $2")
        .bind(emp_id).bind(admin_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(emp_count, 1);

    let checklist = ok(app(), authed("POST", "/api/v1/recruitment/onboarding-checklists", &token, Some(json!({"name": "Standard", "is_default": true, "status": true, "description": "Default onboarding"}))), "checklist").await;
    let checklist_id = checklist["data"]["id"].as_i64().unwrap();
    let checklists = ok(app(), authed("GET", &format!("/api/v1/recruitment/candidates/{candidate_id}/checklists"), &token, None), "candidate checklists").await;
    assert!(checklists["data"].as_array().unwrap().iter().any(|c| c["id"] == checklist_id));
    let item = ok(app(), authed("POST", "/api/v1/recruitment/checklist-items", &token, Some(json!({"checklist_id": checklist_id, "task_name": "Sign contract", "is_required": true, "status": true, "due_day": 1, "category": "HR"}))), "checklist item").await;
    assert!(item["data"]["id"].as_i64().unwrap() > 0);
    let onboarding = ok(app(), authed("POST", "/api/v1/recruitment/candidate-onboardings", &token, Some(json!({"candidate_id": candidate_id, "checklist_id": checklist_id, "start_date": "2027-01-05", "status": "Pending"}))), "candidate onboarding").await;
    assert_eq!(onboarding["data"]["status"], "Pending");

    let dash2 = ok(app(), authed("GET", "/api/v1/dashboard/recruitment", &token, None), "dashboard 2").await;
    assert_eq!(dash2["data"]["job_postings"], 1);
    assert_eq!(dash2["data"]["hired"], 1);

    db.cleanup().await;
}
