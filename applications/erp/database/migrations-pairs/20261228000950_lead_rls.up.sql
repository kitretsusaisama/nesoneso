-- WorkDo Lead CRM tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE pipelines ENABLE ROW LEVEL SECURITY;
ALTER TABLE pipelines FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS pipelines_tenant_isolation ON pipelines;
CREATE POLICY pipelines_tenant_isolation ON pipelines
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE lead_stages ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_stages FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_stages_tenant_isolation ON lead_stages;
CREATE POLICY lead_stages_tenant_isolation ON lead_stages
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE deal_stages ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_stages FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_stages_tenant_isolation ON deal_stages;
CREATE POLICY deal_stages_tenant_isolation ON deal_stages
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE labels ENABLE ROW LEVEL SECURITY;
ALTER TABLE labels FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS labels_tenant_isolation ON labels;
CREATE POLICY labels_tenant_isolation ON labels
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE sources ENABLE ROW LEVEL SECURITY;
ALTER TABLE sources FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS sources_tenant_isolation ON sources;
CREATE POLICY sources_tenant_isolation ON sources
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE leads ENABLE ROW LEVEL SECURITY;
ALTER TABLE leads FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS leads_tenant_isolation ON leads;
CREATE POLICY leads_tenant_isolation ON leads
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE lead_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_tasks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_tasks_tenant_isolation ON lead_tasks;
CREATE POLICY lead_tasks_tenant_isolation ON lead_tasks
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE lead_discussions ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_discussions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_discussions_tenant_isolation ON lead_discussions;
CREATE POLICY lead_discussions_tenant_isolation ON lead_discussions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE deals ENABLE ROW LEVEL SECURITY;
ALTER TABLE deals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deals_tenant_isolation ON deals;
CREATE POLICY deals_tenant_isolation ON deals
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE deal_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_tasks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_tasks_tenant_isolation ON deal_tasks;
CREATE POLICY deal_tasks_tenant_isolation ON deal_tasks
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE deal_discussions ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_discussions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_discussions_tenant_isolation ON deal_discussions;
CREATE POLICY deal_discussions_tenant_isolation ON deal_discussions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE user_leads ENABLE ROW LEVEL SECURITY;
ALTER TABLE user_leads FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS user_leads_tenant_isolation ON user_leads;
CREATE POLICY user_leads_tenant_isolation ON user_leads
    USING (EXISTS (SELECT 1 FROM leads l WHERE l.id = user_leads.lead_id AND l.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM leads l WHERE l.id = user_leads.lead_id AND l.created_by = erp_current_company_id()));

ALTER TABLE user_deals ENABLE ROW LEVEL SECURITY;
ALTER TABLE user_deals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS user_deals_tenant_isolation ON user_deals;
CREATE POLICY user_deals_tenant_isolation ON user_deals
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = user_deals.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = user_deals.deal_id AND d.created_by = erp_current_company_id()));

ALTER TABLE client_deals ENABLE ROW LEVEL SECURITY;
ALTER TABLE client_deals FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS client_deals_tenant_isolation ON client_deals;
CREATE POLICY client_deals_tenant_isolation ON client_deals
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = client_deals.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = client_deals.deal_id AND d.created_by = erp_current_company_id()));

ALTER TABLE client_permissions ENABLE ROW LEVEL SECURITY;
ALTER TABLE client_permissions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS client_permissions_tenant_isolation ON client_permissions;
CREATE POLICY client_permissions_tenant_isolation ON client_permissions
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = client_permissions.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = client_permissions.deal_id AND d.created_by = erp_current_company_id()));

ALTER TABLE lead_calls ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_calls FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_calls_tenant_isolation ON lead_calls;
CREATE POLICY lead_calls_tenant_isolation ON lead_calls
    USING (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_calls.lead_id AND l.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_calls.lead_id AND l.created_by = erp_current_company_id()));

ALTER TABLE lead_emails ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_emails FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_emails_tenant_isolation ON lead_emails;
CREATE POLICY lead_emails_tenant_isolation ON lead_emails
    USING (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_emails.lead_id AND l.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_emails.lead_id AND l.created_by = erp_current_company_id()));

ALTER TABLE lead_files ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_files FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_files_tenant_isolation ON lead_files;
CREATE POLICY lead_files_tenant_isolation ON lead_files
    USING (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_files.lead_id AND l.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_files.lead_id AND l.created_by = erp_current_company_id()));

ALTER TABLE lead_activity_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE lead_activity_logs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS lead_activity_logs_tenant_isolation ON lead_activity_logs;
CREATE POLICY lead_activity_logs_tenant_isolation ON lead_activity_logs
    USING (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_activity_logs.lead_id AND l.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM leads l WHERE l.id = lead_activity_logs.lead_id AND l.created_by = erp_current_company_id()));

ALTER TABLE deal_calls ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_calls FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_calls_tenant_isolation ON deal_calls;
CREATE POLICY deal_calls_tenant_isolation ON deal_calls
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_calls.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_calls.deal_id AND d.created_by = erp_current_company_id()));

ALTER TABLE deal_emails ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_emails FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_emails_tenant_isolation ON deal_emails;
CREATE POLICY deal_emails_tenant_isolation ON deal_emails
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_emails.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_emails.deal_id AND d.created_by = erp_current_company_id()));

ALTER TABLE deal_files ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_files FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_files_tenant_isolation ON deal_files;
CREATE POLICY deal_files_tenant_isolation ON deal_files
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_files.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_files.deal_id AND d.created_by = erp_current_company_id()));

ALTER TABLE deal_activity_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE deal_activity_logs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS deal_activity_logs_tenant_isolation ON deal_activity_logs;
CREATE POLICY deal_activity_logs_tenant_isolation ON deal_activity_logs
    USING (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_activity_logs.deal_id AND d.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM deals d WHERE d.id = deal_activity_logs.deal_id AND d.created_by = erp_current_company_id()));

