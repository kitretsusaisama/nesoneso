-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_21_000000_create_budgets_table.php
CREATE TABLE IF NOT EXISTS budgets (
    id BIGSERIAL PRIMARY KEY,
    budget_name VARCHAR(255) NOT NULL,
    period_id BIGINT NOT NULL,
    budget_type VARCHAR(255) NOT NULL CHECK (budget_type IN ('operational', 'capital', 'cash_flow')),
    total_budget_amount NUMERIC(15, 2) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'active', 'closed')),
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT budgets_period_id_foreign FOREIGN KEY (period_id) REFERENCES budget_periods(id) ON DELETE CASCADE,
    CONSTRAINT budgets_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT budgets_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT budgets_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS budgets_approved_by_index ON budgets (approved_by);
CREATE INDEX IF NOT EXISTS budgets_creator_id_index ON budgets (creator_id);
CREATE INDEX IF NOT EXISTS budgets_created_by_index ON budgets (created_by);
