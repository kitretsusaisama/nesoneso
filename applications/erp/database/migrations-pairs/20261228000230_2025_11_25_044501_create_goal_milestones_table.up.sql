-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044501_create_goal_milestones_table.php
CREATE TABLE IF NOT EXISTS goal_milestones (
    id BIGSERIAL PRIMARY KEY,
    goal_id BIGINT NOT NULL,
    milestone_name VARCHAR(255) NOT NULL,
    milestone_description TEXT,
    target_amount NUMERIC(15, 2) NOT NULL,
    target_date DATE NOT NULL,
    achieved_date DATE,
    achieved_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'achieved')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT goal_milestones_goal_id_foreign FOREIGN KEY (goal_id) REFERENCES goals(id) ON DELETE CASCADE,
    CONSTRAINT goal_milestones_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT goal_milestones_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS goal_milestones_creator_id_index ON goal_milestones (creator_id);
CREATE INDEX IF NOT EXISTS goal_milestones_created_by_index ON goal_milestones (created_by);
