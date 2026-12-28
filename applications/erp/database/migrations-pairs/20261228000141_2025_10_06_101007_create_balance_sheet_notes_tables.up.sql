-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101007_create_balance_sheet_notes_tables.php
CREATE TABLE IF NOT EXISTS balance_sheet_notes (
    id BIGSERIAL PRIMARY KEY,
    balance_sheet_id BIGINT NOT NULL,
    note_number INTEGER NOT NULL,
    note_title VARCHAR(255) NOT NULL,
    note_content TEXT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT balance_sheet_notes_balance_sheet_id_foreign FOREIGN KEY (balance_sheet_id) REFERENCES balance_sheets(id) ON DELETE CASCADE,
    CONSTRAINT balance_sheet_notes_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT balance_sheet_notes_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS balance_sheet_notes_creator_id_index ON balance_sheet_notes (creator_id);
CREATE INDEX IF NOT EXISTS balance_sheet_notes_created_by_index ON balance_sheet_notes (created_by);
