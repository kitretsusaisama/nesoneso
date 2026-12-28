-- Generated from packages/workdo/Training/src/Database/Migrations/2025_10_13_064209_create_training_tasks_table.php
CREATE TABLE IF NOT EXISTS training_tasks (
    id BIGSERIAL PRIMARY KEY,
    training_id BIGINT NOT NULL,
    title VARCHAR(255) NOT NULL,
    description TEXT,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'completed')),
    due_date DATE,
    assigned_to BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT training_tasks_training_id_foreign FOREIGN KEY (training_id) REFERENCES trainings(id) ON DELETE CASCADE,
    CONSTRAINT training_tasks_assigned_to_foreign FOREIGN KEY (assigned_to) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT training_tasks_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT training_tasks_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS training_tasks_creator_id_index ON training_tasks (creator_id);
CREATE INDEX IF NOT EXISTS training_tasks_created_by_index ON training_tasks (created_by);
