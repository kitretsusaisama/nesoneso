-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102342_create_vendor_payment_allocations_table.php
CREATE TABLE IF NOT EXISTS vendor_payment_allocations (
    id BIGSERIAL PRIMARY KEY,
    payment_id BIGINT NOT NULL,
    invoice_id BIGINT NOT NULL,
    allocated_amount NUMERIC(15, 2) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT vendor_payment_allocations_payment_id_foreign FOREIGN KEY (payment_id) REFERENCES vendor_payments(id) ON DELETE CASCADE,
    CONSTRAINT vendor_payment_allocations_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES purchase_invoices(id)
);
