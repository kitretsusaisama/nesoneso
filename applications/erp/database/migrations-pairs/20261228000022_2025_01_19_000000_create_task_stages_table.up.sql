-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_19_000000_create_task_stages_table.php
CREATE TABLE IF NOT EXISTS task_stages (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    color VARCHAR(255) NOT NULL DEFAULT '#051c4b',
    complete BOOLEAN NOT NULL,
    "order" INTEGER NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT task_stages_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT task_stages_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS task_stages_creator_id_index ON task_stages (creator_id);
CREATE INDEX IF NOT EXISTS task_stages_created_by_index ON task_stages (created_by);
