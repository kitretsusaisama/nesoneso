-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_21_000000_create_project_tasks_table.php
CREATE TABLE IF NOT EXISTS project_tasks (
    id BIGSERIAL PRIMARY KEY,
    project_id BIGINT NOT NULL,
    milestone_id BIGINT,
    title VARCHAR(255) NOT NULL,
    priority VARCHAR(255) NOT NULL DEFAULT 'Medium' CHECK (priority IN ('High', 'Medium', 'Low')),
    assigned_to JSONB,
    duration VARCHAR(255),
    stage_id BIGINT,
    description TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT project_tasks_project_id_foreign FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CONSTRAINT project_tasks_milestone_id_foreign FOREIGN KEY (milestone_id) REFERENCES project_milestones(id) ON DELETE SET NULL,
    CONSTRAINT project_tasks_stage_id_foreign FOREIGN KEY (stage_id) REFERENCES task_stages(id) ON DELETE CASCADE,
    CONSTRAINT project_tasks_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT project_tasks_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS project_tasks_project_id_index ON project_tasks (project_id);
CREATE INDEX IF NOT EXISTS project_tasks_milestone_id_index ON project_tasks (milestone_id);
CREATE INDEX IF NOT EXISTS project_tasks_stage_id_index ON project_tasks (stage_id);
CREATE INDEX IF NOT EXISTS project_tasks_creator_id_index ON project_tasks (creator_id);
CREATE INDEX IF NOT EXISTS project_tasks_created_by_index ON project_tasks (created_by);
