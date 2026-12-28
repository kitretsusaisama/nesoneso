-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_06_091850_create_award_types_table.php
CREATE TABLE IF NOT EXISTS award_types (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description VARCHAR(255),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT award_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT award_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS award_types_creator_id_index ON award_types (creator_id);
CREATE INDEX IF NOT EXISTS award_types_created_by_index ON award_types (created_by);
