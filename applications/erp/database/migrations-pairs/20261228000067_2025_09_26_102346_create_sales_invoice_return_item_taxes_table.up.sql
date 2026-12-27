-- Generated from database/migrations/2025_09_26_102346_create_sales_invoice_return_item_taxes_table.php
CREATE TABLE IF NOT EXISTS sales_invoice_return_item_taxes (
    id BIGSERIAL PRIMARY KEY,
    item_id BIGINT NOT NULL,
    tax_name VARCHAR(255) NOT NULL,
    tax_rate NUMERIC(5, 2) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_invoice_return_item_taxes_item_id_foreign FOREIGN KEY (item_id) REFERENCES sales_invoice_return_items(id) ON DELETE CASCADE
);
