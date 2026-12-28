-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_21_000003_create_budget_monitoring_table.php
CREATE TABLE IF NOT EXISTS budget_monitorings (
    id BIGSERIAL PRIMARY KEY,
    budget_id BIGINT NOT NULL,
    monitoring_date DATE NOT NULL,
    total_allocated NUMERIC(15, 2) NOT NULL,
    total_spent NUMERIC(15, 2) NOT NULL,
    total_remaining NUMERIC(15, 2) NOT NULL,
    variance_amount NUMERIC(15, 2) NOT NULL,
    variance_percentage NUMERIC(5, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT budget_monitorings_budget_id_foreign FOREIGN KEY (budget_id) REFERENCES budgets(id) ON DELETE CASCADE,
    CONSTRAINT budget_monitorings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT budget_monitorings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS budget_monitorings_creator_id_index ON budget_monitorings (creator_id);
CREATE INDEX IF NOT EXISTS budget_monitorings_created_by_index ON budget_monitorings (created_by);
