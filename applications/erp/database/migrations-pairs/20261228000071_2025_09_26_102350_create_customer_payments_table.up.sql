-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102350_create_customer_payments_table.php
CREATE TABLE IF NOT EXISTS customer_payments (
    id BIGSERIAL PRIMARY KEY,
    payment_number VARCHAR(50) NOT NULL,
    payment_date DATE NOT NULL,
    customer_id BIGINT NOT NULL,
    bank_account_id BIGINT NOT NULL,
    reference_number VARCHAR(100),
    payment_amount NUMERIC(15, 2) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'cleared', 'cancelled')),
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT customer_payments_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT customer_payments_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES bank_accounts(id) ON DELETE CASCADE,
    CONSTRAINT customer_payments_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT customer_payments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS customer_payments_creator_id_index ON customer_payments (creator_id);
CREATE INDEX IF NOT EXISTS customer_payments_created_by_index ON customer_payments (created_by);
