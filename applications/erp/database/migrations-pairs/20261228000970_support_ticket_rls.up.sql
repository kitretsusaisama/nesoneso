-- WorkDo SupportTicket tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE support_ticket_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_ticket_settings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_ticket_settings_tenant_isolation ON support_ticket_settings;
CREATE POLICY support_ticket_settings_tenant_isolation ON support_ticket_settings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE support_ticket_custom_pages ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_ticket_custom_pages FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_ticket_custom_pages_tenant_isolation ON support_ticket_custom_pages;
CREATE POLICY support_ticket_custom_pages_tenant_isolation ON support_ticket_custom_pages
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE support_ticket_quick_links ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_ticket_quick_links FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_ticket_quick_links_tenant_isolation ON support_ticket_quick_links;
CREATE POLICY support_ticket_quick_links_tenant_isolation ON support_ticket_quick_links
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE support_contacts ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_contacts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_contacts_tenant_isolation ON support_contacts;
CREATE POLICY support_contacts_tenant_isolation ON support_contacts
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE ticket_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE ticket_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ticket_categories_tenant_isolation ON ticket_categories;
CREATE POLICY ticket_categories_tenant_isolation ON ticket_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE tickets ENABLE ROW LEVEL SECURITY;
ALTER TABLE tickets FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tickets_tenant_isolation ON tickets;
CREATE POLICY tickets_tenant_isolation ON tickets
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE support_ticket_conversions ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_ticket_conversions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_ticket_conversions_tenant_isolation ON support_ticket_conversions;
CREATE POLICY support_ticket_conversions_tenant_isolation ON support_ticket_conversions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE support_ticket_faqs ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_ticket_faqs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_ticket_faqs_tenant_isolation ON support_ticket_faqs;
CREATE POLICY support_ticket_faqs_tenant_isolation ON support_ticket_faqs
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE support_ticket_knowledge_bases ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_ticket_knowledge_bases FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS support_ticket_knowledge_bases_tenant_isolation ON support_ticket_knowledge_bases;
CREATE POLICY support_ticket_knowledge_bases_tenant_isolation ON support_ticket_knowledge_bases
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE knowledge_base_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE knowledge_base_categories FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS knowledge_base_categories_tenant_isolation ON knowledge_base_categories;
CREATE POLICY knowledge_base_categories_tenant_isolation ON knowledge_base_categories
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE ticket_fields ENABLE ROW LEVEL SECURITY;
ALTER TABLE ticket_fields FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ticket_fields_tenant_isolation ON ticket_fields;
CREATE POLICY ticket_fields_tenant_isolation ON ticket_fields
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE ticket_field_values ENABLE ROW LEVEL SECURITY;
ALTER TABLE ticket_field_values FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ticket_field_values_tenant_isolation ON ticket_field_values;
CREATE POLICY ticket_field_values_tenant_isolation ON ticket_field_values
    USING (EXISTS (SELECT 1 FROM tickets t WHERE t.id = ticket_field_values.record_id AND t.created_by = erp_current_company_id()))
    WITH CHECK (EXISTS (SELECT 1 FROM tickets t WHERE t.id = ticket_field_values.record_id AND t.created_by = erp_current_company_id()));

