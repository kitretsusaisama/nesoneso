-- Generated from database/migrations/2025_09_26_102335_create_purchase_invoice_item_taxes_table.php
CREATE TABLE IF NOT EXISTS purchase_invoice_item_taxes (
    id BIGSERIAL PRIMARY KEY,
    item_id BIGINT NOT NULL,
    tax_name VARCHAR(255) NOT NULL,
    tax_rate NUMERIC(5, 2) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT purchase_invoice_item_taxes_item_id_foreign FOREIGN KEY (item_id) REFERENCES purchase_invoice_items(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS purchase_invoice_item_taxes_item_id_index ON purchase_invoice_item_taxes (item_id);
