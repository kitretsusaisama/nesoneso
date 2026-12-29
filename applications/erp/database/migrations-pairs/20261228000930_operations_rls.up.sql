-- Operations package tenant isolation for Quotation, POS, Goal, Performance, Training, Timesheet, ZoomMeeting, Webhook, BudgetPlanner, Contract, FormBuilder, and DoubleEntry. Existing Laravel columns are unchanged.
ALTER TABLE sales_quotations ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_quotations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_quotations_tenant_isolation ON sales_quotations;
CREATE POLICY sales_quotations_tenant_isolation ON sales_quotations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE pos ENABLE ROW LEVEL SECURITY;
ALTER TABLE pos FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS pos_tenant_isolation ON pos;
CREATE POLICY pos_tenant_isolation ON pos
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE pos_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE pos_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS pos_items_tenant_isolation ON pos_items;
CREATE POLICY pos_items_tenant_isolation ON pos_items
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE pos_payments ENABLE ROW LEVEL SECURITY;
ALTER TABLE pos_payments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS pos_payments_tenant_isolation ON pos_payments;
CREATE POLICY pos_payments_tenant_isolation ON pos_payments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE goal_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE goal_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS goal_categories_tenant_isolation ON goal_categories;
CREATE POLICY goal_categories_tenant_isolation ON goal_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE goals ENABLE ROW LEVEL SECURITY;
ALTER TABLE goals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS goals_tenant_isolation ON goals;
CREATE POLICY goals_tenant_isolation ON goals
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE goal_milestones ENABLE ROW LEVEL SECURITY;
ALTER TABLE goal_milestones FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS goal_milestones_tenant_isolation ON goal_milestones;
CREATE POLICY goal_milestones_tenant_isolation ON goal_milestones
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE goal_contributions ENABLE ROW LEVEL SECURITY;
ALTER TABLE goal_contributions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS goal_contributions_tenant_isolation ON goal_contributions;
CREATE POLICY goal_contributions_tenant_isolation ON goal_contributions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE goal_tracking ENABLE ROW LEVEL SECURITY;
ALTER TABLE goal_tracking FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS goal_tracking_tenant_isolation ON goal_tracking;
CREATE POLICY goal_tracking_tenant_isolation ON goal_tracking
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE performance_indicator_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE performance_indicator_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS performance_indicator_categories_tenant_isolation ON performance_indicator_categories;
CREATE POLICY performance_indicator_categories_tenant_isolation ON performance_indicator_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE performance_indicators ENABLE ROW LEVEL SECURITY;
ALTER TABLE performance_indicators FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS performance_indicators_tenant_isolation ON performance_indicators;
CREATE POLICY performance_indicators_tenant_isolation ON performance_indicators
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE performance_goal_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE performance_goal_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS performance_goal_types_tenant_isolation ON performance_goal_types;
CREATE POLICY performance_goal_types_tenant_isolation ON performance_goal_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE performance_employee_goals ENABLE ROW LEVEL SECURITY;
ALTER TABLE performance_employee_goals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS performance_employee_goals_tenant_isolation ON performance_employee_goals;
CREATE POLICY performance_employee_goals_tenant_isolation ON performance_employee_goals
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE performance_review_cycles ENABLE ROW LEVEL SECURITY;
ALTER TABLE performance_review_cycles FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS performance_review_cycles_tenant_isolation ON performance_review_cycles;
CREATE POLICY performance_review_cycles_tenant_isolation ON performance_review_cycles
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE performance_employee_reviews ENABLE ROW LEVEL SECURITY;
ALTER TABLE performance_employee_reviews FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS performance_employee_reviews_tenant_isolation ON performance_employee_reviews;
CREATE POLICY performance_employee_reviews_tenant_isolation ON performance_employee_reviews
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE training_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE training_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS training_types_tenant_isolation ON training_types;
CREATE POLICY training_types_tenant_isolation ON training_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE trainers ENABLE ROW LEVEL SECURITY;
ALTER TABLE trainers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS trainers_tenant_isolation ON trainers;
CREATE POLICY trainers_tenant_isolation ON trainers
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE trainings ENABLE ROW LEVEL SECURITY;
ALTER TABLE trainings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS trainings_tenant_isolation ON trainings;
CREATE POLICY trainings_tenant_isolation ON trainings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE training_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE training_tasks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS training_tasks_tenant_isolation ON training_tasks;
CREATE POLICY training_tasks_tenant_isolation ON training_tasks
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE training_feedback ENABLE ROW LEVEL SECURITY;
ALTER TABLE training_feedback FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS training_feedback_tenant_isolation ON training_feedback;
CREATE POLICY training_feedback_tenant_isolation ON training_feedback
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE timesheets ENABLE ROW LEVEL SECURITY;
ALTER TABLE timesheets FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS timesheets_tenant_isolation ON timesheets;
CREATE POLICY timesheets_tenant_isolation ON timesheets
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE zoom_meetings ENABLE ROW LEVEL SECURITY;
ALTER TABLE zoom_meetings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS zoom_meetings_tenant_isolation ON zoom_meetings;
CREATE POLICY zoom_meetings_tenant_isolation ON zoom_meetings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE webhooks ENABLE ROW LEVEL SECURITY;
ALTER TABLE webhooks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS webhooks_tenant_isolation ON webhooks;
CREATE POLICY webhooks_tenant_isolation ON webhooks
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE budget_periods ENABLE ROW LEVEL SECURITY;
ALTER TABLE budget_periods FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS budget_periods_tenant_isolation ON budget_periods;
CREATE POLICY budget_periods_tenant_isolation ON budget_periods
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE budgets ENABLE ROW LEVEL SECURITY;
ALTER TABLE budgets FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS budgets_tenant_isolation ON budgets;
CREATE POLICY budgets_tenant_isolation ON budgets
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE budget_allocations ENABLE ROW LEVEL SECURITY;
ALTER TABLE budget_allocations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS budget_allocations_tenant_isolation ON budget_allocations;
CREATE POLICY budget_allocations_tenant_isolation ON budget_allocations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE budget_monitorings ENABLE ROW LEVEL SECURITY;
ALTER TABLE budget_monitorings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS budget_monitorings_tenant_isolation ON budget_monitorings;
CREATE POLICY budget_monitorings_tenant_isolation ON budget_monitorings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contract_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE contract_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contract_types_tenant_isolation ON contract_types;
CREATE POLICY contract_types_tenant_isolation ON contract_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contracts ENABLE ROW LEVEL SECURITY;
ALTER TABLE contracts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contracts_tenant_isolation ON contracts;
CREATE POLICY contracts_tenant_isolation ON contracts
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contract_attachments ENABLE ROW LEVEL SECURITY;
ALTER TABLE contract_attachments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contract_attachments_tenant_isolation ON contract_attachments;
CREATE POLICY contract_attachments_tenant_isolation ON contract_attachments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contract_comments ENABLE ROW LEVEL SECURITY;
ALTER TABLE contract_comments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contract_comments_tenant_isolation ON contract_comments;
CREATE POLICY contract_comments_tenant_isolation ON contract_comments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contract_notes ENABLE ROW LEVEL SECURITY;
ALTER TABLE contract_notes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contract_notes_tenant_isolation ON contract_notes;
CREATE POLICY contract_notes_tenant_isolation ON contract_notes
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contract_renewals ENABLE ROW LEVEL SECURITY;
ALTER TABLE contract_renewals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contract_renewals_tenant_isolation ON contract_renewals;
CREATE POLICY contract_renewals_tenant_isolation ON contract_renewals
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE contract_signatures ENABLE ROW LEVEL SECURITY;
ALTER TABLE contract_signatures FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS contract_signatures_tenant_isolation ON contract_signatures;
CREATE POLICY contract_signatures_tenant_isolation ON contract_signatures
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE forms ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS forms_tenant_isolation ON forms;
CREATE POLICY forms_tenant_isolation ON forms
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE form_fields ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS form_fields_tenant_isolation ON form_fields;
CREATE POLICY form_fields_tenant_isolation ON form_fields
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE form_conversions ENABLE ROW LEVEL SECURITY;
ALTER TABLE form_conversions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS form_conversions_tenant_isolation ON form_conversions;
CREATE POLICY form_conversions_tenant_isolation ON form_conversions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE balance_sheets ENABLE ROW LEVEL SECURITY;
ALTER TABLE balance_sheets FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS balance_sheets_tenant_isolation ON balance_sheets;
CREATE POLICY balance_sheets_tenant_isolation ON balance_sheets
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE balance_sheet_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE balance_sheet_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS balance_sheet_items_tenant_isolation ON balance_sheet_items;
CREATE POLICY balance_sheet_items_tenant_isolation ON balance_sheet_items
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE balance_sheet_notes ENABLE ROW LEVEL SECURITY;
ALTER TABLE balance_sheet_notes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS balance_sheet_notes_tenant_isolation ON balance_sheet_notes;
CREATE POLICY balance_sheet_notes_tenant_isolation ON balance_sheet_notes
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE comparative_balance_sheets ENABLE ROW LEVEL SECURITY;
ALTER TABLE comparative_balance_sheets FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS comparative_balance_sheets_tenant_isolation ON comparative_balance_sheets;
CREATE POLICY comparative_balance_sheets_tenant_isolation ON comparative_balance_sheets
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE sales_quotation_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_quotation_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_quotation_items_tenant_isolation ON sales_quotation_items;
CREATE POLICY sales_quotation_items_tenant_isolation ON sales_quotation_items
    USING (EXISTS (SELECT 1 FROM sales_quotations q WHERE q.id = sales_quotation_items.quotation_id AND q.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_quotations q WHERE q.id = sales_quotation_items.quotation_id AND q.created_by = erp_current_company_id()));

ALTER TABLE sales_quotation_item_taxes ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales_quotation_item_taxes FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sales_quotation_item_taxes_tenant_isolation ON sales_quotation_item_taxes;
CREATE POLICY sales_quotation_item_taxes_tenant_isolation ON sales_quotation_item_taxes
    USING (EXISTS (SELECT 1 FROM sales_quotation_items i JOIN sales_quotations q ON q.id = i.quotation_id WHERE i.id = sales_quotation_item_taxes.item_id AND q.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM sales_quotation_items i JOIN sales_quotations q ON q.id = i.quotation_id WHERE i.id = sales_quotation_item_taxes.item_id AND q.created_by = erp_current_company_id()));

ALTER TABLE form_responses ENABLE ROW LEVEL SECURITY;
ALTER TABLE form_responses FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS form_responses_tenant_isolation ON form_responses;
CREATE POLICY form_responses_tenant_isolation ON form_responses
    USING (EXISTS (SELECT 1 FROM forms f WHERE f.id = form_responses.form_id AND f.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM forms f WHERE f.id = form_responses.form_id AND f.created_by = erp_current_company_id()));

