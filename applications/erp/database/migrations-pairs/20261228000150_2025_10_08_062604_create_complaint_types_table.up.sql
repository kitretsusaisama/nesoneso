-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_08_062604_create_complaint_types_table.php
CREATE TABLE IF NOT EXISTS complaint_types (
    id BIGSERIAL PRIMARY KEY,
    complaint_type VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT complaint_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT complaint_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS complaint_types_creator_id_index ON complaint_types (creator_id);
CREATE INDEX IF NOT EXISTS complaint_types_created_by_index ON complaint_types (created_by);
