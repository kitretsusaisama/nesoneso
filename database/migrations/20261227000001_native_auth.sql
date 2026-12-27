-- Native authentication subsystem storage (eghil-auth).
-- One generic record table for auth-owned data: MFA factors, challenges,
-- refresh-token families, OIDC/SAML/SCIM configuration, roles, organizations,
-- subscriptions, risk/login history and audit events. Sensitive values inside
-- `data` are hashed or AES-GCM sealed by the auth service; plaintext secrets
-- never reach this table.
CREATE TABLE IF NOT EXISTS auth_records (
    id           uuid PRIMARY KEY,
    kind         varchar(64) NOT NULL,
    record_key   varchar(255) NOT NULL,
    tenant_id    uuid REFERENCES tenants(id) ON DELETE SET NULL,
    principal_id uuid REFERENCES principals(id) ON DELETE SET NULL,
    data         jsonb NOT NULL,
    expires_at   timestamptz,
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CONSTRAINT uq_auth_records_kind_key UNIQUE (kind, record_key),
    CONSTRAINT ck_auth_records_key_length CHECK (char_length(record_key) BETWEEN 1 AND 255)
);
CREATE INDEX IF NOT EXISTS ix_auth_records_kind_tenant
    ON auth_records (kind, tenant_id, created_at);
CREATE INDEX IF NOT EXISTS ix_auth_records_kind_principal
    ON auth_records (kind, principal_id, created_at);
CREATE INDEX IF NOT EXISTS ix_auth_records_expires
    ON auth_records (expires_at) WHERE expires_at IS NOT NULL;

ALTER TABLE auth_records ENABLE ROW LEVEL SECURITY;
-- Global auth records (OAuth clients, organizations, federation metadata) have
-- a NULL tenant_id and are shared infrastructure; tenant records stay isolated.
CREATE POLICY auth_records_tenant_isolation ON auth_records
    USING (tenant_id IS NULL OR tenant_id = eghil_current_tenant() OR eghil_current_tenant() IS NULL)
    WITH CHECK (tenant_id IS NULL OR tenant_id = eghil_current_tenant() OR eghil_current_tenant() IS NULL);
