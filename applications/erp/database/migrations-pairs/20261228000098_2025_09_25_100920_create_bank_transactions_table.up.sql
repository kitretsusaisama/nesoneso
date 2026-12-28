-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100920_create_bank_transactions_table.php
CREATE TABLE IF NOT EXISTS bank_transactions (
    id BIGSERIAL PRIMARY KEY,
    bank_account_id BIGINT NOT NULL,
    transaction_date DATE NOT NULL,
    transaction_type VARCHAR(255) NOT NULL CHECK (transaction_type IN ('debit', 'credit')),
    reference_number VARCHAR(255),
    description TEXT NOT NULL,
    amount NUMERIC(15, 2) NOT NULL,
    running_balance NUMERIC(15, 2) NOT NULL,
    transaction_status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (transaction_status IN ('pending', 'cleared', 'cancelled')),
    reconciliation_status VARCHAR(255) NOT NULL DEFAULT 'unreconciled' CHECK (reconciliation_status IN ('unreconciled', 'reconciled')),
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT bank_transactions_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES bank_accounts(id) ON DELETE CASCADE,
    CONSTRAINT bank_transactions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS bank_transactions_created_by_index ON bank_transactions (created_by);
