-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100916_create_journal_entries_table.php
CREATE TABLE IF NOT EXISTS journal_entries (
    id BIGSERIAL PRIMARY KEY,
    journal_number VARCHAR(255) NOT NULL,
    journal_date DATE NOT NULL,
    entry_type VARCHAR(255) NOT NULL CHECK (entry_type IN ('automatic', 'manual')),
    reference_type VARCHAR(255) NOT NULL,
    reference_id BIGINT,
    description TEXT NOT NULL,
    total_debit NUMERIC(15, 2) NOT NULL,
    total_credit NUMERIC(15, 2) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted', 'reversed')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT journal_entries_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT journal_entries_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS journal_entries_creator_id_index ON journal_entries (creator_id);
CREATE INDEX IF NOT EXISTS journal_entries_created_by_index ON journal_entries (created_by);
CREATE INDEX IF NOT EXISTS journal_entries_entry_type_status_index ON journal_entries (entry_type, status);
CREATE INDEX IF NOT EXISTS journal_entries_reference_type_reference_id_index ON journal_entries (reference_type, reference_id);
CREATE INDEX IF NOT EXISTS journal_entries_journal_date_index ON journal_entries (journal_date);
CREATE UNIQUE INDEX IF NOT EXISTS journal_entries_journal_number_unique ON journal_entries (journal_number);
