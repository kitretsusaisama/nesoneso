ALTER TABLE warehouses NO FORCE ROW LEVEL SECURITY;
ALTER TABLE warehouses DISABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warehouses_tenant_isolation ON warehouses;
DROP TABLE IF EXISTS erp_outbox;
DROP TABLE IF EXISTS erp_audit_log;
DROP TABLE IF EXISTS erp_idempotency_keys;
DROP TABLE IF EXISTS erp_auth_tokens;
DROP FUNCTION IF EXISTS erp_current_company_id();
DROP TABLE IF EXISTS erp_company_tenants;
