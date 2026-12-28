-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_23_035121_create_project_bugs_table.php
CREATE TABLE IF NOT EXISTS project_bugs (
    id BIGSERIAL PRIMARY KEY,
    project_id BIGINT NOT NULL,
    title VARCHAR(255) NOT NULL,
    priority VARCHAR(255) NOT NULL DEFAULT 'Medium' CHECK (priority IN ('High', 'Medium', 'Low')),
    assigned_to JSONB,
    stage_id BIGINT,
    description TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT project_bugs_project_id_foreign FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT project_bugs_stage_id_foreign FOREIGN KEY (stage_id) REFERENCES bug_stages(id) ON DELETE CASCADE,
    CONSTRAINT project_bugs_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT project_bugs_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS project_bugs_project_id_index ON project_bugs (project_id);
CREATE INDEX IF NOT EXISTS project_bugs_stage_id_index ON project_bugs (stage_id);
CREATE INDEX IF NOT EXISTS project_bugs_creator_id_index ON project_bugs (creator_id);
CREATE INDEX IF NOT EXISTS project_bugs_created_by_index ON project_bugs (created_by);
