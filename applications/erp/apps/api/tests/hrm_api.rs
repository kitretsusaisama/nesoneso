mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use erp_core_platform::compat_pool::ErpTenantPool;
use erp_core_platform::state::ErpState;
use serde_json::{json, Value};
use tower::ServiceExt;

const PERMISSIONS: &[&str] = &[
    "clock-in", "clock-out", "create-acknowledgments", "create-allowance-types", "create-allowances",
    "create-announcement-categories", "create-announcements", "create-attendances", "create-award-types",
    "create-awards", "create-branches", "create-complaint-types", "create-complaints",
    "create-deduction-types", "create-deductions", "create-departments", "create-designations",
    "create-document-categories", "create-employee-document-types", "create-employee-transfers",
    "create-employees", "create-event-types", "create-events", "create-holiday-types", "create-holidays",
    "create-hrm-documents", "create-ip-restricts", "create-leave-applications", "create-leave-types",
    "create-loan-types", "create-loans", "create-overtimes", "create-payrolls", "create-promotions",
    "create-resignations", "create-shifts", "create-termination-types", "create-terminations",
    "create-warning-types", "create-warnings", "delete-acknowledgments", "delete-allowance-types",
    "delete-allowances", "delete-announcement-categories", "delete-announcements", "delete-attendances",
    "delete-award-types", "delete-awards", "delete-branches", "delete-complaint-types", "delete-complaints",
    "delete-deduction-types", "delete-deductions", "delete-departments", "delete-designations",
    "delete-document-categories", "delete-employee-document-types", "delete-employee-transfers",
    "delete-employees", "delete-event-types", "delete-events", "delete-holiday-types", "delete-holidays",
    "delete-hrm-documents", "delete-ip-restricts", "delete-leave-applications", "delete-leave-types",
    "delete-loan-types", "delete-loans", "delete-overtimes", "delete-payrolls", "delete-payslip",
    "delete-promotions", "delete-resignations", "delete-shifts", "delete-termination-types",
    "delete-terminations", "delete-warning-types", "delete-warnings", "download-payslip",
    "edit-acknowledgments", "edit-allowance-types", "edit-allowances", "edit-announcement-categories",
    "edit-announcements", "edit-attendances", "edit-award-types", "edit-awards", "edit-branches",
    "edit-complaint-types", "edit-complaints", "edit-deduction-types", "edit-deductions", "edit-departments",
    "edit-designations", "edit-document-categories", "edit-employee-document-types",
    "edit-employee-transfers", "edit-employees", "edit-event-types", "edit-events", "edit-holiday-types",
    "edit-holidays", "edit-hrm-documents", "edit-ip-restricts", "edit-leave-applications",
    "edit-leave-types", "edit-loan-types", "edit-loans", "edit-overtimes", "edit-payrolls",
    "edit-promotions", "edit-resignations", "edit-set-salary", "edit-shifts", "edit-termination-types",
    "edit-terminations", "edit-warning-types", "edit-warnings", "edit-working-days",
    "manage-acknowledgment-status", "manage-acknowledgments", "manage-allowance-types", "manage-allowances",
    "manage-announcement-categories", "manage-announcements", "manage-announcements-status",
    "manage-any-leave-balance", "manage-attendances", "manage-award-types", "manage-awards",
    "manage-branches", "manage-complaint-status", "manage-complaint-types", "manage-complaints",
    "manage-deduction-types", "manage-deductions", "manage-departments", "manage-designations",
    "manage-document-categories", "manage-employee-document-types", "manage-employee-transfers",
    "manage-employee-transfers-status", "manage-employees", "manage-event-status", "manage-event-types",
    "manage-events", "manage-holiday-types", "manage-holidays", "manage-hrm-dashboard",
    "manage-hrm-documents", "manage-hrm-documents-status", "manage-ip-restricts",
    "manage-leave-applications", "manage-leave-balance", "manage-leave-status", "manage-leave-types",
    "manage-loan-types", "manage-loans", "manage-overtimes", "manage-own-leave-balance", "manage-payrolls",
    "manage-promotions", "manage-promotions-status", "manage-resignation-status", "manage-resignations",
    "manage-set-salary", "manage-shifts", "manage-termination-status", "manage-termination-types",
    "manage-terminations", "manage-warning-response", "manage-warning-types", "manage-warnings",
    "manage-working-days", "pay-payslip", "run-payrolls", "view-leave_types", "view-payrolls",
    "view-set-salary",
];

async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str, perms: &[&str]) -> i64 {
    let hash = bcrypt::hash("password123", 4).unwrap();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, password, \"type\") VALUES ($1, $2, $3, 'company') RETURNING id",
    )
    .bind(email)
    .bind(email)
    .bind(hash)
    .fetch_one(pool)
    .await
    .unwrap();
    let role_id: i64 = sqlx::query_scalar(
        "INSERT INTO roles (name, label, guard_name, editable) VALUES ($1, $1, 'web', true) RETURNING id",
    )
    .bind(role)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ($1, 'App\\Models\\User', $2)",
    )
    .bind(role_id)
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
    for perm in perms {
        let perm_id: i64 = sqlx::query_scalar(
            "INSERT INTO permissions (add_on, module, label, name, guard_name) \
             VALUES ('Test', 'test', $1, $1, 'web') \
             ON CONFLICT (name, guard_name) DO UPDATE SET label = EXCLUDED.label RETURNING id",
        )
        .bind(perm)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO role_has_permissions (permission_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(perm_id)
        .bind(role_id)
        .execute(pool)
        .await
        .unwrap();
    }
    user_id
}

async fn send(app: Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn login(app: &Router, email: &str) -> String {
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"email": email, "password": "password123"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    body["data"]["token"].as_str().unwrap().to_string()
}

fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    builder
        .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
        .unwrap()
}

async fn ok(app: Router, req: Request<Body>, label: &str) -> Value {
    let (status, body) = send(app, req).await;
    assert_eq!(status, StatusCode::OK, "{label}: {body}");
    body
}

#[tokio::test]
async fn hrm_package_end_to_end() {
    let db = common::create_test_database().await.unwrap();
    db.migrate().await.unwrap();
    let admin_id = seed_user(&db.pool, "hrm-admin@example.test", "hrm-admin", PERMISSIONS).await;
    let manager_id = seed_user(&db.pool, "hrm-manager@example.test", "hrm-manager", &[]).await;
    let role = common::create_rls_role(&db.pool).await;
    let erp = ErpState::new(
        ErpTenantPool::from_pool(db.pool.clone()).with_app_role(role.clone()),
    );
    let app = erp_api::router(erp_api::ApiState::from_erp_state(erp));
    let admin_token = login(&app, "hrm-admin@example.test").await;
    let app = || app.clone();

    // Branches / departments / designations / shifts.
    let branch = ok(app(), authed("POST", "/api/v1/hrm/branches", &admin_token, Some(json!({"branch_name": "HQ"}))), "branch").await;
    let branch_id = branch["data"]["id"].as_i64().unwrap();
    let dept = ok(app(), authed("POST", "/api/v1/hrm/departments", &admin_token, Some(json!({"department_name": "Operations", "branch_id": branch_id}))), "department").await;
    let dept_id = dept["data"]["id"].as_i64().unwrap();
    let designation = ok(app(), authed("POST", "/api/v1/hrm/designations", &admin_token, Some(json!({"designation_name": "Manager", "branch_id": branch_id, "department_id": dept_id}))), "designation").await;
    let designation_id = designation["data"]["id"].as_i64().unwrap();
    let shift = ok(app(), authed("POST", "/api/v1/hrm/shifts", &admin_token, Some(json!({"shift_name": "Day"}))), "shift").await;
    let shift_id = shift["data"]["id"].as_i64().unwrap();

    // Employee linked to admin user (needed for clock-in and payroll).
    let employee = ok(app(), authed("POST", "/api/v1/hrm/employees", &admin_token, Some(json!({
        "employee_id": "EMP-001",
        "gender": "Male",
        "employment_type": "Full Time",
        "date_of_birth": "1990-05-01",
        "date_of_joining": "2025-01-01",
        "shift": shift_id,
        "user_id": admin_id,
        "branch_id": branch_id,
        "department_id": dept_id,
        "designation_id": designation_id,
        "basic_salary": 1000,
        "hours_per_day": 8,
        "days_per_week": 5,
        "rate_per_hour": 10
    }))), "employee").await;
    let employee_id = employee["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/employees", &admin_token, Some(json!({
        "employee_id": "EMP-002", "gender": "Female", "employment_type": "Part Time", "user_id": manager_id
    }))), "employee 2").await;

    let doc_type = ok(app(), authed("POST", "/api/v1/hrm/employee-document-types", &admin_token, Some(json!({"document_name": "National ID", "description": "Government ID"}))), "doc type").await;
    let doc_type_id = doc_type["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/employee-documents", &admin_token, Some(json!({"user_id": admin_id, "document_type_id": doc_type_id, "file_path": "/storage/id.pdf"}))), "employee document").await;

    // Awards.
    let award_type = ok(app(), authed("POST", "/api/v1/hrm/award-types", &admin_token, Some(json!({"name": "Star", "description": "Monthly star"}))), "award type").await;
    let award_type_id = award_type["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/awards", &admin_token, Some(json!({"employee_id": admin_id, "award_type_id": award_type_id, "award_date": "2026-12-01", "description": "Great work"}))), "award").await;

    // Promotion + status.
    let promotion = ok(app(), authed("POST", "/api/v1/hrm/promotions", &admin_token, Some(json!({"employee_id": admin_id, "previous_designation_id": designation_id, "current_branch_id": branch_id, "current_department_id": dept_id, "current_designation_id": designation_id, "effective_date": "2026-12-15", "reason": "Performance"}))), "promotion").await;
    let promo_id = promotion["data"]["id"].as_i64().unwrap();
    let approved = ok(app(), authed("PUT", &format!("/api/v1/hrm/promotions/{promo_id}/status"), &admin_token, Some(json!({"status": "approved"}))), "promotion status").await;
    assert_eq!(approved["data"]["status"], "approved");

    // Resignation + status path.
    let resignation = ok(app(), authed("POST", "/api/v1/hrm/resignations", &admin_token, Some(json!({"employee_id": admin_id, "last_working_date": "2027-01-31", "reason": "Relocation"}))), "resignation").await;
    let resign_id = resignation["data"]["id"].as_i64().unwrap();
    let accepted = ok(app(), authed("PUT", &format!("/api/v1/hrm/resignations/{resign_id}/status/accepted"), &admin_token, None), "resignation status").await;
    assert_eq!(accepted["data"]["status"], "accepted");

    // Termination types and terminations.
    let ttype = ok(app(), authed("POST", "/api/v1/hrm/termination-types", &admin_token, Some(json!({"termination_type": "Layoff"}))), "termination type").await;
    let ttype_id = ttype["data"]["id"].as_i64().unwrap();
    let termination = ok(app(), authed("POST", "/api/v1/hrm/terminations", &admin_token, Some(json!({"employee_id": admin_id, "termination_type_id": ttype_id, "notice_date": "2026-12-01", "termination_date": "2026-12-31", "reason": "Restructure"}))), "termination").await;
    let termination_id = termination["data"]["id"].as_i64().unwrap();
    ok(app(), authed("PUT", &format!("/api/v1/hrm/terminations/{termination_id}/status"), &admin_token, Some(json!({"status": "approved"}))), "termination status").await;

    // Warnings.
    let wtype = ok(app(), authed("POST", "/api/v1/hrm/warning-types", &admin_token, Some(json!({"warning_type_name": "Attendance"}))), "warning type").await;
    let wtype_id = wtype["data"]["id"].as_i64().unwrap();
    let warning = ok(app(), authed("POST", "/api/v1/hrm/warnings", &admin_token, Some(json!({"employee_id": admin_id, "warning_type_id": wtype_id, "subject": "Late", "severity": "low", "warning_date": "2026-12-02", "description": "Late arrival"}))), "warning").await;
    let warning_id = warning["data"]["id"].as_i64().unwrap();
    let warned = ok(app(), authed("PUT", &format!("/api/v1/hrm/warnings/{warning_id}/response"), &admin_token, Some(json!({"warning_status": "approved", "employee_response": "Noted"}))), "warning response").await;
    assert_eq!(warned["data"]["employee_response"], "Noted");

    // Complaints.
    let ctype = ok(app(), authed("POST", "/api/v1/hrm/complaint-types", &admin_token, Some(json!({"complaint_type": "Harassment"}))), "complaint type").await;
    let ctype_id = ctype["data"]["id"].as_i64().unwrap();
    let complaint = ok(app(), authed("POST", "/api/v1/hrm/complaints", &admin_token, Some(json!({"employee_id": admin_id, "complaint_type_id": ctype_id, "subject": "Issue", "description": "Details", "complaint_date": "2026-12-03"}))), "complaint").await;
    let complaint_id = complaint["data"]["id"].as_i64().unwrap();
    let resolved = ok(app(), authed("PUT", &format!("/api/v1/hrm/complaints/{complaint_id}/status"), &admin_token, Some(json!({"status": "resolved"}))), "complaint status").await;
    assert_eq!(resolved["data"]["status"], "resolved");

    // Employee transfer updates employee branch on approval.
    let branch2 = ok(app(), authed("POST", "/api/v1/hrm/branches", &admin_token, Some(json!({"branch_name": "Branch 2"}))), "branch 2").await;
    let branch2_id = branch2["data"]["id"].as_i64().unwrap();
    let transfer = ok(app(), authed("POST", "/api/v1/hrm/employee-transfers", &admin_token, Some(json!({"employee_id": admin_id, "from_branch_id": branch_id, "to_branch_id": branch2_id, "to_department_id": dept_id, "to_designation_id": designation_id, "effective_date": "2026-12-20", "reason": "Expansion"}))), "transfer").await;
    let transfer_id = transfer["data"]["id"].as_i64().unwrap();
    let approved_transfer = ok(app(), authed("PUT", &format!("/api/v1/hrm/employee-transfers/{transfer_id}/status"), &admin_token, Some(json!({"status": "approved"}))), "transfer status").await;
    assert_eq!(approved_transfer["data"]["status"], "approved");
    let emp_branch: i64 = sqlx::query_scalar("SELECT branch_id FROM employees WHERE id = $1")
        .bind(employee_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(emp_branch, branch2_id);

    // Holidays.
    let htype = ok(app(), authed("POST", "/api/v1/hrm/holiday-types", &admin_token, Some(json!({"holiday_type": "Public"}))), "holiday type").await;
    let htype_id = htype["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/holidays", &admin_token, Some(json!({"name": "New Year", "start_date": "2027-01-01", "end_date": "2027-01-01", "holiday_type_id": htype_id, "description": "NY", "is_paid": true}))), "holiday").await;

    // HR documents and acknowledgment.
    let dcat = ok(app(), authed("POST", "/api/v1/hrm/document-categories", &admin_token, Some(json!({"document_type": "Policy", "status": true}))), "doc category").await;
    let dcat_id = dcat["data"]["id"].as_i64().unwrap();
    let hdoc = ok(app(), authed("POST", "/api/v1/hrm/documents", &admin_token, Some(json!({"title": "Handbook", "description": "Employee handbook", "document_category_id": dcat_id, "document": "/storage/handbook.pdf", "uploaded_by": admin_id}))), "hrm doc").await;
    let hdoc_id = hdoc["data"]["id"].as_i64().unwrap();
    let doc_status = ok(app(), authed("PUT", &format!("/api/v1/hrm/documents/{hdoc_id}/status"), &admin_token, Some(json!({"status": "approve"}))), "doc status").await;
    assert_eq!(doc_status["data"]["status"], "approve");
    let ack = ok(app(), authed("POST", "/api/v1/hrm/acknowledgments", &admin_token, Some(json!({"employee_id": admin_id, "document_id": hdoc_id, "acknowledgment_note": "Read"}))), "ack").await;
    let ack_id = ack["data"]["id"].as_i64().unwrap();
    let acked = ok(app(), authed("PUT", &format!("/api/v1/hrm/acknowledgments/{ack_id}/status"), &admin_token, Some(json!({"status": "acknowledged"}))), "ack status").await;
    assert_eq!(acked["data"]["status"], "acknowledged");

    // Announcements.
    let acat = ok(app(), authed("POST", "/api/v1/hrm/announcement-categories", &admin_token, Some(json!({"announcement_category": "General"}))), "announcement category").await;
    let acat_id = acat["data"]["id"].as_i64().unwrap();
    let announcement = ok(app(), authed("POST", "/api/v1/hrm/announcements", &admin_token, Some(json!({"title": "Town Hall", "announcement_category_id": acat_id, "start_date": "2026-12-10", "end_date": "2026-12-20", "priority": "high", "description": "All hands"}))), "announcement").await;
    let announcement_id = announcement["data"]["id"].as_i64().unwrap();
    let announced = ok(app(), authed("PUT", &format!("/api/v1/hrm/announcements/{announcement_id}/status"), &admin_token, Some(json!({"status": "active"}))), "announcement status").await;
    assert_eq!(announced["data"]["status"], "active");

    // Events.
    let etype = ok(app(), authed("POST", "/api/v1/hrm/event-types", &admin_token, Some(json!({"event_type": "Meeting"}))), "event type").await;
    let etype_id = etype["data"]["id"].as_i64().unwrap();
    let event = ok(app(), authed("POST", "/api/v1/hrm/events", &admin_token, Some(json!({"title": "Planning", "event_type_id": etype_id, "start_date": "2026-12-11", "end_date": "2026-12-11", "location": "Room A", "description": "Plan"}))), "event").await;
    let event_id = event["data"]["id"].as_i64().unwrap();
    let event_status = ok(app(), authed("PUT", &format!("/api/v1/hrm/events/{event_id}/status-update"), &admin_token, Some(json!({"status": "approved"}))), "event status").await;
    assert_eq!(event_status["data"]["status"], "approved");

    // Working days.
    let wdays = ok(app(), authed("PUT", "/api/v1/hrm/working-days", &admin_token, Some(json!({"working_days": ["monday","tuesday","wednesday","thursday","friday"]}))), "working days update").await;
    assert_eq!(wdays["data"]["working_days"].as_array().unwrap().len(), 5);
    let wdays_get = ok(app(), authed("GET", "/api/v1/hrm/working-days", &admin_token, None), "working days get").await;
    assert_eq!(wdays_get["data"]["working_days"].as_array().unwrap().len(), 5);

    // Leave types / applications / balance.
    let ltype = ok(app(), authed("POST", "/api/v1/hrm/leave-types", &admin_token, Some(json!({"name": "Annual", "description": "Vacation", "max_days_per_year": 20, "is_paid": true, "color": "#00AAFF"}))), "leave type").await;
    let ltype_id = ltype["data"]["id"].as_i64().unwrap();
    let leave = ok(app(), authed("POST", "/api/v1/hrm/leave-applications", &admin_token, Some(json!({"employee_id": admin_id, "leave_type_id": ltype_id, "start_date": "2026-12-10", "end_date": "2026-12-11", "total_days": 2, "reason": "Family trip"}))), "leave application").await;
    let leave_id = leave["data"]["id"].as_i64().unwrap();
    let leave_status = ok(app(), authed("PUT", &format!("/api/v1/hrm/leave-applications/{leave_id}/status"), &admin_token, Some(json!({"status": "approved", "approver_comment": "Enjoy"}))), "leave status").await;
    assert_eq!(leave_status["data"]["status"], "approved");
    let balance = ok(app(), authed("GET", "/api/v1/hrm/leave-balance", &admin_token, None), "leave balance").await;
    assert!(!balance["data"].as_array().unwrap().is_empty());

    // Attendance CRUD + clock in/out.
    let att = ok(app(), authed("POST", "/api/v1/hrm/attendances", &admin_token, Some(json!({"employee_id": admin_id, "shift_id": shift_id, "date": "2026-12-01", "clock_in": "2026-12-01 09:00:00", "clock_out": "2026-12-01 17:00:00", "break_hour": 1, "status": "present"}))), "attendance").await;
    assert!(att["data"]["id"].as_i64().unwrap() > 0);
    ok(app(), authed("POST", "/api/v1/hrm/attendances/clock-in", &admin_token, None), "clock in").await;
    let clock_status = ok(app(), authed("GET", "/api/v1/hrm/attendances/clock-status", &admin_token, None), "clock status").await;
    assert_eq!(clock_status["data"]["is_clocked_in"], true);
    ok(app(), authed("POST", "/api/v1/hrm/attendances/clock-out", &admin_token, None), "clock out").await;

    // Salary components + set salary.
    let atype = ok(app(), authed("POST", "/api/v1/hrm/allowance-types", &admin_token, Some(json!({"name": "Transport", "description": "Commute"}))), "allowance type").await;
    let atype_id = atype["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/allowances", &admin_token, Some(json!({"employee_id": admin_id, "allowance_type_id": atype_id, "type": "fixed", "amount": 100}))), "allowance").await;
    let dtype = ok(app(), authed("POST", "/api/v1/hrm/deduction-types", &admin_token, Some(json!({"name": "Tax", "description": "Tax"}))), "deduction type").await;
    let dtype_id = dtype["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/deductions", &admin_token, Some(json!({"employee_id": admin_id, "deduction_type_id": dtype_id, "type": "fixed", "amount": 50}))), "deduction").await;
    let lntype = ok(app(), authed("POST", "/api/v1/hrm/loan-types", &admin_token, Some(json!({"name": "Advance", "description": "Salary advance"}))), "loan type").await;
    let lntype_id = lntype["data"]["id"].as_i64().unwrap();
    ok(app(), authed("POST", "/api/v1/hrm/loans", &admin_token, Some(json!({"title": "Advance", "employee_id": admin_id, "loan_type_id": lntype_id, "type": "fixed", "amount": 25, "start_date": "2026-12-01", "end_date": "2026-12-31", "reason": "Emergency"}))), "loan").await;
    ok(app(), authed("POST", "/api/v1/hrm/overtimes", &admin_token, Some(json!({"title": "OT", "employee_id": admin_id, "total_days": 1, "hours": 2, "rate": 20, "start_date": "2026-12-01", "end_date": "2026-12-01", "notes": "Release"}))), "overtime").await;
    let salary_show = ok(app(), authed("GET", &format!("/api/v1/hrm/set-salary/{employee_id}"), &admin_token, None), "set salary show").await;
    assert_eq!(salary_show["data"]["allowances"].as_array().unwrap().len(), 1);
    let salary_update = ok(app(), authed("PUT", &format!("/api/v1/hrm/set-salary/{employee_id}"), &admin_token, Some(json!({"basic_salary": 1200}))), "set salary update").await;
    assert_eq!(salary_update["data"]["basic_salary"], 1200.0);

    // Payroll run + payslip lifecycle.
    let payroll = ok(app(), authed("POST", "/api/v1/hrm/payrolls", &admin_token, Some(json!({"title": "December 2026", "payroll_frequency": "monthly", "pay_period_start": "2026-12-01", "pay_period_end": "2026-12-31", "pay_date": "2026-12-31"}))), "payroll").await;
    let payroll_id = payroll["data"]["id"].as_i64().unwrap();
    let run = ok(app(), authed("POST", &format!("/api/v1/hrm/payrolls/{payroll_id}/run"), &admin_token, None), "payroll run").await;
    assert!(run["data"]["entries_created"].as_i64().unwrap() >= 1);
    let entry_id: i64 = sqlx::query_scalar("SELECT id FROM payroll_entries WHERE payroll_id = $1 LIMIT 1")
        .bind(payroll_id).fetch_one(&db.pool).await.unwrap();
    ok(app(), authed("GET", &format!("/api/v1/hrm/payroll-entries/{entry_id}/print"), &admin_token, None), "payslip print").await;
    let paid = ok(app(), authed("PATCH", &format!("/api/v1/hrm/payroll-entries/{entry_id}/pay"), &admin_token, None), "payslip pay").await;
    assert_eq!(paid["data"]["status"], "paid");

    // IP restrict + dashboard.
    ok(app(), authed("POST", "/api/v1/hrm/ip-restricts", &admin_token, Some(json!({"ip": "127.0.0.1"}))), "ip restrict").await;
    let toggled = ok(app(), authed("POST", "/api/v1/hrm/ip-restricts/toggle-setting", &admin_token, Some(json!({"enabled": true}))), "ip toggle").await;
    assert_eq!(toggled["data"]["ip_restrict"], "on");
    let dash = ok(app(), authed("GET", "/api/v1/hrm/dashboard", &admin_token, None), "hrm dashboard").await;
    assert_eq!(dash["data"]["employees"], 2);

    // Mobile employee API.
    let mobile_home = ok(app(), authed("GET", "/api/v1/hrm/mobile/home", &admin_token, None), "mobile home").await;
    assert_eq!(mobile_home["data"]["is_working_day"], true);
    assert_eq!(mobile_home["data"]["shift"]["shift_name"], "Day");
    assert_eq!(mobile_home["data"]["can_clock"], true);
    let mobile_events = ok(app(), authed("POST", "/api/v1/hrm/mobile/events", &admin_token, Some(json!({"month": 12, "year": 2026}))), "mobile events").await;
    assert!(mobile_events["data"].as_array().unwrap().iter().any(|e| e["title"] == "Planning"));
    let mobile_holidays = ok(app(), authed("GET", "/api/v1/hrm/mobile/holidays-list", &admin_token, None), "mobile holidays").await;
    assert!(mobile_holidays["data"].as_array().unwrap().iter().any(|h| h["name"] == "New Year"));
    let history = ok(app(), authed("POST", "/api/v1/hrm/mobile/attendence-history", &admin_token, Some(json!({"type": "monthly", "month": 12, "year": 2026}))), "mobile attendance history").await;
    assert!(!history["data"].as_array().unwrap().is_empty());
    ok(app(), authed("POST", "/api/v1/hrm/mobile/clock-in-out", &admin_token, Some(json!({"type": "clockin"}))), "mobile clock in").await;
    let clock_status = ok(app(), authed("GET", "/api/v1/hrm/attendances/clock-status", &admin_token, None), "mobile clock status").await;
    assert_eq!(clock_status["data"]["is_clocked_in"], true);
    ok(app(), authed("POST", "/api/v1/hrm/mobile/clock-in-out", &admin_token, Some(json!({"type": "clockout"}))), "mobile clock out").await;
    let leave_types = ok(app(), authed("GET", "/api/v1/hrm/mobile/get-leaves-types", &admin_token, None), "mobile leave types").await;
    assert_eq!(leave_types["data"][0]["name"], "Annual");
    assert_eq!(leave_types["data"][0]["leave_balance"]["total_leaves"], 20);
    let leaves = ok(app(), authed("GET", "/api/v1/hrm/mobile/get-leaves", &admin_token, None), "mobile leaves").await;
    assert!(leaves["data"].as_array().unwrap().iter().any(|l| l["reason"] == "Family trip"));
    let requested = ok(app(), authed("POST", "/api/v1/hrm/mobile/leave-request", &admin_token, Some(json!({
        "leave_type_id": ltype_id, "start_date": "2027-03-01", "end_date": "2027-03-02", "reason": "Conference"
    }))), "mobile leave request").await;
    assert_eq!(requested["data"]["status"], "pending");
    assert_eq!(requested["data"]["total_days"], 2);

    // Additional HRM helper endpoints.
    let dash_alias = ok(app(), authed("GET", "/api/v1/dashboard/hrm", &admin_token, None), "dashboard hrm alias").await;
    assert_eq!(dash_alias["data"]["employees"], 2);
    let warning_bies = ok(app(), authed("GET", &format!("/api/v1/hrm/users/{admin_id}/warning-bies"), &admin_token, None), "warning bies").await;
    assert!(warning_bies["data"].is_array());
    let warning_types = ok(app(), authed("GET", &format!("/api/v1/hrm/users/{admin_id}/warning-types"), &admin_token, None), "warning types for user").await;
    assert!(warning_types["data"].is_array());
    let event_calendar = ok(app(), authed("GET", "/api/v1/hrm/events/event-calendar", &admin_token, None), "event calendar").await;
    assert!(event_calendar["data"].as_array().unwrap().iter().any(|e| e["title"] == "Planning"));
    let approved_bies = ok(app(), authed("GET", &format!("/api/v1/hrm/event-types/{etype_id}/approved-bies"), &admin_token, None), "event approved bies").await;
    assert!(approved_bies["data"].is_array());
    let user_leave_types = ok(app(), authed("GET", &format!("/api/v1/hrm/users/{admin_id}/leave_types"), &admin_token, None), "user leave types").await;
    assert!(user_leave_types["data"].as_array().unwrap().iter().any(|lt| lt["name"] == "Annual"));
    let emp_shifts = ok(app(), authed("GET", &format!("/api/v1/hrm/employees/{employee_id}/shifts"), &admin_token, None), "employee shifts").await;
    assert!(emp_shifts["data"].as_array().unwrap().iter().any(|s| s["id"] == shift_id));
    let leave_bal = ok(app(), authed("GET", &format!("/api/v1/hrm/leave-balance/{admin_id}/{ltype_id}"), &admin_token, None), "leave balance by type").await;
    assert_eq!(leave_bal["data"]["total_leaves"], 20);
    assert_eq!(leave_bal["data"]["available_leaves"], 18);

    let audit_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM erp_audit_log WHERE action LIKE 'hrm.%'")
        .fetch_one(&db.pool).await.unwrap();
    assert!(audit_count > 0);

    db.cleanup().await;
}
