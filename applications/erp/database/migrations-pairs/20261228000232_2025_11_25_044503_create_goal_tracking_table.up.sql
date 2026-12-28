-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044503_create_goal_tracking_table.php
CREATE TABLE IF NOT EXISTS goal_tracking (
    id BIGSERIAL PRIMARY KEY,
    goal_id BIGINT NOT NULL,
    tracking_date DATE NOT NULL,
    previous_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    contribution_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    current_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    progress_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    days_remaining INTEGER NOT NULL DEFAULT 0,
    projected_completion_date DATE,
    on_track_status VARCHAR(255) NOT NULL DEFAULT 'on_track' CHECK (on_track_status IN ('ahead', 'on_track', 'behind', 'critical')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT goal_tracking_goal_id_foreign FOREIGN KEY (goal_id) REFERENCES goals(id) ON DELETE CASCADE,
    CONSTRAINT goal_tracking_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT goal_tracking_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS goal_tracking_creator_id_index ON goal_tracking (creator_id);
CREATE INDEX IF NOT EXISTS goal_tracking_created_by_index ON goal_tracking (created_by);
