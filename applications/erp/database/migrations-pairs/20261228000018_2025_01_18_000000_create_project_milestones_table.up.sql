-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_18_000000_create_project_milestones_table.php
CREATE TABLE IF NOT EXISTS project_milestones (
    id BIGSERIAL PRIMARY KEY,
    project_id BIGINT NOT NULL,
    title VARCHAR(255) NOT NULL,
    cost NUMERIC(10, 2),
    start_date DATE,
    end_date DATE,
    summary TEXT,
    status VARCHAR(255) NOT NULL DEFAULT 'Incomplete',
    progress INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT project_milestones_project_id_foreign FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);
