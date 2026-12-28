-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044500_create_goals_table.php
CREATE TABLE IF NOT EXISTS goals (
    id BIGSERIAL PRIMARY KEY,
    goal_name VARCHAR(255) NOT NULL,
    goal_description TEXT,
    category_id BIGINT NOT NULL,
    goal_type VARCHAR(255) NOT NULL CHECK (goal_type IN ('savings', 'debt_reduction', 'expense_reduction')),
    target_amount NUMERIC(15, 2) NOT NULL,
    current_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    start_date DATE NOT NULL,
    target_date DATE NOT NULL,
    priority VARCHAR(255) NOT NULL DEFAULT 'medium' CHECK (priority IN ('low', 'medium', 'high', 'critical')),
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'active', 'completed')),
    account_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT goals_category_id_foreign FOREIGN KEY (category_id) REFERENCES goal_categories(id) ON DELETE CASCADE,
    CONSTRAINT goals_account_id_foreign FOREIGN KEY (account_id) REFERENCES chart_of_accounts(id) ON DELETE SET NULL,
    CONSTRAINT goals_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT goals_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS goals_creator_id_index ON goals (creator_id);
CREATE INDEX IF NOT EXISTS goals_created_by_index ON goals (created_by);
