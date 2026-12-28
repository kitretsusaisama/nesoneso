-- Generated from packages/workdo/Training/src/Database/Migrations/2025_10_13_064210_create_training_feedbacks_table.php
CREATE TABLE IF NOT EXISTS training_feedback (
    id BIGSERIAL PRIMARY KEY,
    training_task_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    rating INTEGER NOT NULL DEFAULT 1,
    comments TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT training_feedback_training_task_id_foreign FOREIGN KEY (training_task_id) REFERENCES training_tasks(id) ON DELETE CASCADE,
    CONSTRAINT training_feedback_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT training_feedback_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT training_feedback_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS training_feedback_creator_id_index ON training_feedback (creator_id);
CREATE INDEX IF NOT EXISTS training_feedback_created_by_index ON training_feedback (created_by);
