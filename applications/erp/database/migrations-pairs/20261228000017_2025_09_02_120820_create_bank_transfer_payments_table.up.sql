-- Generated from database/migrations/2025_09_02_120820_create_bank_transfer_payments_table.php
CREATE TABLE IF NOT EXISTS bank_transfer_payments (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    price NUMERIC(10, 2),
    order_id VARCHAR(255) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    price_currency VARCHAR(3) NOT NULL DEFAULT 'USD',
    attachment VARCHAR(255),
    request TEXT,
    type VARCHAR(255),
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT bank_transfer_payments_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT bank_transfer_payments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS bank_transfer_payments_created_by_index ON bank_transfer_payments (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS bank_transfer_payments_order_id_unique ON bank_transfer_payments (order_id);
