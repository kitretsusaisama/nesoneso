-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102351_create_customer_payment_allocations_table.php
CREATE TABLE IF NOT EXISTS customer_payment_allocations (
    id BIGSERIAL PRIMARY KEY,
    payment_id BIGINT NOT NULL,
    invoice_id BIGINT NOT NULL,
    allocated_amount NUMERIC(15, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT customer_payment_allocations_payment_id_foreign FOREIGN KEY (payment_id) REFERENCES customer_payments(id) ON DELETE CASCADE,
    CONSTRAINT customer_payment_allocations_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES sales_invoices(id) ON DELETE CASCADE,
    CONSTRAINT customer_payment_allocations_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT customer_payment_allocations_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS customer_payment_allocations_creator_id_index ON customer_payment_allocations (creator_id);
CREATE INDEX IF NOT EXISTS customer_payment_allocations_created_by_index ON customer_payment_allocations (created_by);
