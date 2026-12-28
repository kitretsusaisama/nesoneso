-- Generated from packages/workdo/Account/src/Database/Migrations/2025_11_11_092118_create_expenses_table.php
CREATE TABLE IF NOT EXISTS expenses (
    id BIGSERIAL PRIMARY KEY,
    expense_number VARCHAR(255) NOT NULL,
    expense_date DATE NOT NULL,
    category_id BIGINT NOT NULL,
    bank_account_id BIGINT NOT NULL,
    chart_of_account_id BIGINT,
    reference_number VARCHAR(100),
    amount NUMERIC(15, 2) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'posted')),
    description TEXT,
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT expenses_category_id_foreign FOREIGN KEY (category_id) REFERENCES expense_categories(id),
    CONSTRAINT expenses_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES bank_accounts(id) ON DELETE CASCADE,
    CONSTRAINT expenses_chart_of_account_id_foreign FOREIGN KEY (chart_of_account_id) REFERENCES chart_of_accounts(id) ON DELETE SET NULL,
    CONSTRAINT expenses_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT expenses_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT expenses_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS expenses_approved_by_index ON expenses (approved_by);
CREATE INDEX IF NOT EXISTS expenses_creator_id_index ON expenses (creator_id);
CREATE INDEX IF NOT EXISTS expenses_created_by_index ON expenses (created_by);
