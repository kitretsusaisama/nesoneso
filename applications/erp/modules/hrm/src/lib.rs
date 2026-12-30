#![allow(clippy::result_large_err)]

use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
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

static BRANCHES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/branches",
    table: "branches",
    permission_base: "branches",
    resource_type: "hrm.branch",
    fields: &[
        f("branch_name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["branch_name", "created_at", "id"],
    searchable: &["branch_name"],
    default_sort: "created_at",
    auto_code: None,
};

static SHIFTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/shifts",
    table: "shifts",
    permission_base: "shifts",
    resource_type: "hrm.shift",
    fields: &[
        f("shift_name", Text { max: 255 }),
        f("is_night_shift", OptBool),
    ],
    filterable: &["is_night_shift"],
    sortable: &["shift_name", "created_at", "id"],
    searchable: &["shift_name"],
    default_sort: "created_at",
    auto_code: None,
};

static DEPARTMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/departments",
    table: "departments",
    permission_base: "departments",
    resource_type: "hrm.department",
    fields: &[
        f("branch_id", OptInt),
        f("department_name", Text { max: 100000 }),
    ],
    filterable: &["branch_id"],
    sortable: &["branch_id", "department_name", "created_at", "id"],
    searchable: &["department_name"],
    default_sort: "created_at",
    auto_code: None,
};

static DESIGNATIONS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/designations",
    table: "designations",
    permission_base: "designations",
    resource_type: "hrm.designation",
    fields: &[
        f("branch_id", OptInt),
        f("department_id", OptInt),
        f("designation_name", Text { max: 100000 }),
    ],
    filterable: &["branch_id", "department_id"],
    sortable: &["branch_id", "department_id", "designation_name", "created_at", "id"],
    searchable: &["designation_name"],
    default_sort: "created_at",
    auto_code: None,
};

static EMPLOYEE_DOCUMENT_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/employee-document-types",
    table: "employee_document_types",
    permission_base: "employee-document-types",
    resource_type: "hrm.employee_document_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("document_name", Text { max: 100000 }),
        f("is_required", OptBool),
    ],
    filterable: &["is_required"],
    sortable: &["document_name", "is_required", "created_at", "id"],
    searchable: &["description", "document_name"],
    default_sort: "created_at",
    auto_code: None,
};

static EMPLOYEES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/employees",
    table: "employees",
    permission_base: "employees",
    resource_type: "hrm.employee",
    fields: &[
        f("account_holder_name", OptText { max: 100000 }),
        f("account_number", OptText { max: 100000 }),
        f("address_line_1", OptText { max: 100000 }),
        f("address_line_2", OptText { max: 100000 }),
        f("attendance_policy", OptText { max: 100000 }),
        f("bank_branch", OptText { max: 100000 }),
        f("bank_identifier_code", OptText { max: 100000 }),
        f("bank_name", OptText { max: 100000 }),
        f("basic_salary", OptFloat),
        f("branch_id", OptInt),
        f("city", OptText { max: 100000 }),
        f("country", OptText { max: 100000 }),
        f("date_of_birth", OptDate),
        f("date_of_joining", OptDate),
        f("days_per_week", OptFloat),
        f("department_id", OptInt),
        f("designation_id", OptInt),
        f("emergency_contact_name", OptText { max: 100000 }),
        f("emergency_contact_number", OptText { max: 100000 }),
        f("emergency_contact_relationship", OptText { max: 100000 }),
        f("employee_id", Text { max: 100000 }),
        f("employment_type", OptText { max: 100000 }),
        f("gender", OptText { max: 100000 }),
        f("hours_per_day", OptFloat),
        f("postal_code", OptText { max: 100000 }),
        f("rate_per_hour", OptFloat),
        f("shift", OptInt),
        f("state", OptText { max: 100000 }),
        f("tax_payer_id", OptText { max: 100000 }),
        f("user_id", OptInt),
    ],
    filterable: &["basic_salary", "branch_id", "date_of_birth", "date_of_joining", "days_per_week", "department_id", "designation_id", "employment_type", "gender", "hours_per_day", "rate_per_hour", "shift", "user_id"],
    sortable: &["account_holder_name", "account_number", "address_line_1", "address_line_2", "attendance_policy", "bank_branch", "bank_identifier_code", "bank_name", "basic_salary", "branch_id", "city", "country", "date_of_birth", "date_of_joining", "days_per_week", "department_id", "designation_id", "emergency_contact_name", "emergency_contact_number", "emergency_contact_relationship", "employee_id", "employment_type", "gender", "hours_per_day", "postal_code", "rate_per_hour", "shift", "state", "tax_payer_id", "user_id", "created_at", "id"],
    searchable: &["account_holder_name", "account_number", "address_line_1", "address_line_2", "attendance_policy", "bank_branch", "bank_identifier_code", "bank_name", "city", "country", "emergency_contact_name", "emergency_contact_number", "emergency_contact_relationship", "employee_id", "employment_type", "gender", "postal_code", "state", "tax_payer_id"],
    default_sort: "created_at",
    auto_code: None,
};

static AWARD_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/award-types",
    table: "award_types",
    permission_base: "award-types",
    resource_type: "hrm.award_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["description", "name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static AWARDS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/awards",
    table: "awards",
    permission_base: "awards",
    resource_type: "hrm.award",
    fields: &[
        f("award_date", Text { max: 100000 }),
        f("award_type_id", Int),
        f("certificate", OptText { max: 100000 }),
        f("description", OptText { max: 100000 }),
        f("employee_id", Int),
    ],
    filterable: &["award_type_id", "employee_id"],
    sortable: &["award_date", "award_type_id", "certificate", "description", "employee_id", "created_at", "id"],
    searchable: &["award_date", "certificate", "description"],
    default_sort: "created_at",
    auto_code: None,
};

static PROMOTIONS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/promotions",
    table: "promotions",
    permission_base: "promotions",
    resource_type: "hrm.promotion",
    fields: &[
        f("approved_by", OptInt),
        f("current_branch_id", OptInt),
        f("current_department_id", OptInt),
        f("current_designation_id", OptInt),
        f("document", OptText { max: 100000 }),
        f("effective_date", OptText { max: 100000 }),
        f("employee_id", Int),
        f("previous_branch_id", OptInt),
        f("previous_department_id", OptInt),
        f("previous_designation_id", OptInt),
        f("reason", OptText { max: 100000 }),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["approved_by", "current_branch_id", "current_department_id", "current_designation_id", "employee_id", "previous_branch_id", "previous_department_id", "previous_designation_id", "status"],
    sortable: &["approved_by", "current_branch_id", "current_department_id", "current_designation_id", "document", "effective_date", "employee_id", "previous_branch_id", "previous_department_id", "previous_designation_id", "reason", "status", "created_at", "id"],
    searchable: &["document", "effective_date", "reason", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static EMPLOYEE_DOCUMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/employee-documents",
    table: "employee_documents",
    permission_base: "employees",
    resource_type: "hrm.employee_document",
    fields: &[
        f("document_type_id", Int),
        f("file_path", Text { max: 100000 }),
        f("user_id", Int),
    ],
    filterable: &["document_type_id", "user_id"],
    sortable: &["document_type_id", "file_path", "user_id", "created_at", "id"],
    searchable: &["file_path"],
    default_sort: "created_at",
    auto_code: None,
};

static RESIGNATIONS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/resignations",
    table: "resignations",
    permission_base: "resignations",
    resource_type: "hrm.resignation",
    fields: &[
        f("approved_by", OptInt),
        f("description", OptText { max: 100000 }),
        f("document", OptText { max: 100000 }),
        f("employee_id", OptInt),
        f("last_working_date", Text { max: 100000 }),
        f("reason", Text { max: 100000 }),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["approved_by", "employee_id", "status"],
    sortable: &["approved_by", "description", "document", "employee_id", "last_working_date", "reason", "status", "created_at", "id"],
    searchable: &["description", "document", "last_working_date", "reason", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static TERMINATION_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/termination-types",
    table: "termination_types",
    permission_base: "termination-types",
    resource_type: "hrm.termination_type",
    fields: &[
        f("termination_type", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["termination_type", "created_at", "id"],
    searchable: &["termination_type"],
    default_sort: "created_at",
    auto_code: None,
};

static TERMINATIONS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/terminations",
    table: "terminations",
    permission_base: "terminations",
    resource_type: "hrm.termination",
    fields: &[
        f("approved_by", OptInt),
        f("description", OptText { max: 100000 }),
        f("document", OptText { max: 100000 }),
        f("employee_id", Int),
        f("notice_date", OptDate),
        f("reason", Text { max: 100000 }),
        f("status", OptText { max: 100000 }),
        f("termination_date", OptDate),
        f("termination_type_id", OptInt),
    ],
    filterable: &["approved_by", "employee_id", "notice_date", "status", "termination_date", "termination_type_id"],
    sortable: &["approved_by", "document", "employee_id", "notice_date", "reason", "status", "termination_date", "termination_type_id", "created_at", "id"],
    searchable: &["description", "document", "reason", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static WARNING_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/warning-types",
    table: "warning_types",
    permission_base: "warning-types",
    resource_type: "hrm.warning_type",
    fields: &[
        f("warning_type_name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["warning_type_name", "created_at", "id"],
    searchable: &["warning_type_name"],
    default_sort: "created_at",
    auto_code: None,
};

static WARNINGS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/warnings",
    table: "warnings",
    permission_base: "warnings",
    resource_type: "hrm.warning",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("document", OptText { max: 100000 }),
        f("employee_id", Int),
        f("employee_response", OptText { max: 100000 }),
        f("severity", Text { max: 100000 }),
        f("status", OptText { max: 100000 }),
        f("subject", Text { max: 100000 }),
        f("warning_by", OptInt),
        f("warning_date", OptDate),
        f("warning_type_id", OptInt),
    ],
    filterable: &["employee_id", "severity", "status", "warning_by", "warning_date", "warning_type_id"],
    sortable: &["document", "employee_id", "employee_response", "severity", "status", "subject", "warning_by", "warning_date", "warning_type_id", "created_at", "id"],
    searchable: &["description", "document", "employee_response", "severity", "status", "subject"],
    default_sort: "created_at",
    auto_code: None,
};

static COMPLAINT_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/complaint-types",
    table: "complaint_types",
    permission_base: "complaint-types",
    resource_type: "hrm.complaint_type",
    fields: &[
        f("complaint_type", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["complaint_type", "created_at", "id"],
    searchable: &["complaint_type"],
    default_sort: "created_at",
    auto_code: None,
};

static COMPLAINTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/complaints",
    table: "complaints",
    permission_base: "complaints",
    resource_type: "hrm.complaint",
    fields: &[
        f("against_employee_id", OptInt),
        f("complaint_date", Date),
        f("complaint_type_id", OptInt),
        f("description", Text { max: 100000 }),
        f("document", OptText { max: 100000 }),
        f("employee_id", Int),
        f("resolution_date", OptDate),
        f("resolved_by", OptInt),
        f("status", OptText { max: 100000 }),
        f("subject", Text { max: 100000 }),
    ],
    filterable: &["against_employee_id", "complaint_date", "complaint_type_id", "employee_id", "resolution_date", "resolved_by", "status"],
    sortable: &["against_employee_id", "complaint_date", "complaint_type_id", "document", "employee_id", "resolution_date", "resolved_by", "status", "subject", "created_at", "id"],
    searchable: &["description", "document", "status", "subject"],
    default_sort: "created_at",
    auto_code: None,
};

static EMPLOYEE_TRANSFERS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/employee-transfers",
    table: "employee_transfers",
    permission_base: "employee-transfers",
    resource_type: "hrm.employee_transfer",
    fields: &[
        f("approved_by", OptInt),
        f("document", OptText { max: 100000 }),
        f("effective_date", Date),
        f("employee_id", Int),
        f("from_branch_id", OptInt),
        f("from_department_id", OptInt),
        f("from_designation_id", OptInt),
        f("reason", OptText { max: 100000 }),
        f("status", OptText { max: 100000 }),
        f("to_branch_id", OptInt),
        f("to_department_id", OptInt),
        f("to_designation_id", OptInt),
        f("transfer_date", OptDate),
    ],
    filterable: &["approved_by", "effective_date", "employee_id", "from_branch_id", "from_department_id", "from_designation_id", "status", "to_branch_id", "to_department_id", "to_designation_id", "transfer_date"],
    sortable: &["approved_by", "document", "effective_date", "employee_id", "from_branch_id", "from_department_id", "from_designation_id", "status", "to_branch_id", "to_department_id", "to_designation_id", "transfer_date", "created_at", "id"],
    searchable: &["document", "reason", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static HOLIDAY_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/holiday-types",
    table: "holiday_types",
    permission_base: "holiday-types",
    resource_type: "hrm.holiday_type",
    fields: &[
        f("holiday_type", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["holiday_type", "created_at", "id"],
    searchable: &["holiday_type"],
    default_sort: "created_at",
    auto_code: None,
};

static HOLIDAYS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/holidays",
    table: "holidays",
    permission_base: "holidays",
    resource_type: "hrm.holiday",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("end_date", Date),
        f("holiday_type_id", OptInt),
        f("is_paid", OptBool),
        f("is_sync_google_calendar", OptBool),
        f("is_sync_outlook_calendar", OptBool),
        f("name", Text { max: 100000 }),
        f("start_date", Date),
    ],
    filterable: &["end_date", "holiday_type_id", "is_paid", "is_sync_google_calendar", "is_sync_outlook_calendar", "start_date"],
    sortable: &["end_date", "holiday_type_id", "is_paid", "is_sync_google_calendar", "is_sync_outlook_calendar", "name", "start_date", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static DOCUMENT_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/document-categories",
    table: "document_categories",
    permission_base: "document-categories",
    resource_type: "hrm.document_category",
    fields: &[
        f("document_type", Text { max: 100000 }),
        f("status", OptBool),
    ],
    filterable: &["status"],
    sortable: &["document_type", "status", "created_at", "id"],
    searchable: &["document_type"],
    default_sort: "created_at",
    auto_code: None,
};

static HRM_DOCUMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/documents",
    table: "hrm_documents",
    permission_base: "hrm-documents",
    resource_type: "hrm.document",
    fields: &[
        f("approved_by", OptInt),
        f("description", OptText { max: 100000 }),
        f("document", OptText { max: 100000 }),
        f("document_category_id", OptInt),
        f("effective_date", OptDate),
        f("status", OptText { max: 100000 }),
        f("title", Text { max: 100000 }),
        f("uploaded_by", OptInt),
    ],
    filterable: &["approved_by", "document_category_id", "effective_date", "status", "uploaded_by"],
    sortable: &["approved_by", "document", "document_category_id", "effective_date", "status", "title", "uploaded_by", "created_at", "id"],
    searchable: &["description", "document", "status", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static ACKNOWLEDGMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/acknowledgments",
    table: "acknowledgments",
    permission_base: "acknowledgments",
    resource_type: "hrm.acknowledgment",
    fields: &[
        f("acknowledged_at", OptTimestamp),
        f("acknowledgment_note", OptText { max: 100000 }),
        f("assigned_by", OptInt),
        f("document_id", OptInt),
        f("employee_id", Int),
        f("status", OptText { max: 100000 }),
    ],
    filterable: &["assigned_by", "document_id", "employee_id", "status"],
    sortable: &["acknowledged_at", "assigned_by", "document_id", "employee_id", "status", "created_at", "id"],
    searchable: &["acknowledgment_note", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static ANNOUNCEMENT_CATEGORIES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/announcement-categories",
    table: "announcement_categories",
    permission_base: "announcement-categories",
    resource_type: "hrm.announcement_category",
    fields: &[
        f("announcement_category", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["announcement_category", "created_at", "id"],
    searchable: &["announcement_category"],
    default_sort: "created_at",
    auto_code: None,
};

static ANNOUNCEMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/announcements",
    table: "announcements",
    permission_base: "announcements",
    resource_type: "hrm.announcement",
    fields: &[
        f("announcement_category_id", OptInt),
        f("approved_by", OptInt),
        f("description", OptText { max: 100000 }),
        f("end_date", OptDate),
        f("priority", OptText { max: 100000 }),
        f("start_date", OptDate),
        f("status", OptText { max: 100000 }),
        f("title", Text { max: 100000 }),
    ],
    filterable: &["announcement_category_id", "approved_by", "end_date", "priority", "start_date", "status"],
    sortable: &["announcement_category_id", "approved_by", "end_date", "priority", "start_date", "status", "title", "created_at", "id"],
    searchable: &["description", "priority", "status", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static ANNOUNCEMENT_DEPARTMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/announcement-departments",
    table: "announcement_departments",
    permission_base: "announcements",
    resource_type: "hrm.announcement_department",
    fields: &[
        f("announcement_id", Int),
        f("department_id", Int),
    ],
    filterable: &["announcement_id", "department_id"],
    sortable: &["announcement_id", "department_id", "created_at", "id"],
    searchable: &[],
    default_sort: "created_at",
    auto_code: None,
};

static EVENT_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/event-types",
    table: "event_types",
    permission_base: "event-types",
    resource_type: "hrm.event_type",
    fields: &[
        f("event_type", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["event_type", "created_at", "id"],
    searchable: &["event_type"],
    default_sort: "created_at",
    auto_code: None,
};

static EVENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/events",
    table: "events",
    permission_base: "events",
    resource_type: "hrm.event",
    fields: &[
        f("approved_by", OptInt),
        f("color", OptText { max: 100000 }),
        f("description", OptText { max: 100000 }),
        f("end_date", OptDate),
        f("event_type_id", OptInt),
        f("location", OptText { max: 100000 }),
        f("start_date", OptDate),
        f("status", OptText { max: 100000 }),
        f("title", Text { max: 100000 }),
    ],
    filterable: &["approved_by", "end_date", "event_type_id", "start_date", "status"],
    sortable: &["approved_by", "color", "end_date", "event_type_id", "location", "start_date", "status", "title", "created_at", "id"],
    searchable: &["color", "description", "location", "status", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static EVENT_DEPARTMENTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/event-departments",
    table: "event_departments",
    permission_base: "events",
    resource_type: "hrm.event_department",
    fields: &[
        f("department_id", Int),
        f("event_id", Int),
    ],
    filterable: &["department_id", "event_id"],
    sortable: &["department_id", "event_id", "created_at", "id"],
    searchable: &[],
    default_sort: "created_at",
    auto_code: None,
};

static LEAVE_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/leave-types",
    table: "leave_types",
    permission_base: "leave-types",
    resource_type: "hrm.leave_type",
    fields: &[
        f("color", OptText { max: 100000 }),
        f("description", OptText { max: 100000 }),
        f("is_paid", OptBool),
        f("max_days_per_year", OptInt),
        f("name", Text { max: 100000 }),
    ],
    filterable: &["is_paid", "max_days_per_year"],
    sortable: &["color", "is_paid", "max_days_per_year", "name", "created_at", "id"],
    searchable: &["color", "description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static LEAVE_APPLICATIONS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/leave-applications",
    table: "leave_applications",
    permission_base: "leave-applications",
    resource_type: "hrm.leave_application",
    fields: &[
        f("approved_at", OptTimestamp),
        f("approved_by", OptInt),
        f("approver_comment", OptText { max: 100000 }),
        f("attachment", OptText { max: 100000 }),
        f("employee_id", Int),
        f("end_date", OptDate),
        f("leave_type_id", OptInt),
        f("reason", Text { max: 100000 }),
        f("start_date", OptDate),
        f("status", OptText { max: 100000 }),
        f("total_days", OptInt),
    ],
    filterable: &["approved_by", "employee_id", "end_date", "leave_type_id", "start_date", "status", "total_days"],
    sortable: &["approved_at", "approved_by", "attachment", "employee_id", "end_date", "leave_type_id", "start_date", "status", "total_days", "created_at", "id"],
    searchable: &["approver_comment", "attachment", "reason", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static ATTENDANCES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/attendances",
    table: "attendances",
    permission_base: "attendances",
    resource_type: "hrm.attendance",
    fields: &[
        f("break_hour", OptFloat),
        f("clock_in", Timestamp),
        f("clock_out", OptTimestamp),
        f("date", Date),
        f("employee_id", Int),
        f("notes", OptText { max: 100000 }),
        f("overtime_amount", OptFloat),
        f("overtime_hours", OptFloat),
        f("shift_id", Int),
        f("status", OptText { max: 100000 }),
        f("total_hour", OptFloat),
    ],
    filterable: &["break_hour", "date", "employee_id", "overtime_amount", "overtime_hours", "shift_id", "status", "total_hour"],
    sortable: &["break_hour", "clock_in", "clock_out", "date", "employee_id", "overtime_amount", "overtime_hours", "shift_id", "status", "total_hour", "created_at", "id"],
    searchable: &["notes", "status"],
    default_sort: "created_at",
    auto_code: None,
};

static ALLOWANCE_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/allowance-types",
    table: "allowance_types",
    permission_base: "allowance-types",
    resource_type: "hrm.allowance_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static DEDUCTION_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/deduction-types",
    table: "deduction_types",
    permission_base: "deduction-types",
    resource_type: "hrm.deduction_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static LOAN_TYPES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/loan-types",
    table: "loan_types",
    permission_base: "loan-types",
    resource_type: "hrm.loan_type",
    fields: &[
        f("description", OptText { max: 100000 }),
        f("name", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["name", "created_at", "id"],
    searchable: &["description", "name"],
    default_sort: "created_at",
    auto_code: None,
};

static PAYROLLS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/payrolls",
    table: "payrolls",
    permission_base: "payrolls",
    resource_type: "hrm.payroll",
    fields: &[
        f("bank_account_id", OptInt),
        f("employee_count", OptInt),
        f("is_payroll_paid", OptText { max: 100000 }),
        f("notes", OptText { max: 100000 }),
        f("pay_date", OptDate),
        f("pay_period_end", OptDate),
        f("pay_period_start", OptDate),
        f("payroll_frequency", OptText { max: 100000 }),
        f("status", OptText { max: 100000 }),
        f("title", Text { max: 100000 }),
        f("total_deductions", OptFloat),
        f("total_gross_pay", OptFloat),
        f("total_net_pay", OptFloat),
    ],
    filterable: &["bank_account_id", "employee_count", "pay_date", "pay_period_end", "pay_period_start", "payroll_frequency", "status", "total_deductions", "total_gross_pay", "total_net_pay"],
    sortable: &["bank_account_id", "employee_count", "is_payroll_paid", "pay_date", "pay_period_end", "pay_period_start", "payroll_frequency", "status", "title", "total_deductions", "total_gross_pay", "total_net_pay", "created_at", "id"],
    searchable: &["is_payroll_paid", "notes", "payroll_frequency", "status", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static DEDUCTIONS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/deductions",
    table: "deductions",
    permission_base: "deductions",
    resource_type: "hrm.deduction",
    fields: &[
        f("amount", Float),
        f("deduction_type_id", Int),
        f("employee_id", Int),
        f("type", Text { max: 100000 }),
    ],
    filterable: &["amount", "deduction_type_id", "employee_id", "type"],
    sortable: &["amount", "deduction_type_id", "employee_id", "type", "created_at", "id"],
    searchable: &["type"],
    default_sort: "created_at",
    auto_code: None,
};

static LOANS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/loans",
    table: "loans",
    permission_base: "loans",
    resource_type: "hrm.loan",
    fields: &[
        f("amount", Float),
        f("employee_id", Int),
        f("end_date", Date),
        f("loan_type_id", Int),
        f("reason", OptText { max: 100000 }),
        f("start_date", Date),
        f("title", Text { max: 100000 }),
        f("type", Text { max: 100000 }),
    ],
    filterable: &["amount", "employee_id", "end_date", "loan_type_id", "start_date", "type"],
    sortable: &["amount", "employee_id", "end_date", "loan_type_id", "start_date", "title", "type", "created_at", "id"],
    searchable: &["reason", "title", "type"],
    default_sort: "created_at",
    auto_code: None,
};

static OVERTIMES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/overtimes",
    table: "overtimes",
    permission_base: "overtimes",
    resource_type: "hrm.overtime",
    fields: &[
        f("employee_id", Int),
        f("end_date", Date),
        f("hours", Float),
        f("notes", OptText { max: 100000 }),
        f("rate", Float),
        f("start_date", Date),
        f("status", OptText { max: 100000 }),
        f("title", Text { max: 100000 }),
        f("total_days", Int),
    ],
    filterable: &["employee_id", "end_date", "hours", "rate", "start_date", "status", "total_days"],
    sortable: &["employee_id", "end_date", "hours", "rate", "start_date", "status", "title", "total_days", "created_at", "id"],
    searchable: &["notes", "status", "title"],
    default_sort: "created_at",
    auto_code: None,
};

static ALLOWANCES: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/allowances",
    table: "allowances",
    permission_base: "allowances",
    resource_type: "hrm.allowance",
    fields: &[
        f("allowance_type_id", Int),
        f("amount", Float),
        f("employee_id", Int),
        f("type", Text { max: 100000 }),
    ],
    filterable: &["allowance_type_id", "amount", "employee_id", "type"],
    sortable: &["allowance_type_id", "amount", "employee_id", "type", "created_at", "id"],
    searchable: &["type"],
    default_sort: "created_at",
    auto_code: None,
};

static IP_RESTRICTS: CrudSpec = CrudSpec {
    path: "/api/v1/hrm/ip-restricts",
    table: "ip_restricts",
    permission_base: "ip-restricts",
    resource_type: "hrm.ip_restrict",
    fields: &[
        f("ip", Text { max: 100000 }),
    ],
    filterable: &[],
    sortable: &["ip", "created_at", "id"],
    searchable: &["ip"],
    default_sort: "created_at",
    auto_code: None,
};

const STATUS_MODES: &[(&str, &str, &[&str])] = &[
    ("promotion", "pending,approved,rejected", &["pending", "approved", "rejected"]),
    ("termination", "pending,approved,rejected", &["pending", "approved", "rejected"]),
    ("resignation", "pending,accepted,rejected", &["pending", "accepted", "rejected"]),
    ("complaint", "pending,in review,assigned,in progress,resolved", &["pending", "in review", "assigned", "in progress", "resolved"]),
    ("transfer", "pending,approved,in progress,rejected,cancelled", &["pending", "approved", "in progress", "rejected", "cancelled"]),
    ("hrm_document", "pending,approve,reject", &["pending", "approve", "reject"]),
    ("acknowledgment", "pending,acknowledged", &["pending", "acknowledged"]),
    ("announcement", "draft,active,inactive", &["draft", "active", "inactive"]),
    ("event", "pending,approved,reject", &["pending", "approved", "reject"]),
    ("leave", "pending,approved,rejected", &["pending", "approved", "rejected"]),
    ("warning", "pending,approved,rejected", &["pending", "approved", "rejected"]),
];

fn status_allowed(mode: &str, status: &str) -> bool {
    STATUS_MODES
        .iter()
        .find(|(m, _, _)| *m == mode)
        .is_some_and(|(_, _, allowed)| allowed.contains(&status))
}

#[allow(clippy::too_many_arguments)]
async fn transition(
    state: ErpState,
    actor: AuthenticatedActor,
    table: &'static str,
    resource_type: &'static str,
    id: i64,
    permission: &'static str,
    mode: &'static str,
    status: String,
    comment: Option<String>,
) -> Result<Value, Response> {
    let err_uri = "/api/v1/hrm";
    require(&state, &actor, permission).map_err(|e| problem_response(&e, Some(err_uri)))?;
    if !status_allowed(mode, &status) {
        return Err(problem_response(
            &AppError::validation(format!("invalid status {status}")),
            Some(err_uri),
        ));
    }
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut qb = sqlx::QueryBuilder::new(format!("UPDATE {table} SET status = "));
                qb.push_bind(&status);
                match mode {
                    "promotion" | "termination" | "event" => {
                        if status == "approved" {
                            qb.push(", approved_by = ");
                            qb.push_bind(actor.user.id);
                        }
                    }
                    "resignation" => {
                        qb.push(", approved_by = ");
                        qb.push_bind(actor.user.id);
                    }
                    "complaint" => {
                        qb.push(", resolved_by = ");
                        qb.push_bind(actor.user.id);
                        if status == "resolved" {
                            qb.push(", resolution_date = CURRENT_DATE");
                        }
                    }
                    "transfer" => {
                        if status == "approved" {
                            qb.push(", approved_by = ");
                            qb.push_bind(actor.user.id);
                            qb.push(", transfer_date = CURRENT_DATE");
                        }
                    }
                    "hrm_document" => {
                        if status == "approve" {
                            qb.push(", effective_date = CURRENT_DATE, approved_by = ");
                            qb.push_bind(actor.user.id);
                        }
                    }
                    "acknowledgment" => {
                        if status == "acknowledged" {
                            qb.push(", acknowledged_at = now()");
                        }
                    }
                    "announcement" => {
                        qb.push(", approved_by = ");
                        qb.push_bind(actor.user.id);
                    }
                    "leave" => {
                        if let Some(c) = &comment {
                            qb.push(", approver_comment = ");
                            qb.push_bind(c);
                        }
                        if status == "approved" {
                            qb.push(", approved_by = ");
                            qb.push_bind(actor.user.id);
                            qb.push(", approved_at = now()");
                        }
                    }
                    "warning" => {
                        if let Some(c) = &comment {
                            qb.push(", employee_response = ");
                            qb.push_bind(c);
                        }
                    }
                    _ => {}
                }
                qb.push(", updated_at = now() WHERE id = ");
                qb.push_bind(id);
                qb.push(" AND created_by = ");
                qb.push_bind(actor.company_id);
                qb.push(" RETURNING row_to_json(");
                qb.push(table);
                qb.push(")");
                let row: Option<Value> = qb
                    .build_query_scalar()
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                let Some(row) = row else {
                    return Err(AppError::not_found("hrm record"));
                };
                if mode == "transfer" && status == "approved" {
                    sqlx::query(
                        "UPDATE employees SET branch_id = $1, department_id = $2, designation_id = $3, \
                         updated_at = now() WHERE user_id = $4 AND created_by = $5",
                    )
                    .bind(row.get("to_branch_id").and_then(Value::as_i64))
                    .bind(row.get("to_department_id").and_then(Value::as_i64))
                    .bind(row.get("to_designation_id").and_then(Value::as_i64))
                    .bind(row.get("employee_id").and_then(Value::as_i64))
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                emit(
                    tx,
                    &actor,
                    &format!("{resource_type}.{status}"),
                    resource_type,
                    &id.to_string(),
                    &json!({"id": id, "status": status}),
                )
                .await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))
}

fn body_status(body: &Value, err_uri: &'static str) -> Result<String, Response> {
    body.get("status")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| problem_response(&AppError::validation("status is required"), Some(err_uri)))
}

#[allow(clippy::too_many_arguments)]
async fn status_endpoint(
    state: ErpState,
    actor: AuthenticatedActor,
    table: &'static str,
    resource_type: &'static str,
    id: i64,
    permission: &'static str,
    mode: &'static str,
    body: &Value,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm";
    let status = body_status(body, err_uri)?;
    let comment = body
        .get("approver_comment")
        .or_else(|| body.get("employee_response"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let row = transition(
        state,
        actor,
        table,
        resource_type,
        id,
        permission,
        mode,
        status,
        comment,
    )
    .await?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

macro_rules! status_route {
    ($fn_name:ident, $table:literal, $resource:literal, $perm:literal, $mode:literal) => {
        async fn $fn_name(
            State(state): State<ErpState>,
            Extension(actor): Extension<AuthenticatedActor>,
            Path(id): Path<i64>,
            Json(body): Json<Value>,
        ) -> Result<Response, Response> {
            status_endpoint(state, actor, $table, $resource, id, $perm, $mode, &body).await
        }
    };
}

status_route!(promotion_status, "promotions", "hrm.promotion", "manage-promotions-status", "promotion");
status_route!(termination_status, "terminations", "hrm.termination", "manage-termination-status", "termination");
status_route!(complaint_status, "complaints", "hrm.complaint", "manage-complaint-status", "complaint");
status_route!(transfer_status, "employee_transfers", "hrm.employee_transfer", "manage-employee-transfers-status", "transfer");
status_route!(document_status, "hrm_documents", "hrm.document", "manage-hrm-documents-status", "hrm_document");
status_route!(ack_status, "acknowledgments", "hrm.acknowledgment", "manage-acknowledgment-status", "acknowledgment");
status_route!(announcement_status, "announcements", "hrm.announcement", "manage-announcements-status", "announcement");
status_route!(event_status, "events", "hrm.event", "manage-event-status", "event");

async fn leave_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    status_endpoint(state, actor, "leave_applications", "hrm.leave_application", id, "manage-leave-status", "leave", &body).await
}

async fn warning_response(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm";
    let status = body
        .get("warning_status")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| problem_response(&AppError::validation("warning_status is required"), Some(err_uri)))?;
    let comment = body
        .get("employee_response")
        .and_then(Value::as_str)
        .map(str::to_string);
    let row = transition(state, actor, "warnings", "hrm.warning", id, "manage-warning-response", "warning", status, comment).await?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn resignation_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((id, status)): Path<(i64, String)>,
) -> Result<Response, Response> {
    let row = transition(state, actor, "resignations", "hrm.resignation", id, "manage-resignation-status", "resignation", status, None).await?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn working_days_get(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/working-days";
    require(&state, &actor, "manage-working-days").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let value: Option<String> = sqlx::query_scalar(
                    "SELECT value FROM settings WHERE key = 'working_days' AND created_by = $1 LIMIT 1",
                )
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let parsed: Value = value
                    .and_then(|v| serde_json::from_str(&v).ok())
                    .unwrap_or_else(|| json!([1, 2, 3, 4, 5]));
                Ok(json!({"working_days": parsed}))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn working_days_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/working-days";
    require(&state, &actor, "edit-working-days").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let days = body
        .get("working_days")
        .and_then(Value::as_array)
        .cloned()
        .filter(|d| !d.is_empty())
        .ok_or_else(|| problem_response(&AppError::validation("working_days array is required"), Some(err_uri)))?;
    let mut indices = Vec::new();
    for day in &days {
        let Some(name) = day.as_str() else {
            return Err(problem_response(&AppError::validation("invalid working day"), Some(err_uri)));
        };
        let idx = match name.to_ascii_lowercase().as_str() {
            "sunday" => 0,
            "monday" => 1,
            "tuesday" => 2,
            "wednesday" => 3,
            "thursday" => 4,
            "friday" => 5,
            "saturday" => 6,
            _ => return Err(problem_response(&AppError::validation("invalid working day"), Some(err_uri))),
        };
        indices.push(idx);
    }
    let serialized = serde_json::to_string(&indices).unwrap_or_else(|_| "[]".into());
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM settings WHERE key = 'working_days' AND created_by = $1 LIMIT 1",
                )
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(id) = existing {
                    sqlx::query("UPDATE settings SET value = $1, updated_at = now() WHERE id = $2")
                        .bind(&serialized)
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                } else {
                    sqlx::query(
                        "INSERT INTO settings (key, value, is_public, created_by, created_at, updated_at) \
                         VALUES ('working_days', $1, false, $2, now(), now())",
                    )
                    .bind(&serialized)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                Ok(json!({"working_days": indices}))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))
        .map(|data| Json(json!(Envelope::ok(data))).into_response())
}

async fn ip_toggle(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/ip-restricts";
    require(&state, &actor, "manage-ip-restricts").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let enabled = body.get("enabled").and_then(Value::as_bool).unwrap_or(false);
    let value = if enabled { "on" } else { "off" };
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let existing: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM settings WHERE key = 'ip_restrict' AND created_by = $1 LIMIT 1",
                )
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some(id) = existing {
                    sqlx::query("UPDATE settings SET value = $1, updated_at = now() WHERE id = $2")
                        .bind(value)
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                } else {
                    sqlx::query(
                        "INSERT INTO settings (key, value, is_public, created_by, created_at, updated_at) \
                         VALUES ('ip_restrict', $1, false, $2, now(), now())",
                    )
                    .bind(value)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                }
                Ok(json!({"ip_restrict": value, "enabled": enabled}))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))
        .map(|data| Json(json!(Envelope::ok(data))).into_response())
}

async fn clock_in(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/attendances";
    require(&state, &actor, "clock-in").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let emp: Option<(Option<i64>,)> = sqlx::query_as(
                    "SELECT shift FROM employees WHERE user_id = $1 AND created_by = $2 LIMIT 1",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((shift,)) = emp else {
                    return Err(AppError::validation("Please convert staff to employee first."));
                };
                let shift_id = match shift {
                    Some(s) => s,
                    None => sqlx::query_scalar(
                        "SELECT id FROM shifts WHERE created_by = $1 ORDER BY id LIMIT 1",
                    )
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                    .ok_or_else(|| AppError::validation("No shift configured"))?,
                };
                let today: String = sqlx::query_scalar("SELECT CURRENT_DATE::text")
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let existing: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM attendances WHERE employee_id = $1 AND date = $2::date AND created_by = $3 LIMIT 1",
                )
                .bind(actor.user.id)
                .bind(&today)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let id = if let Some(id) = existing {
                    sqlx::query("UPDATE attendances SET clock_in = now(), clock_out = NULL, total_hour = NULL, updated_at = now() WHERE id = $1")
                        .bind(id)
                        .execute(&mut **tx)
                        .await
                        .map_err(pg)?;
                    id
                } else {
                    sqlx::query_scalar(
                        "INSERT INTO attendances (employee_id, shift_id, date, clock_in, status, creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3::date, now(), 'present', $4, $5, now(), now()) RETURNING id",
                    )
                    .bind(actor.user.id)
                    .bind(shift_id)
                    .bind(&today)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?
                };
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM attendances WHERE id = $1) t",
                )
                .bind(id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "hrm.attendance.clock_in", "hrm.attendance", &id.to_string(), &json!({"id": id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn clock_out(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/attendances";
    require(&state, &actor, "clock-out").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let id: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM attendances WHERE employee_id = $1 AND clock_out IS NULL AND created_by = $2 \
                     ORDER BY clock_in DESC LIMIT 1",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(id) = id else {
                    return Err(AppError::validation("You must clock in first."));
                };
                sqlx::query(
                    "UPDATE attendances SET clock_out = now(), \
                     total_hour = ROUND(EXTRACT(EPOCH FROM (now() - clock_in)) / 3600.0, 2), \
                     updated_at = now() WHERE id = $1",
                )
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Value = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM attendances WHERE id = $1) t",
                )
                .bind(id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "hrm.attendance.clock_out", "hrm.attendance", &id.to_string(), &json!({"id": id})).await?;
                Ok(row)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn clock_status(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM attendances WHERE employee_id = $1 \
                     AND date = CURRENT_DATE AND created_by = $2 LIMIT 1) t",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let clock_in = row.as_ref().and_then(|r| r.get("clock_in")).cloned().unwrap_or(Value::Null);
                let clock_out = row.as_ref().and_then(|r| r.get("clock_out")).cloned().unwrap_or(Value::Null);
                let is_in = !clock_in.is_null() && clock_out.is_null();
                Ok(json!({
                    "is_clocked_in": is_in,
                    "clock_in_time": clock_in,
                    "clock_out_time": clock_out,
                    "total_working_hours": row.as_ref().and_then(|r| r.get("total_hour")).cloned().unwrap_or(Value::Null),
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some("/api/v1/hrm/attendances")))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn leave_balance(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/leave-balance";
    require_any(&state, &actor, &["manage-leave-balance", "manage-any-leave-balance", "manage-own-leave-balance"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) AS row FROM ( \
                     SELECT e.user_id AS employee_id, u.name AS employee_name, e.employee_id AS employee_code, \
                     lt.id AS leave_type_id, lt.name AS leave_type_name, lt.color AS leave_type_color, \
                     COALESCE(lt.max_days_per_year, 0) AS total_days, \
                     COALESCE(SUM(la.total_days) FILTER (WHERE la.status = 'approved' AND EXTRACT(YEAR FROM la.start_date) = EXTRACT(YEAR FROM CURRENT_DATE)), 0) AS used_days, \
                     COALESCE(lt.max_days_per_year, 0) - COALESCE(SUM(la.total_days) FILTER (WHERE la.status = 'approved' AND EXTRACT(YEAR FROM la.start_date) = EXTRACT(YEAR FROM CURRENT_DATE)), 0) AS available_days \
                     FROM employees e \
                     JOIN users u ON u.id = e.user_id \
                     CROSS JOIN leave_types lt \
                     LEFT JOIN leave_applications la ON la.employee_id = e.user_id AND la.leave_type_id = lt.id AND la.created_by = e.created_by \
                     WHERE e.created_by = $1 AND lt.created_by = $1 \
                     GROUP BY e.user_id, u.name, e.employee_id, lt.id, lt.name, lt.color, lt.max_days_per_year \
                     ORDER BY u.name, lt.name) t",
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

async fn set_salary_index(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/set-salary";
    require(&state, &actor, "manage-set-salary").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT e.*, u.name AS user_name, u.email AS user_email \
                     FROM employees e LEFT JOIN users u ON u.id = e.user_id \
                     WHERE e.created_by = $1 ORDER BY e.id DESC) t",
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

async fn set_salary_show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/set-salary";
    require(&state, &actor, "view-set-salary").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let emp: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT e.*, u.name AS user_name, u.email AS user_email \
                     FROM employees e LEFT JOIN users u ON u.id = e.user_id WHERE e.id = $1 AND e.created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(emp) = emp else {
                    return Err(AppError::not_found("employee"));
                };
                let uid = emp.get("user_id").and_then(Value::as_i64).unwrap_or(0);
                let allowances: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT a.*, at.name AS allowance_type_name FROM allowances a \
                     LEFT JOIN allowance_types at ON at.id = a.allowance_type_id WHERE a.employee_id = $1 AND a.created_by = $2 ORDER BY a.id DESC) t",
                ).bind(uid).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                let deductions: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT d.*, dt.name AS deduction_type_name FROM deductions d \
                     LEFT JOIN deduction_types dt ON dt.id = d.deduction_type_id WHERE d.employee_id = $1 AND d.created_by = $2 ORDER BY d.id DESC) t",
                ).bind(uid).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                let loans: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT l.*, lt.name AS loan_type_name FROM loans l \
                     LEFT JOIN loan_types lt ON lt.id = l.loan_type_id WHERE l.employee_id = $1 AND l.created_by = $2 ORDER BY l.id DESC) t",
                ).bind(uid).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                let overtimes: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM overtimes WHERE employee_id = $1 AND created_by = $2 ORDER BY id DESC) t",
                ).bind(uid).bind(actor.company_id).fetch_all(&mut **tx).await.map_err(pg)?;
                Ok(json!({
                    "employee": emp, "allowances": allowances, "deductions": deductions,
                    "loans": loans, "overtimes": overtimes,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn set_salary_update(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/set-salary";
    require(&state, &actor, "edit-set-salary").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let salary = body
        .get("basic_salary")
        .and_then(Value::as_f64)
        .filter(|v| *v >= 0.0)
        .ok_or_else(|| problem_response(&AppError::validation("basic_salary is required"), Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE employees SET basic_salary = $1::float8::numeric, updated_at = now() \
                     WHERE id = $2 AND created_by = $3 RETURNING row_to_json(employees)",
                )
                .bind(salary)
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("employee"))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn payroll_run(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/payrolls";
    require(&state, &actor, "run-payrolls").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let payroll: Option<(String, String)> = sqlx::query_as(
                    "SELECT pay_period_start::text, pay_period_end::text FROM payrolls WHERE id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((start, end)) = payroll else {
                    return Err(AppError::not_found("payroll"));
                };
                let working_days: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*)::bigint FROM generate_series($1::date, $2::date, INTERVAL '1 day') AS d(day) \
                     WHERE EXTRACT(DOW FROM day) BETWEEN 1 AND 5",
                )
                .bind(&start)
                .bind(&end)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let working_days = working_days.max(1);
                let employees: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, user_id, basic_salary FROM employees WHERE created_by = $1) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let mut created = 0_i64;
                for emp in &employees {
                    let emp_id = emp.get("id").and_then(Value::as_i64).unwrap_or(0);
                    let user_id = emp.get("user_id").and_then(Value::as_i64).unwrap_or(emp_id);
                    let basic = emp.get("basic_salary").and_then(Value::as_f64).unwrap_or(0.0);
                    let exists: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM payroll_entries WHERE payroll_id = $1 AND employee_id = $2 LIMIT 1",
                    )
                    .bind(id)
                    .bind(user_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?;
                    if exists.is_some() {
                        continue;
                    }
                    let allowances_sum: f64 = sqlx::query_scalar(
                        "SELECT COALESCE(SUM(CASE WHEN type = 'percentage' THEN $2::float8 * amount / 100.0 ELSE amount::float8 END), 0) \
                         FROM allowances WHERE employee_id = $1 AND created_by = $3",
                    )
                    .bind(user_id)
                    .bind(basic)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let deductions_sum: f64 = sqlx::query_scalar(
                        "SELECT COALESCE(SUM(CASE WHEN type = 'percentage' THEN $2::float8 * amount / 100.0 ELSE amount::float8 END), 0) \
                         FROM deductions WHERE employee_id = $1 AND created_by = $3",
                    )
                    .bind(user_id)
                    .bind(basic)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let loans_sum: f64 = sqlx::query_scalar(
                        "SELECT COALESCE(SUM(CASE WHEN type = 'percentage' THEN $2::float8 * amount / 100.0 ELSE amount::float8 END), 0) \
                         FROM loans WHERE employee_id = $1 AND created_by = $3",
                    )
                    .bind(user_id)
                    .bind(basic)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let overtime_sum: f64 = sqlx::query_scalar(
                        "SELECT COALESCE(SUM(hours * rate), 0)::float8 FROM overtimes \
                         WHERE employee_id = $1 AND created_by = $2 AND status = 'active'",
                    )
                    .bind(user_id)
                    .bind(actor.company_id)
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                    let gross = basic + allowances_sum + overtime_sum;
                    let net = (gross - deductions_sum - loans_sum).max(0.0);
                    let per_day = if working_days > 0 { basic / working_days as f64 } else { 0.0 };
                    sqlx::query(
                        "INSERT INTO payroll_entries (payroll_id, employee_id, basic_salary, total_allowances, total_deductions, \
                         total_loans, gross_pay, net_pay, per_day_salary, working_days, present_days, status, \
                         creator_id, created_by, created_at, updated_at) \
                         VALUES ($1, $2, $3::float8::numeric, $4::float8::numeric, $5::float8::numeric, $6::float8::numeric, \
                         $7::float8::numeric, $8::float8::numeric, $9::float8::numeric, $10::int, $10::int::numeric, 'unpaid', $11, $12, now(), now())",
                    )
                    .bind(id)
                    .bind(user_id)
                    .bind(basic)
                    .bind(allowances_sum)
                    .bind(deductions_sum)
                    .bind(loans_sum)
                    .bind(gross)
                    .bind(net)
                    .bind(per_day)
                    .bind(working_days)
                    .bind(actor.user.id)
                    .bind(actor.company_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(pg)?;
                    created += 1;
                }
                let totals: (f64, f64, f64, i64) = sqlx::query_as(
                    "SELECT COALESCE(SUM(gross_pay),0)::float8, COALESCE(SUM(total_deductions),0)::float8, \
                     COALESCE(SUM(net_pay),0)::float8, COUNT(*) FROM payroll_entries WHERE payroll_id = $1 AND created_by = $2",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let row: Value = sqlx::query_scalar(
                    "UPDATE payrolls SET status = 'completed', total_gross_pay = $1::float8::numeric, \
                     total_deductions = $2::float8::numeric, total_net_pay = $3::float8::numeric, \
                     employee_count = $4, updated_at = now() WHERE id = $5 AND created_by = $6 RETURNING row_to_json(payrolls)",
                )
                .bind(totals.0)
                .bind(totals.1)
                .bind(totals.2)
                .bind(totals.3 as i32)
                .bind(id)
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                emit(tx, &actor, "hrm.payroll.run", "hrm.payroll", &id.to_string(), &json!({"id": id, "entries_created": created})).await?;
                Ok(json!({"payroll": row, "entries_created": created, "total_entries": totals.3}))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn payroll_entry_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/payroll-entries";
    require(&state, &actor, "delete-payslip").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let deleted: Option<i64> = sqlx::query_scalar(
                    "DELETE FROM payroll_entries WHERE id = $1 AND created_by = $2 RETURNING id",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if deleted.is_none() {
                    return Err(AppError::not_found("payroll entry"));
                }
                Ok(())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(json!({"deleted": true, "id": id})))).into_response())
}

async fn payroll_entry_pay(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/payroll-entries";
    require(&state, &actor, "pay-payslip").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "UPDATE payroll_entries SET status = 'paid', updated_at = now() \
                     WHERE id = $1 AND created_by = $2 RETURNING row_to_json(payroll_entries)",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("payroll entry"))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn payroll_entry_print(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/payroll-entries";
    require(&state, &actor, "download-payslip").map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT pe.*, u.name AS employee_name, u.email AS employee_email \
                     FROM payroll_entries pe LEFT JOIN users u ON u.id = pe.employee_id \
                     WHERE pe.id = $1 AND pe.created_by = $2) t",
                )
                .bind(id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                row.ok_or_else(|| AppError::not_found("payroll entry"))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn hrm_dashboard(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/dashboard";
    require_any(&state, &actor, &["manage-hrm-dashboard", "manage-hrm", "manage-employees"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let employees: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees WHERE created_by = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let departments: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM departments WHERE created_by = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let branches: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM branches WHERE created_by = $1")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let pending_leaves: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_applications WHERE created_by = $1 AND status = 'pending'")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                let present_today: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attendances WHERE created_by = $1 AND date = CURRENT_DATE AND status = 'present'")
                    .bind(actor.company_id).fetch_one(&mut **tx).await.map_err(pg)?;
                Ok(json!({
                    "employees": employees, "departments": departments, "branches": branches,
                    "pending_leave_applications": pending_leaves, "present_today": present_today,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn hrm_mobile_home(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/home";
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let employee: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM employees WHERE user_id = $1 AND created_by = $2 LIMIT 1) t",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let shift_id = employee
                    .as_ref()
                    .and_then(|e| e.get("shift"))
                    .and_then(Value::as_i64);
                let shift: Option<Value> = if let Some(shift_id) = shift_id {
                    sqlx::query_scalar(
                        "SELECT row_to_json(t) FROM (SELECT id, shift_name, is_night_shift FROM shifts WHERE id = $1 AND created_by = $2) t",
                    )
                    .bind(shift_id)
                    .bind(actor.company_id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(pg)?
                } else {
                    None
                };
                let pending: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM attendances WHERE employee_id = $1 AND created_by = $2 \
                     AND clock_in IS NOT NULL AND clock_out IS NULL ORDER BY clock_in DESC LIMIT 1) t",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let today: Option<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM attendances WHERE employee_id = $1 AND created_by = $2 \
                     AND date = CURRENT_DATE ORDER BY id DESC LIMIT 1) t",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let active = pending.clone().or_else(|| today.clone());
                let leaves: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT la.id, lt.name AS title, la.start_date::text, la.end_date::text, COALESCE(la.reason, '') AS reason \
                     FROM leave_applications la LEFT JOIN leave_types lt ON lt.id = la.leave_type_id \
                     WHERE la.employee_id = $1 AND la.created_by = $2 AND la.status = 'approved' \
                     AND la.start_date <= CURRENT_DATE AND la.end_date >= CURRENT_DATE ORDER BY la.id) t",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let holidays: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, start_date::text, end_date::text FROM holidays \
                     WHERE created_by = $1 AND start_date <= CURRENT_DATE AND end_date >= CURRENT_DATE ORDER BY id) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let announcements: Vec<Value> = sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, title, start_date, end_date, description FROM announcements \
                     WHERE created_by = $1 AND status = 'active' AND start_date <= CURRENT_DATE AND end_date >= CURRENT_DATE ORDER BY id DESC) t",
                )
                .bind(actor.company_id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                let working_days_raw: Option<String> = sqlx::query_scalar(
                    "SELECT value FROM settings WHERE key = 'working_days' AND created_by = $1 LIMIT 1",
                )
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let working_days: Vec<i64> = working_days_raw
                    .and_then(|v| serde_json::from_str(&v).ok())
                    .unwrap_or_else(|| vec![1, 2, 3, 4, 5]);
                let today_dow: i64 = sqlx::query_scalar("SELECT EXTRACT(DOW FROM CURRENT_DATE)::bigint")
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(pg)?;
                let is_working_day = working_days.contains(&today_dow);
                let is_on_leave = !leaves.is_empty();
                let is_holiday = !holidays.is_empty();
                let is_clockin = pending.is_some();
                let day_names = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
                let mut working_day_names = serde_json::Map::new();
                for day in &working_days {
                    if let Some(name) = day_names.get(*day as usize) {
                        working_day_names.insert(day.to_string(), json!(name));
                    }
                }
                let total_hour = active
                    .as_ref()
                    .and_then(|a| a.get("total_hour"))
                    .and_then(Value::as_f64)
                    .map(|h| format!("{h:.2} hours"));
                Ok(json!({
                    "is_clockin": if is_clockin { 1 } else { 0 },
                    "attendance_id": active.as_ref().and_then(|a| a.get("id")).cloned().unwrap_or(json!(0)),
                    "clock_in": active.as_ref().and_then(|a| a.get("clock_in")).cloned().unwrap_or(Value::Null),
                    "clock_out": active.as_ref().and_then(|a| a.get("clock_out")).cloned().unwrap_or(Value::Null),
                    "can_clock": is_working_day && !is_on_leave && !is_holiday,
                    "total_hour": total_hour,
                    "is_holiday": is_holiday,
                    "is_on_leave": is_on_leave,
                    "is_working_day": is_working_day,
                    "announcements": announcements,
                    "holidays": holidays,
                    "leaves": leaves,
                    "shift": shift,
                    "employee": employee,
                    "working_days": Value::Object(working_day_names),
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn hrm_mobile_events(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/events";
    let month = body.get("month").and_then(Value::as_i64);
    let year = body.get("year").and_then(Value::as_i64);
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let sql = if month.is_some() && year.is_some() {
                    "SELECT row_to_json(t) FROM (\
                     SELECT e.*, et.event_type FROM events e \
                     LEFT JOIN event_types et ON et.id = e.event_type_id \
                     WHERE e.created_by = $1 AND (\
                       (EXTRACT(MONTH FROM e.start_date) = $2 AND EXTRACT(YEAR FROM e.start_date) = $3) OR \
                       (EXTRACT(MONTH FROM e.end_date) = $2 AND EXTRACT(YEAR FROM e.end_date) = $3)\
                     ) ORDER BY e.id DESC) t"
                } else {
                    "SELECT row_to_json(t) FROM (\
                     SELECT e.*, et.event_type FROM events e \
                     LEFT JOIN event_types et ON et.id = e.event_type_id \
                     WHERE e.created_by = $1 ORDER BY e.id DESC) t"
                };
                let mut q = sqlx::query_scalar(sql).bind(actor.company_id);
                if let (Some(month), Some(year)) = (month, year) {
                    q = q.bind(month).bind(year);
                }
                q.fetch_all(&mut **tx).await.map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn hrm_mobile_holidays(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/holidays-list";
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT id, name, start_date::text, end_date::text FROM holidays \
                     WHERE created_by = $1 ORDER BY id DESC) t",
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

async fn hrm_mobile_attendance_history(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/attendence-history";
    let monthly = body.get("type").and_then(Value::as_str) == Some("monthly");
    let month = if monthly {
        body.get("month").and_then(Value::as_i64)
    } else {
        None
    };
    let year = body.get("year").and_then(Value::as_i64);
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (\
                     SELECT a.date::text AS date, a.id, a.status, a.clock_in, a.clock_out, \
                     COALESCE(ROUND(a.total_hour, 2)::text, '0') || ' hours' AS total_hours \
                     FROM attendances a \
                     WHERE a.employee_id = $1 AND a.created_by = $2 \
                     AND EXTRACT(MONTH FROM a.date)::int = COALESCE($3::int, EXTRACT(MONTH FROM CURRENT_DATE)::int) \
                     AND EXTRACT(YEAR FROM a.date)::int = COALESCE($4::int, EXTRACT(YEAR FROM CURRENT_DATE)::int) \
                     ORDER BY a.date DESC, a.id DESC) t",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .bind(month)
                .bind(year)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn hrm_mobile_clock(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let kind = body.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "clockin" => clock_in(State(state), Extension(actor)).await,
        "clockout" => clock_out(State(state), Extension(actor)).await,
        _ => Err(problem_response(
            &AppError::validation("type must be clockin or clockout"),
            Some("/api/v1/hrm/mobile/clock-in-out"),
        )),
    }
}

async fn hrm_mobile_leaves(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/get-leaves";
    require_any(
        &state,
        &actor,
        &[
            "manage-leave-applications",
            "manage-any-leave-applications",
            "manage-own-leave-applications",
        ],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (\
                     SELECT la.id, la.employee_id, la.start_date::text, la.end_date::text, la.total_days, la.status, \
                     la.reason, la.approver_comment, la.leave_type_id, la.attachment, la.created_by, lt.name AS leave_type_name \
                     FROM leave_applications la LEFT JOIN leave_types lt ON lt.id = la.leave_type_id \
                     WHERE la.created_by = $1 ORDER BY la.id DESC) t",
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

async fn hrm_mobile_leave_types(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/get-leaves-types";
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let rows: Vec<(i64, String, Option<String>, i64, i64, i64)> = sqlx::query_as(
                    "SELECT lt.id, lt.name, lt.description, COALESCE(lt.max_days_per_year, 0)::bigint, \
                     COALESCE(SUM(la.total_days) FILTER (WHERE la.status = 'approved'), 0)::bigint, \
                     COALESCE(SUM(la.total_days) FILTER (WHERE la.status = 'pending'), 0)::bigint \
                     FROM leave_types lt \
                     LEFT JOIN leave_applications la ON la.leave_type_id = lt.id AND la.employee_id = $2 \
                       AND la.created_by = $1 AND EXTRACT(YEAR FROM la.start_date) = EXTRACT(YEAR FROM CURRENT_DATE) \
                     WHERE lt.created_by = $1 \
                     GROUP BY lt.id, lt.name, lt.description, lt.max_days_per_year ORDER BY lt.id DESC",
                )
                .bind(actor.company_id)
                .bind(actor.user.id)
                .fetch_all(&mut **tx)
                .await
                .map_err(pg)?;
                Ok(rows
                    .into_iter()
                    .map(|(id, name, description, total, approved, pending)| {
                        let used = approved + pending;
                        json!({
                            "id": id,
                            "name": name,
                            "description": description,
                            "leave_balance": {
                                "total_leaves": total,
                                "approved_leaves": approved,
                                "pending_leaves": pending,
                                "used_leaves": used,
                                "available_leaves": total - used,
                            }
                        })
                    })
                    .collect())
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn hrm_mobile_leave_request(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Json(body): Json<Value>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/mobile/leave-request";
    require(&state, &actor, "create-leave-applications")
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let leave_type_id = body.get("leave_type_id").and_then(Value::as_i64);
    let start_date = text("start_date");
    let end_date = text("end_date");
    let reason = text("reason");
    if leave_type_id.is_none() || start_date.is_empty() || end_date.is_empty() || reason.is_empty() {
        return Err(problem_response(
            &AppError::validation("leave_type_id, start_date, end_date, and reason are required"),
            Some(err_uri),
        ));
    }
    let leave_type_id = leave_type_id.unwrap_or_default();
    let attachment = body
        .get("attachment")
        .and_then(Value::as_str)
        .map(str::to_string);
    let actor = actor.clone();
    let row: Value = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let total_days: i64 =
                    sqlx::query_scalar("SELECT (($2::date - $1::date) + 1)::bigint")
                        .bind(&start_date)
                        .bind(&end_date)
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(pg)?;
                if total_days <= 0 {
                    return Err(AppError::validation("end_date must be on or after start_date"));
                }
                let max_days: Option<i64> = sqlx::query_scalar(
                    "SELECT max_days_per_year::bigint FROM leave_types WHERE id = $1 AND created_by = $2",
                )
                .bind(leave_type_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some(max_days) = max_days else {
                    return Err(AppError::validation("Invalid leave type selected."));
                };
                let overlap: Option<(String, String)> = sqlx::query_as(
                    "SELECT start_date::text, end_date::text FROM leave_applications \
                     WHERE employee_id = $1 AND created_by = $2 AND status IN ('approved','pending') \
                     AND start_date <= $4::date AND end_date >= $3::date ORDER BY id LIMIT 1",
                )
                .bind(actor.user.id)
                .bind(actor.company_id)
                .bind(&start_date)
                .bind(&end_date)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                if let Some((from, to)) = overlap {
                    return Err(AppError::conflict(format!(
                        "Leave already applied for overlapping dates from {from} to {to}"
                    )));
                }
                let used: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(total_days), 0)::bigint FROM leave_applications \
                     WHERE employee_id = $1 AND leave_type_id = $2 AND created_by = $3 \
                     AND status IN ('approved','pending') AND EXTRACT(YEAR FROM start_date) = EXTRACT(YEAR FROM $4::date)",
                )
                .bind(actor.user.id)
                .bind(leave_type_id)
                .bind(actor.company_id)
                .bind(&start_date)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)?;
                let available = max_days - used;
                if total_days > available {
                    return Err(AppError::validation(format!(
                        "Insufficient leave balance. Available Leave:{available}, Requested Leave:{total_days}"
                    )));
                }
                sqlx::query_scalar(
                    "INSERT INTO leave_applications (start_date, end_date, total_days, reason, status, employee_id, \
                     leave_type_id, attachment, creator_id, created_by, created_at, updated_at) \
                     VALUES ($1::date, $2::date, $3::int, $4, 'pending', $5, $6, $7, $5, $8, now(), now()) \
                     RETURNING row_to_json(leave_applications)",
                )
                .bind(&start_date)
                .bind(&end_date)
                .bind(total_days)
                .bind(&reason)
                .bind(actor.user.id)
                .bind(leave_type_id)
                .bind(attachment.as_deref())
                .bind(actor.company_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn hrm_simple_list(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    sql: &'static str,
    perm: &'static str,
    err_uri: &'static str,
    bind_id: Option<i64>,
) -> Result<Response, Response> {
    require_any(&state, &actor, &[perm, "manage-hrm-dashboard", "manage-employees"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let mut q = sqlx::query_scalar(sql).bind(actor.company_id);
                if let Some(id) = bind_id {
                    q = q.bind(id);
                }
                q.fetch_all(&mut **tx).await.map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(rows))).into_response())
}

async fn hrm_warning_bies(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(_id): Path<i64>,
) -> Result<Response, Response> {
    hrm_simple_list(
        State(state),
        Extension(actor),
        "SELECT row_to_json(t) FROM (SELECT id, name, email FROM users WHERE created_by = $1 ORDER BY id) t",
        "manage-warnings",
        "/api/v1/hrm/users/{id}/warning-bies",
        None,
    )
    .await
}

async fn hrm_warning_types_for_user(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(_id): Path<i64>,
) -> Result<Response, Response> {
    hrm_simple_list(
        State(state),
        Extension(actor),
        "SELECT row_to_json(t) FROM (SELECT id, warning_type_name FROM warning_types WHERE created_by = $1 ORDER BY id) t",
        "manage-warnings",
        "/api/v1/hrm/users/{id}/warning-types",
        None,
    )
    .await
}

async fn hrm_transfer_show(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/employee-transfers/{id}/show";
    require_any(&state, &actor, &["manage-employee-transfers", "manage-employees"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let row: Option<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT * FROM employee_transfers WHERE id = $1 AND created_by = $2) t",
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
        return Err(problem_response(&AppError::not_found("employee transfer"), Some(err_uri)));
    };
    Ok(Json(json!(Envelope::ok(row))).into_response())
}

async fn hrm_event_calendar(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
) -> Result<Response, Response> {
    hrm_simple_list(
        State(state),
        Extension(actor),
        "SELECT row_to_json(t) FROM (SELECT e.*, et.event_type FROM events e \
         LEFT JOIN event_types et ON et.id = e.event_type_id \
         WHERE e.created_by = $1 ORDER BY e.start_date, e.id) t",
        "manage-events",
        "/api/v1/hrm/events/event-calendar",
        None,
    )
    .await
}

async fn hrm_event_approved_bies(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(_id): Path<i64>,
) -> Result<Response, Response> {
    hrm_simple_list(
        State(state),
        Extension(actor),
        "SELECT row_to_json(t) FROM (SELECT id, name, email FROM users WHERE created_by = $1 ORDER BY id) t",
        "manage-events",
        "/api/v1/hrm/event-types/{id}/approved-bies",
        None,
    )
    .await
}

async fn hrm_user_leave_types(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(_id): Path<i64>,
) -> Result<Response, Response> {
    hrm_simple_list(
        State(state),
        Extension(actor),
        "SELECT row_to_json(t) FROM (SELECT * FROM leave_types WHERE created_by = $1 ORDER BY id) t",
        "manage-leave-applications",
        "/api/v1/hrm/users/{id}/leave_types",
        None,
    )
    .await
}

async fn hrm_employee_shifts(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path(id): Path<i64>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/employees/{id}/shifts";
    require_any(&state, &actor, &["manage-employees", "edit-employees"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let rows: Vec<Value> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "SELECT row_to_json(t) FROM (SELECT s.* FROM shifts s \
                     JOIN employees e ON e.shift = s.id \
                     WHERE e.id = $1 AND e.created_by = $2 AND s.created_by = $2 ORDER BY s.id) t",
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

async fn hrm_leave_balance_for(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((employee_id, leave_type_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/leave-balance/{employee_id}/{leave_type_id}";
    require_any(
        &state,
        &actor,
        &["manage-leave-balance", "manage-any-leave-balance", "manage-own-leave-balance", "manage-leave-applications"],
    )
    .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let data = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                let row: Option<(i64, i64, i64)> = sqlx::query_as(
                    "SELECT COALESCE(lt.max_days_per_year, 0)::bigint, \
                     COALESCE(SUM(la.total_days) FILTER (WHERE la.status = 'approved'), 0)::bigint, \
                     COALESCE(SUM(la.total_days) FILTER (WHERE la.status = 'pending'), 0)::bigint \
                     FROM leave_types lt \
                     LEFT JOIN leave_applications la ON la.leave_type_id = lt.id \
                       AND la.employee_id = $2 AND la.created_by = $1 \
                       AND EXTRACT(YEAR FROM la.start_date) = EXTRACT(YEAR FROM CURRENT_DATE) \
                     WHERE lt.id = $3 AND lt.created_by = $1 \
                     GROUP BY lt.id, lt.max_days_per_year",
                )
                .bind(actor.company_id)
                .bind(employee_id)
                .bind(leave_type_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)?;
                let Some((total, approved, pending)) = row else {
                    return Err(AppError::not_found("leave type"));
                };
                let used = approved + pending;
                Ok(json!({
                    "employee_id": employee_id,
                    "leave_type_id": leave_type_id,
                    "total_leaves": total,
                    "approved_leaves": approved,
                    "pending_leaves": pending,
                    "used_leaves": used,
                    "available_leaves": total - used,
                }))
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    Ok(Json(json!(Envelope::ok(data))).into_response())
}

async fn hrm_employee_document_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((employee_id, document_id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    let err_uri = "/api/v1/hrm/employees/{employee_id}/documents/{document_id}";
    require_any(&state, &actor, &["delete-employees", "edit-employees", "manage-employees"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(
                    "DELETE FROM employee_documents WHERE id = $1 AND user_id = $2 AND created_by = $3 RETURNING id",
                )
                .bind(document_id)
                .bind(employee_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("employee document"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"deleted": true, "id": document_id})))).into_response())
}

async fn hrm_nested_employee_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((employee_id, item_id)): Path<(i64, i64)>,
    table: &'static str,
    err_uri: &'static str,
    perm: &'static str,
) -> Result<Response, Response> {
    require_any(&state, &actor, &[perm, "manage-employees"])
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    let actor = actor.clone();
    let deleted: Option<i64> = state
        .pool
        .with_tenant(actor.tenant_id, move |tx| {
            Box::pin(async move {
                sqlx::query_scalar(&format!(
                    "DELETE FROM {table} WHERE id = $1 AND employee_id = $2 AND created_by = $3 RETURNING id"
                ))
                .bind(item_id)
                .bind(employee_id)
                .bind(actor.company_id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(pg)
            })
        })
        .await
        .map_err(|e| problem_response(&e, Some(err_uri)))?;
    if deleted.is_none() {
        return Err(problem_response(&AppError::not_found("hrm record"), Some(err_uri)));
    }
    Ok(Json(json!(Envelope::ok(json!({"deleted": true, "id": item_id})))).into_response())
}

async fn hrm_deduction_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((employee_id, id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    hrm_nested_employee_delete(
        State(state),
        Extension(actor),
        Path((employee_id, id)),
        "deductions",
        "/api/v1/hrm/deductions/{employee_id}/{id}",
        "delete-deductions",
    )
    .await
}

async fn hrm_loan_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((employee_id, id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    hrm_nested_employee_delete(
        State(state),
        Extension(actor),
        Path((employee_id, id)),
        "loans",
        "/api/v1/hrm/loans/{employee_id}/{id}",
        "delete-loans",
    )
    .await
}

async fn hrm_overtime_delete(
    State(state): State<ErpState>,
    Extension(actor): Extension<AuthenticatedActor>,
    Path((employee_id, id)): Path<(i64, i64)>,
) -> Result<Response, Response> {
    hrm_nested_employee_delete(
        State(state),
        Extension(actor),
        Path((employee_id, id)),
        "overtimes",
        "/api/v1/hrm/overtimes/{employee_id}/{id}",
        "delete-overtimes",
    )
    .await
}

pub fn router(state: ErpState) -> Router {
    let protected = Router::new()
        .merge(crud_routes(&BRANCHES))
        .merge(crud_routes(&SHIFTS))
        .merge(crud_routes(&DEPARTMENTS))
        .merge(crud_routes(&DESIGNATIONS))
        .merge(crud_routes(&EMPLOYEE_DOCUMENT_TYPES))
        .merge(crud_routes(&EMPLOYEES))
        .merge(crud_routes(&AWARD_TYPES))
        .merge(crud_routes(&AWARDS))
        .merge(crud_routes(&PROMOTIONS))
        .merge(crud_routes(&EMPLOYEE_DOCUMENTS))
        .merge(crud_routes(&RESIGNATIONS))
        .merge(crud_routes(&TERMINATION_TYPES))
        .merge(crud_routes(&TERMINATIONS))
        .merge(crud_routes(&WARNING_TYPES))
        .merge(crud_routes(&WARNINGS))
        .merge(crud_routes(&COMPLAINT_TYPES))
        .merge(crud_routes(&COMPLAINTS))
        .merge(crud_routes(&EMPLOYEE_TRANSFERS))
        .merge(crud_routes(&HOLIDAY_TYPES))
        .merge(crud_routes(&HOLIDAYS))
        .merge(crud_routes(&DOCUMENT_CATEGORIES))
        .merge(crud_routes(&HRM_DOCUMENTS))
        .merge(crud_routes(&ACKNOWLEDGMENTS))
        .merge(crud_routes(&ANNOUNCEMENT_CATEGORIES))
        .merge(crud_routes(&ANNOUNCEMENTS))
        .merge(crud_routes(&ANNOUNCEMENT_DEPARTMENTS))
        .merge(crud_routes(&EVENT_TYPES))
        .merge(crud_routes(&EVENTS))
        .merge(crud_routes(&EVENT_DEPARTMENTS))
        .merge(crud_routes(&LEAVE_TYPES))
        .merge(crud_routes(&LEAVE_APPLICATIONS))
        .merge(crud_routes(&ATTENDANCES))
        .merge(crud_routes(&ALLOWANCE_TYPES))
        .merge(crud_routes(&DEDUCTION_TYPES))
        .merge(crud_routes(&LOAN_TYPES))
        .merge(crud_routes(&PAYROLLS))
        .merge(crud_routes(&DEDUCTIONS))
        .merge(crud_routes(&LOANS))
        .merge(crud_routes(&OVERTIMES))
        .merge(crud_routes(&ALLOWANCES))
        .merge(crud_routes(&IP_RESTRICTS))
        .route("/api/v1/hrm/leave-applications/{id}/status", put(leave_status))
        .route("/api/v1/hrm/promotions/{id}/status", put(promotion_status))
        .route("/api/v1/hrm/resignations/{id}/status/{status}", put(resignation_status))
        .route("/api/v1/hrm/terminations/{id}/status", put(termination_status))
        .route("/api/v1/hrm/warnings/{id}/response", put(warning_response))
        .route("/api/v1/hrm/complaints/{id}/status", put(complaint_status))
        .route("/api/v1/hrm/employee-transfers/{id}/status", put(transfer_status))
        .route("/api/v1/hrm/documents/{id}/status", put(document_status))
        .route("/api/v1/hrm/acknowledgments/{id}/status", put(ack_status))
        .route("/api/v1/hrm/announcements/{id}/status", put(announcement_status))
        .route("/api/v1/hrm/events/{id}/status-update", put(event_status))
        .route("/api/v1/hrm/working-days", get(working_days_get).put(working_days_update))
        .route("/api/v1/hrm/ip-restricts/toggle-setting", post(ip_toggle))
        .route("/api/v1/hrm/attendances/clock-in", post(clock_in))
        .route("/api/v1/hrm/attendances/clock-out", post(clock_out))
        .route("/api/v1/hrm/attendances/clock-status", get(clock_status))
        .route("/api/v1/hrm/leave-balance", get(leave_balance))
        .route("/api/v1/hrm/set-salary", get(set_salary_index))
        .route("/api/v1/hrm/set-salary/{id}", get(set_salary_show).put(set_salary_update))
        .route("/api/v1/hrm/payrolls/{id}/run", post(payroll_run))
        .route("/api/v1/hrm/payroll-entries/{id}", axum::routing::delete(payroll_entry_delete))
        .route("/api/v1/hrm/payroll-entries/{id}/pay", patch(payroll_entry_pay))
        .route("/api/v1/hrm/payroll-entries/{id}/print", get(payroll_entry_print))
        .route("/api/v1/hrm/dashboard", get(hrm_dashboard))
        .route("/api/v1/dashboard/hrm", get(hrm_dashboard))
        .route("/api/v1/hrm/users/{id}/warning-bies", get(hrm_warning_bies))
        .route("/api/v1/hrm/users/{id}/warning-types", get(hrm_warning_types_for_user))
        .route("/api/v1/hrm/employee-transfers/{id}/show", get(hrm_transfer_show))
        .route("/api/v1/hrm/events/event-calendar", get(hrm_event_calendar))
        .route("/api/v1/hrm/event-types/{id}/approved-bies", get(hrm_event_approved_bies))
        .route("/api/v1/hrm/users/{id}/leave_types", get(hrm_user_leave_types))
        .route("/api/v1/hrm/employees/{id}/shifts", get(hrm_employee_shifts))
        .route("/api/v1/hrm/leave-balance/{employee_id}/{leave_type_id}", get(hrm_leave_balance_for))
        .route("/api/v1/hrm/employees/{employee_id}/documents/{document_id}", delete(hrm_employee_document_delete))
        .route("/api/v1/hrm/deductions/{employee_id}/{id}", delete(hrm_deduction_delete))
        .route("/api/v1/hrm/loans/{employee_id}/{id}", delete(hrm_loan_delete))
        .route("/api/v1/hrm/overtimes/{employee_id}/{id}", delete(hrm_overtime_delete))
        .route("/api/v1/hrm/mobile/home", get(hrm_mobile_home))
        .route("/api/v1/hrm/mobile/events", post(hrm_mobile_events))
        .route("/api/v1/hrm/mobile/holidays-list", get(hrm_mobile_holidays))
        .route("/api/v1/hrm/mobile/attendence-history", post(hrm_mobile_attendance_history))
        .route("/api/v1/hrm/mobile/clock-in-out", post(hrm_mobile_clock))
        .route("/api/v1/hrm/mobile/get-leaves", get(hrm_mobile_leaves))
        .route("/api/v1/hrm/mobile/leave-request", post(hrm_mobile_leave_request))
        .route("/api/v1/hrm/mobile/get-leaves-types", get(hrm_mobile_leave_types))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));
    protected.with_state(state)
}
