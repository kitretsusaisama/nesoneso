-- WorkDo Hrm package tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE branches ENABLE ROW LEVEL SECURITY;
ALTER TABLE branches FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS branches_tenant_isolation ON branches;
CREATE POLICY branches_tenant_isolation ON branches
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE departments ENABLE ROW LEVEL SECURITY;
ALTER TABLE departments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS departments_tenant_isolation ON departments;
CREATE POLICY departments_tenant_isolation ON departments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE designations ENABLE ROW LEVEL SECURITY;
ALTER TABLE designations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS designations_tenant_isolation ON designations;
CREATE POLICY designations_tenant_isolation ON designations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE employee_document_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE employee_document_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS employee_document_types_tenant_isolation ON employee_document_types;
CREATE POLICY employee_document_types_tenant_isolation ON employee_document_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE shifts ENABLE ROW LEVEL SECURITY;
ALTER TABLE shifts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS shifts_tenant_isolation ON shifts;
CREATE POLICY shifts_tenant_isolation ON shifts
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE employees ENABLE ROW LEVEL SECURITY;
ALTER TABLE employees FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS employees_tenant_isolation ON employees;
CREATE POLICY employees_tenant_isolation ON employees
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE award_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE award_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS award_types_tenant_isolation ON award_types;
CREATE POLICY award_types_tenant_isolation ON award_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE awards ENABLE ROW LEVEL SECURITY;
ALTER TABLE awards FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS awards_tenant_isolation ON awards;
CREATE POLICY awards_tenant_isolation ON awards
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE promotions ENABLE ROW LEVEL SECURITY;
ALTER TABLE promotions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS promotions_tenant_isolation ON promotions;
CREATE POLICY promotions_tenant_isolation ON promotions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE employee_documents ENABLE ROW LEVEL SECURITY;
ALTER TABLE employee_documents FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS employee_documents_tenant_isolation ON employee_documents;
CREATE POLICY employee_documents_tenant_isolation ON employee_documents
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE resignations ENABLE ROW LEVEL SECURITY;
ALTER TABLE resignations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS resignations_tenant_isolation ON resignations;
CREATE POLICY resignations_tenant_isolation ON resignations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE termination_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE termination_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS termination_types_tenant_isolation ON termination_types;
CREATE POLICY termination_types_tenant_isolation ON termination_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE terminations ENABLE ROW LEVEL SECURITY;
ALTER TABLE terminations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS terminations_tenant_isolation ON terminations;
CREATE POLICY terminations_tenant_isolation ON terminations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE warning_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE warning_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warning_types_tenant_isolation ON warning_types;
CREATE POLICY warning_types_tenant_isolation ON warning_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE warnings ENABLE ROW LEVEL SECURITY;
ALTER TABLE warnings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warnings_tenant_isolation ON warnings;
CREATE POLICY warnings_tenant_isolation ON warnings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE complaint_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE complaint_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS complaint_types_tenant_isolation ON complaint_types;
CREATE POLICY complaint_types_tenant_isolation ON complaint_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE complaints ENABLE ROW LEVEL SECURITY;
ALTER TABLE complaints FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS complaints_tenant_isolation ON complaints;
CREATE POLICY complaints_tenant_isolation ON complaints
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE employee_transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE employee_transfers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS employee_transfers_tenant_isolation ON employee_transfers;
CREATE POLICY employee_transfers_tenant_isolation ON employee_transfers
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE holiday_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE holiday_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS holiday_types_tenant_isolation ON holiday_types;
CREATE POLICY holiday_types_tenant_isolation ON holiday_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE holidays ENABLE ROW LEVEL SECURITY;
ALTER TABLE holidays FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS holidays_tenant_isolation ON holidays;
CREATE POLICY holidays_tenant_isolation ON holidays
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE document_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE document_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS document_categories_tenant_isolation ON document_categories;
CREATE POLICY document_categories_tenant_isolation ON document_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE hrm_documents ENABLE ROW LEVEL SECURITY;
ALTER TABLE hrm_documents FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS hrm_documents_tenant_isolation ON hrm_documents;
CREATE POLICY hrm_documents_tenant_isolation ON hrm_documents
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE acknowledgments ENABLE ROW LEVEL SECURITY;
ALTER TABLE acknowledgments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS acknowledgments_tenant_isolation ON acknowledgments;
CREATE POLICY acknowledgments_tenant_isolation ON acknowledgments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE announcement_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE announcement_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS announcement_categories_tenant_isolation ON announcement_categories;
CREATE POLICY announcement_categories_tenant_isolation ON announcement_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE announcements ENABLE ROW LEVEL SECURITY;
ALTER TABLE announcements FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS announcements_tenant_isolation ON announcements;
CREATE POLICY announcements_tenant_isolation ON announcements
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE announcement_departments ENABLE ROW LEVEL SECURITY;
ALTER TABLE announcement_departments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS announcement_departments_tenant_isolation ON announcement_departments;
CREATE POLICY announcement_departments_tenant_isolation ON announcement_departments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE event_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE event_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS event_types_tenant_isolation ON event_types;
CREATE POLICY event_types_tenant_isolation ON event_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE events ENABLE ROW LEVEL SECURITY;
ALTER TABLE events FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS events_tenant_isolation ON events;
CREATE POLICY events_tenant_isolation ON events
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE event_departments ENABLE ROW LEVEL SECURITY;
ALTER TABLE event_departments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS event_departments_tenant_isolation ON event_departments;
CREATE POLICY event_departments_tenant_isolation ON event_departments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE leave_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE leave_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS leave_types_tenant_isolation ON leave_types;
CREATE POLICY leave_types_tenant_isolation ON leave_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE leave_applications ENABLE ROW LEVEL SECURITY;
ALTER TABLE leave_applications FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS leave_applications_tenant_isolation ON leave_applications;
CREATE POLICY leave_applications_tenant_isolation ON leave_applications
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE attendances ENABLE ROW LEVEL SECURITY;
ALTER TABLE attendances FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS attendances_tenant_isolation ON attendances;
CREATE POLICY attendances_tenant_isolation ON attendances
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE allowance_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE allowance_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS allowance_types_tenant_isolation ON allowance_types;
CREATE POLICY allowance_types_tenant_isolation ON allowance_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE deduction_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE deduction_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deduction_types_tenant_isolation ON deduction_types;
CREATE POLICY deduction_types_tenant_isolation ON deduction_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE loan_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE loan_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS loan_types_tenant_isolation ON loan_types;
CREATE POLICY loan_types_tenant_isolation ON loan_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE payrolls ENABLE ROW LEVEL SECURITY;
ALTER TABLE payrolls FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS payrolls_tenant_isolation ON payrolls;
CREATE POLICY payrolls_tenant_isolation ON payrolls
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE payroll_entries ENABLE ROW LEVEL SECURITY;
ALTER TABLE payroll_entries FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS payroll_entries_tenant_isolation ON payroll_entries;
CREATE POLICY payroll_entries_tenant_isolation ON payroll_entries
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE deductions ENABLE ROW LEVEL SECURITY;
ALTER TABLE deductions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deductions_tenant_isolation ON deductions;
CREATE POLICY deductions_tenant_isolation ON deductions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE loans ENABLE ROW LEVEL SECURITY;
ALTER TABLE loans FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS loans_tenant_isolation ON loans;
CREATE POLICY loans_tenant_isolation ON loans
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE overtimes ENABLE ROW LEVEL SECURITY;
ALTER TABLE overtimes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS overtimes_tenant_isolation ON overtimes;
CREATE POLICY overtimes_tenant_isolation ON overtimes
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE allowances ENABLE ROW LEVEL SECURITY;
ALTER TABLE allowances FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS allowances_tenant_isolation ON allowances;
CREATE POLICY allowances_tenant_isolation ON allowances
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE ip_restricts ENABLE ROW LEVEL SECURITY;
ALTER TABLE ip_restricts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ip_restricts_tenant_isolation ON ip_restricts;
CREATE POLICY ip_restricts_tenant_isolation ON ip_restricts
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

