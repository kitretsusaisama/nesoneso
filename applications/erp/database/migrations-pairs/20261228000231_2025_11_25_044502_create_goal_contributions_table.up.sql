-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044502_create_goal_contributions_table.php
CREATE TABLE IF NOT EXISTS goal_contributions (
    id BIGSERIAL PRIMARY KEY,
    goal_id BIGINT NOT NULL,
    contribution_date DATE NOT NULL,
    contribution_amount NUMERIC(15, 2) NOT NULL,
    contribution_type VARCHAR(255) NOT NULL DEFAULT 'manual' CHECK (contribution_type IN ('manual', 'automatic')),
    reference_type VARCHAR(255) CHECK (reference_type IN ('journal_entry', 'bank_transaction', 'manual')),
    reference_id BIGINT,
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT goal_contributions_goal_id_foreign FOREIGN KEY (goal_id) REFERENCES goals(id) ON DELETE CASCADE,
    CONSTRAINT goal_contributions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT goal_contributions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS goal_contributions_creator_id_index ON goal_contributions (creator_id);
CREATE INDEX IF NOT EXISTS goal_contributions_created_by_index ON goal_contributions (created_by);
