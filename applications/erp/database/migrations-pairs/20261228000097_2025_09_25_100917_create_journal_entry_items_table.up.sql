-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100917_create_journal_entry_items_table.php
CREATE TABLE IF NOT EXISTS journal_entry_items (
    id BIGSERIAL PRIMARY KEY,
    journal_entry_id BIGINT NOT NULL,
    account_id BIGINT NOT NULL,
    description TEXT NOT NULL,
    debit_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    credit_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT journal_entry_items_journal_entry_id_foreign FOREIGN KEY (journal_entry_id) REFERENCES journal_entries(id) ON DELETE CASCADE,
    CONSTRAINT journal_entry_items_account_id_foreign FOREIGN KEY (account_id) REFERENCES chart_of_accounts(id) ON DELETE CASCADE,
    CONSTRAINT journal_entry_items_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT journal_entry_items_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS journal_entry_items_creator_id_index ON journal_entry_items (creator_id);
CREATE INDEX IF NOT EXISTS journal_entry_items_created_by_index ON journal_entry_items (created_by);
CREATE INDEX IF NOT EXISTS journal_entry_items_journal_entry_id_index ON journal_entry_items (journal_entry_id);
CREATE INDEX IF NOT EXISTS journal_entry_items_account_id_index ON journal_entry_items (account_id);
