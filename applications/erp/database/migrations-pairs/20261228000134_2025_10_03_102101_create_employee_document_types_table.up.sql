-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_03_102101_create_employee_document_types_table.php
CREATE TABLE IF NOT EXISTS employee_document_types (
    id BIGSERIAL PRIMARY KEY,
    document_name VARCHAR(255) NOT NULL,
    description TEXT,
    is_required BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT employee_document_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT employee_document_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS employee_document_types_creator_id_index ON employee_document_types (creator_id);
CREATE INDEX IF NOT EXISTS employee_document_types_created_by_index ON employee_document_types (created_by);
