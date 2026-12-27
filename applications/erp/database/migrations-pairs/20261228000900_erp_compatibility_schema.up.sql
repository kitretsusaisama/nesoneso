-- Additive EGHIL compatibility schema. Laravel tables/columns are unchanged.
CREATE TABLE IF NOT EXISTS erp_company_tenants (
    company_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION erp_current_company_id() RETURNS BIGINT
LANGUAGE sql STABLE AS $$
    SELECT company_id FROM erp_company_tenants
    WHERE tenant_id = NULLIF(current_setting('eghil.tenant_id', true), '')::uuid
$$;

CREATE TABLE IF NOT EXISTS erp_auth_tokens (
    id UUID PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS erp_auth_tokens_user_idx ON erp_auth_tokens (user_id);

CREATE TABLE IF NOT EXISTS erp_idempotency_keys (
    tenant_id UUID NOT NULL,
    operation TEXT NOT NULL,
    key TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    response_status INTEGER,
    response_body JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, operation, key)
);

CREATE TABLE IF NOT EXISTS erp_audit_log (
    id BIGSERIAL PRIMARY KEY,
    tenant_id UUID,
    actor_principal_id UUID,
    actor_user_id BIGINT,
    action TEXT NOT NULL,
    resource_type TEXT,
    resource_id TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS erp_outbox (
    id UUID PRIMARY KEY,
    event TEXT NOT NULL,
    topic TEXT NOT NULL,
    tenant_id UUID,
    payload JSONB NOT NULL,
    idempotency_key TEXT NOT NULL,
    published BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE warehouses ENABLE ROW LEVEL SECURITY;
ALTER TABLE warehouses FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS warehouses_tenant_isolation ON warehouses;
CREATE POLICY warehouses_tenant_isolation ON warehouses
    USING (created_by = erp_current_company_id())
    WITH CHECK (created_by = erp_current_company_id());
