-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_05_052453_create_allowance_types_table.php
CREATE TABLE IF NOT EXISTS allowance_types (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT allowance_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT allowance_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS allowance_types_creator_id_index ON allowance_types (creator_id);
CREATE INDEX IF NOT EXISTS allowance_types_created_by_index ON allowance_types (created_by);
