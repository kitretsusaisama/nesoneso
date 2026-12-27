-- Native authentication subsystem storage (eghil-auth), MySQL 8 twin.
CREATE TABLE auth_records (
    id           BINARY(16) NOT NULL PRIMARY KEY,
    kind         VARCHAR(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,
    record_key   VARCHAR(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,
    tenant_id    BINARY(16) NULL,
    principal_id BINARY(16) NULL,
    data         JSON NOT NULL,
    expires_at   DATETIME(6) NULL,
    created_at   DATETIME(6) NOT NULL,
    updated_at   DATETIME(6) NOT NULL,
    UNIQUE KEY uq_auth_records_kind_key (kind, record_key),
    KEY ix_auth_records_kind_tenant (kind, tenant_id, created_at),
    KEY ix_auth_records_kind_principal (kind, principal_id, created_at),
    KEY ix_auth_records_expires (expires_at),
    CONSTRAINT ck_auth_records_key_length CHECK (CHAR_LENGTH(record_key) BETWEEN 1 AND 255)
) ENGINE=InnoDB ROW_FORMAT=DYNAMIC DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;
