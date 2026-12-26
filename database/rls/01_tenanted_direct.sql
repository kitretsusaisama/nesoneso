-- Canonical RLS policies for the four direct `tenant_id` tables introduced by
-- 20261112000001_rls_complete.sql (P6.1.1c): http_sessions, jobs_queue,
-- notifications, appointments.
--
-- The other direct `tenant_id` tables live in the migrations that created
-- them and are not mirrored in this directory: memberships, scope_nodes,
-- scope_grants, capability_grants, delta_stones, audit_records, outbox,
-- idempotency_keys (20260819000001_foundation.sql), consent_records
-- (20261026000003_phi_and_consent_schema.sql), appointments_daily
-- (20261026000004_read_model_materialisation.sql), and consents
-- (20261027000001_consents.sql). The xtask rls-sync gate compares this
-- directory only against 20261112000001_rls_complete.sql, so covering those
-- 11 tables requires a coordinated xtask + canonical-migration change.

ALTER TABLE http_sessions ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_http_sessions ON http_sessions;
CREATE POLICY tenant_isolation_http_sessions ON http_sessions
    USING (tenant_id = eghil_current_tenant() OR current_user = 'eghil_platform');

ALTER TABLE jobs_queue ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_jobs_queue ON jobs_queue;
CREATE POLICY tenant_isolation_jobs_queue ON jobs_queue
    USING (tenant_id = eghil_current_tenant() OR current_user = 'eghil_platform');

ALTER TABLE notifications ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_notifications ON notifications;
CREATE POLICY tenant_isolation_notifications ON notifications
    USING (tenant_id = eghil_current_tenant() OR current_user = 'eghil_platform');

ALTER TABLE appointments ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_appointments ON appointments;
CREATE POLICY tenant_isolation_appointments ON appointments
    USING (tenant_id = eghil_current_tenant() OR current_user = 'eghil_platform');

