-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100925_create_bank_transfers_table.php
CREATE TABLE IF NOT EXISTS bank_transfers (
    id BIGSERIAL PRIMARY KEY,
    transfer_number VARCHAR(255) NOT NULL,
    transfer_date DATE NOT NULL,
    from_account_id BIGINT NOT NULL,
    to_account_id BIGINT NOT NULL,
    transfer_amount NUMERIC(15, 2) NOT NULL,
    transfer_charges NUMERIC(15, 2) NOT NULL DEFAULT 0,
    reference_number VARCHAR(255),
    description TEXT NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'completed', 'failed')),
    journal_entry_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT bank_transfers_from_account_id_foreign FOREIGN KEY (from_account_id) REFERENCES bank_accounts(id) ON DELETE CASCADE,
    CONSTRAINT bank_transfers_to_account_id_foreign FOREIGN KEY (to_account_id) REFERENCES bank_accounts(id) ON DELETE CASCADE,
    CONSTRAINT bank_transfers_journal_entry_id_foreign FOREIGN KEY (journal_entry_id) REFERENCES journal_entries(id) ON DELETE SET NULL,
    CONSTRAINT bank_transfers_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT bank_transfers_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS bank_transfers_creator_id_index ON bank_transfers (creator_id);
CREATE INDEX IF NOT EXISTS bank_transfers_created_by_index ON bank_transfers (created_by);
CREATE INDEX IF NOT EXISTS bank_transfers_status_index ON bank_transfers (status);
CREATE INDEX IF NOT EXISTS bank_transfers_transfer_date_index ON bank_transfers (transfer_date);
CREATE INDEX IF NOT EXISTS bank_transfers_from_account_id_index ON bank_transfers (from_account_id);
CREATE INDEX IF NOT EXISTS bank_transfers_to_account_id_index ON bank_transfers (to_account_id);
CREATE UNIQUE INDEX IF NOT EXISTS bank_transfers_transfer_number_unique ON bank_transfers (transfer_number);
