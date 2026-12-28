-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101005_create_balance_sheets_tables.php
CREATE TABLE IF NOT EXISTS balance_sheets (
    id BIGSERIAL PRIMARY KEY,
    balance_sheet_date DATE NOT NULL,
    financial_year VARCHAR(255) NOT NULL,
    total_assets NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_liabilities NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_equity NUMERIC(15, 2) NOT NULL DEFAULT 0,
    is_balanced BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'finalized')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT balance_sheets_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT balance_sheets_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS balance_sheets_creator_id_index ON balance_sheets (creator_id);
CREATE INDEX IF NOT EXISTS balance_sheets_created_by_index ON balance_sheets (created_by);
