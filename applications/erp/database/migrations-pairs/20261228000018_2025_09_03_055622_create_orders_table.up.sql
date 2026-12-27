-- Generated from database/migrations/2025_09_03_055622_create_orders_table.php
CREATE TABLE IF NOT EXISTS orders (
    id BIGSERIAL PRIMARY KEY,
    order_id VARCHAR(255) NOT NULL,
    name VARCHAR(255),
    email VARCHAR(255),
    card_number VARCHAR(255),
    card_exp_month INTEGER,
    card_exp_year INTEGER,
    plan_name VARCHAR(255),
    plan_id BIGINT,
    price NUMERIC(10, 2) NOT NULL,
    discount_amount NUMERIC(10, 2) NOT NULL DEFAULT 0,
    currency VARCHAR(3) NOT NULL DEFAULT 'USD',
    txn_id VARCHAR(255),
    payment_status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (payment_status IN ('pending', 'succeeded', 'failed', 'refunded')),
    payment_type VARCHAR(255) NOT NULL DEFAULT 'bank_transfer',
    receipt VARCHAR(255),
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT orders_plan_id_foreign FOREIGN KEY (plan_id) REFERENCES plans(id) ON DELETE SET NULL,
    CONSTRAINT orders_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS orders_created_by_index ON orders (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS orders_order_id_unique ON orders (order_id);
