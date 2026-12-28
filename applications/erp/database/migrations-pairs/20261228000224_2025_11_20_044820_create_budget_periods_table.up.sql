-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_20_044820_create_budget_periods_table.php
CREATE TABLE IF NOT EXISTS budget_periods (
    id BIGSERIAL PRIMARY KEY,
    period_name VARCHAR(255) NOT NULL,
    financial_year VARCHAR(255) NOT NULL,
    start_date DATE,
    end_date DATE,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'active', 'closed')),
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT budget_periods_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT budget_periods_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT budget_periods_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS budget_periods_creator_id_index ON budget_periods (creator_id);
CREATE INDEX IF NOT EXISTS budget_periods_created_by_index ON budget_periods (created_by);
