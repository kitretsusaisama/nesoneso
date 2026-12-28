-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_051742_create_pipelines_table.php
CREATE TABLE IF NOT EXISTS pipelines (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT pipelines_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT pipelines_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS pipelines_creator_id_index ON pipelines (creator_id);
CREATE INDEX IF NOT EXISTS pipelines_created_by_index ON pipelines (created_by);
