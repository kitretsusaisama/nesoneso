-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101008_create_comparative_balance_sheets_tables.php
CREATE TABLE IF NOT EXISTS comparative_balance_sheets (
    id BIGSERIAL PRIMARY KEY,
    current_period_id BIGINT NOT NULL,
    previous_period_id BIGINT NOT NULL,
    comparison_date DATE NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT comparative_balance_sheets_current_period_id_foreign FOREIGN KEY (current_period_id) REFERENCES balance_sheets(id) ON DELETE CASCADE,
    CONSTRAINT comparative_balance_sheets_previous_period_id_foreign FOREIGN KEY (previous_period_id) REFERENCES balance_sheets(id) ON DELETE CASCADE,
    CONSTRAINT comparative_balance_sheets_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT comparative_balance_sheets_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS comparative_balance_sheets_creator_id_index ON comparative_balance_sheets (creator_id);
CREATE INDEX IF NOT EXISTS comparative_balance_sheets_created_by_index ON comparative_balance_sheets (created_by);
