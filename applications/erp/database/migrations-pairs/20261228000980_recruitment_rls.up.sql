-- WorkDo Recruitment tenant isolation. Existing Laravel columns are unchanged.
ALTER TABLE job_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE job_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS job_types_tenant_isolation ON job_types;
CREATE POLICY job_types_tenant_isolation ON job_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE candidate_sources ENABLE ROW LEVEL SECURITY;
ALTER TABLE candidate_sources FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS candidate_sources_tenant_isolation ON candidate_sources;
CREATE POLICY candidate_sources_tenant_isolation ON candidate_sources
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE recruitment_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE recruitment_settings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS recruitment_settings_tenant_isolation ON recruitment_settings;
CREATE POLICY recruitment_settings_tenant_isolation ON recruitment_settings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE interview_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE interview_types FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS interview_types_tenant_isolation ON interview_types;
CREATE POLICY interview_types_tenant_isolation ON interview_types
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE offer_letters ENABLE ROW LEVEL SECURITY;
ALTER TABLE offer_letters FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS offer_letters_tenant_isolation ON offer_letters;
CREATE POLICY offer_letters_tenant_isolation ON offer_letters
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE job_locations ENABLE ROW LEVEL SECURITY;
ALTER TABLE job_locations FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS job_locations_tenant_isolation ON job_locations;
CREATE POLICY job_locations_tenant_isolation ON job_locations
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE custom_questions ENABLE ROW LEVEL SECURITY;
ALTER TABLE custom_questions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS custom_questions_tenant_isolation ON custom_questions;
CREATE POLICY custom_questions_tenant_isolation ON custom_questions
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE job_postings ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS job_postings_tenant_isolation ON job_postings;
CREATE POLICY job_postings_tenant_isolation ON job_postings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE candidates ENABLE ROW LEVEL SECURITY;
ALTER TABLE candidates FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS candidates_tenant_isolation ON candidates;
CREATE POLICY candidates_tenant_isolation ON candidates
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE interview_rounds ENABLE ROW LEVEL SECURITY;
ALTER TABLE interview_rounds FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS interview_rounds_tenant_isolation ON interview_rounds;
CREATE POLICY interview_rounds_tenant_isolation ON interview_rounds
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE interviews ENABLE ROW LEVEL SECURITY;
ALTER TABLE interviews FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS interviews_tenant_isolation ON interviews;
CREATE POLICY interviews_tenant_isolation ON interviews
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE interview_feedbacks ENABLE ROW LEVEL SECURITY;
ALTER TABLE interview_feedbacks FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS interview_feedbacks_tenant_isolation ON interview_feedbacks;
CREATE POLICY interview_feedbacks_tenant_isolation ON interview_feedbacks
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE candidate_assessments ENABLE ROW LEVEL SECURITY;
ALTER TABLE candidate_assessments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS candidate_assessments_tenant_isolation ON candidate_assessments;
CREATE POLICY candidate_assessments_tenant_isolation ON candidate_assessments
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE offers ENABLE ROW LEVEL SECURITY;
ALTER TABLE offers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS offers_tenant_isolation ON offers;
CREATE POLICY offers_tenant_isolation ON offers
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE onboarding_checklists ENABLE ROW LEVEL SECURITY;
ALTER TABLE onboarding_checklists FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS onboarding_checklists_tenant_isolation ON onboarding_checklists;
CREATE POLICY onboarding_checklists_tenant_isolation ON onboarding_checklists
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE checklist_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE checklist_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS checklist_items_tenant_isolation ON checklist_items;
CREATE POLICY checklist_items_tenant_isolation ON checklist_items
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

ALTER TABLE candidate_onboardings ENABLE ROW LEVEL SECURITY;
ALTER TABLE candidate_onboardings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS candidate_onboardings_tenant_isolation ON candidate_onboardings;
CREATE POLICY candidate_onboardings_tenant_isolation ON candidate_onboardings
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());

