-- Generated from packages/workdo/Timesheet/src/Database/Migrations/2025_10_15_000000_create_timesheets_table.php
CREATE TABLE IF NOT EXISTS timesheets (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    project_id BIGINT,
    task_id BIGINT,
    date DATE NOT NULL,
    hours INTEGER NOT NULL DEFAULT 0,
    minutes INTEGER NOT NULL DEFAULT 0,
    notes TEXT,
    type VARCHAR(255) NOT NULL DEFAULT 'manual' CHECK (type IN ('clock_in_out', 'project', 'manual')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT timesheets_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT timesheets_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT timesheets_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT timesheets_project_id_foreign FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE SET NULL,
    CONSTRAINT timesheets_task_id_foreign FOREIGN KEY (task_id) REFERENCES project_tasks(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS timesheets_user_id_index ON timesheets (user_id);
CREATE INDEX IF NOT EXISTS timesheets_project_id_index ON timesheets (project_id);
CREATE INDEX IF NOT EXISTS timesheets_task_id_index ON timesheets (task_id);
CREATE INDEX IF NOT EXISTS timesheets_creator_id_index ON timesheets (creator_id);
CREATE INDEX IF NOT EXISTS timesheets_created_by_index ON timesheets (created_by);
CREATE INDEX IF NOT EXISTS timesheets_user_id_date_index ON timesheets (user_id, date);
CREATE INDEX IF NOT EXISTS timesheets_project_id_task_id_index ON timesheets (project_id, task_id);
