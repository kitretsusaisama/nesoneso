-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_22_102616_create_opening_balances_table.php
CREATE TABLE IF NOT EXISTS opening_balances (
    id BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL,
    financial_year VARCHAR(255) NOT NULL,
    opening_balance NUMERIC(15, 2) NOT NULL DEFAULT 0,
    balance_type VARCHAR(255) NOT NULL CHECK (balance_type IN ('debit', 'credit')),
    effective_date DATE NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT opening_balances_account_id_foreign FOREIGN KEY (account_id) REFERENCES chart_of_accounts(id) ON DELETE CASCADE,
    CONSTRAINT opening_balances_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT opening_balances_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE SET NULL
);
