-- Generated from packages/workdo/Contract/src/Database/Migrations/2025_09_24_111943_create_contract_types_table.php
CREATE TABLE IF NOT EXISTS contract_types (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT contract_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT contract_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS contract_types_creator_id_index ON contract_types (creator_id);
CREATE INDEX IF NOT EXISTS contract_types_created_by_index ON contract_types (created_by);
