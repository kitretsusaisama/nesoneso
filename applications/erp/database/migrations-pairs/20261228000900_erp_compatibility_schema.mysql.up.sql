-- MySQL companion: additive ERP compatibility tables (PostgreSQL RLS is PG-only).
CREATE TABLE IF NOT EXISTS erp_company_tenants (
    company_id BIGINT NOT NULL PRIMARY KEY,
    tenant_id CHAR(36) NOT NULL UNIQUE,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT erp_company_tenants_company_id_foreign FOREIGN KEY (company_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS erp_auth_tokens (
    id CHAR(36) NOT NULL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    tenant_id CHAR(36) NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMP NOT NULL,
    revoked_at TIMESTAMP NULL,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    KEY erp_auth_tokens_user_idx (user_id),
    CONSTRAINT erp_auth_tokens_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS erp_idempotency_keys (
    tenant_id CHAR(36) NOT NULL,
    operation TEXT NOT NULL,
    `key` TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    response_status INT NULL,
    response_body JSON NULL,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (tenant_id, operation, `key`(255))
);

CREATE TABLE IF NOT EXISTS erp_audit_log (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    tenant_id CHAR(36) NULL,
    actor_principal_id CHAR(36) NULL,
    actor_user_id BIGINT NULL,
    action TEXT NOT NULL,
    resource_type TEXT NULL,
    resource_id TEXT NULL,
    metadata JSON NOT NULL,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS erp_outbox (
    id CHAR(36) NOT NULL PRIMARY KEY,
    event TEXT NOT NULL,
    topic TEXT NOT NULL,
    tenant_id CHAR(36) NULL,
    payload JSON NOT NULL,
    idempotency_key TEXT NOT NULL,
    published TINYINT(1) NOT NULL DEFAULT 0,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
