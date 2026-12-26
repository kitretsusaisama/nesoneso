-- Patients table for the your-app workspace sample.
-- Tenant isolation is enforced by RLS on the transaction-local eghil.tenant_id
-- GUC set by TenantGuardedPool::with_tenant.
CREATE TABLE IF NOT EXISTS patients (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    dob date NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS patients_tenant_created_idx
    ON patients (tenant_id, created_at DESC);

ALTER TABLE patients ENABLE ROW LEVEL SECURITY;
ALTER TABLE patients FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS patients_tenant_isolation ON patients;
CREATE POLICY patients_tenant_isolation ON patients
    USING (tenant_id = NULLIF(current_setting('eghil.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('eghil.tenant_id', true), '')::uuid);
