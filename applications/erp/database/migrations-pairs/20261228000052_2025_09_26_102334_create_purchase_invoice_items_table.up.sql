-- Generated from database/migrations/2025_09_26_102334_create_purchase_invoice_items_table.php
CREATE TABLE IF NOT EXISTS purchase_invoice_items (
    id BIGSERIAL PRIMARY KEY,
    invoice_id BIGINT NOT NULL,
    product_id BIGINT NOT NULL,
    quantity INTEGER NOT NULL,
    unit_price NUMERIC(15, 2) NOT NULL,
    discount_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT purchase_invoice_items_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES purchase_invoices(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS purchase_invoice_items_invoice_id_index ON purchase_invoice_items (invoice_id);
CREATE INDEX IF NOT EXISTS purchase_invoice_items_product_id_index ON purchase_invoice_items (product_id);
