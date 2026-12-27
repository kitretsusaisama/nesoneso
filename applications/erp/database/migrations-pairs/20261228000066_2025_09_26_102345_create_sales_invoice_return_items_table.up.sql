-- Generated from database/migrations/2025_09_26_102345_create_sales_invoice_return_items_table.php
CREATE TABLE IF NOT EXISTS sales_invoice_return_items (
    id BIGSERIAL PRIMARY KEY,
    return_id BIGINT NOT NULL,
    product_id BIGINT NOT NULL,
    original_invoice_item_id BIGINT,
    original_quantity INTEGER NOT NULL,
    return_quantity INTEGER NOT NULL,
    unit_price NUMERIC(15, 2) NOT NULL,
    discount_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    reason VARCHAR(255),
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_invoice_return_items_return_id_foreign FOREIGN KEY (return_id) REFERENCES sales_invoice_returns(id) ON DELETE CASCADE
);
