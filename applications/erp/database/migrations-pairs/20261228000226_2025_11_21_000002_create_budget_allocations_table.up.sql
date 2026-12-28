-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_21_000002_create_budget_allocations_table.php
CREATE TABLE IF NOT EXISTS budget_allocations (
    id BIGSERIAL PRIMARY KEY,
    budget_id BIGINT NOT NULL,
    account_id BIGINT NOT NULL,
    allocated_amount NUMERIC(15, 2) NOT NULL,
    spent_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    remaining_amount NUMERIC(15, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT budget_allocations_budget_id_foreign FOREIGN KEY (budget_id) REFERENCES budgets(id) ON DELETE CASCADE,
    CONSTRAINT budget_allocations_account_id_foreign FOREIGN KEY (account_id) REFERENCES chart_of_accounts(id) ON DELETE CASCADE,
    CONSTRAINT budget_allocations_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT budget_allocations_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS budget_allocations_creator_id_index ON budget_allocations (creator_id);
CREATE INDEX IF NOT EXISTS budget_allocations_created_by_index ON budget_allocations (created_by);
