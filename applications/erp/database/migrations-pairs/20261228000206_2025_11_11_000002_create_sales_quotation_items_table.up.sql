-- Generated from packages/workdo/Quotation/src/Database/Migrations/2025_11_11_000002_create_sales_quotation_items_table.php
CREATE TABLE IF NOT EXISTS sales_quotation_items (
    id BIGSERIAL PRIMARY KEY,
    quotation_id BIGINT NOT NULL,
    product_id BIGINT NOT NULL,
    quantity NUMERIC(10, 2) NOT NULL,
    unit_price NUMERIC(15, 2) NOT NULL,
    discount_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_quotation_items_quotation_id_foreign FOREIGN KEY (quotation_id) REFERENCES sales_quotations(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_quotation_items_quotation_id_index ON sales_quotation_items (quotation_id);
CREATE INDEX IF NOT EXISTS sales_quotation_items_product_id_index ON sales_quotation_items (product_id);
