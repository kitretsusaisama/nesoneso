-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_20_000000_create_bug_stages_table.php
CREATE TABLE IF NOT EXISTS bug_stages (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    color VARCHAR(255) NOT NULL DEFAULT '#77b6ea',
    complete BOOLEAN NOT NULL,
    "order" INTEGER NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT bug_stages_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT bug_stages_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS bug_stages_creator_id_index ON bug_stages (creator_id);
CREATE INDEX IF NOT EXISTS bug_stages_created_by_index ON bug_stages (created_by);
