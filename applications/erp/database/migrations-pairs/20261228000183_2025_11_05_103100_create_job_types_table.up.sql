-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103100_create_job_types_table.php
CREATE TABLE IF NOT EXISTS job_types (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT job_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT job_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS job_types_creator_id_index ON job_types (creator_id);
CREATE INDEX IF NOT EXISTS job_types_created_by_index ON job_types (created_by);
