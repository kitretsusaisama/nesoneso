-- Generated from packages/workdo/Quotation/src/Database/Migrations/2025_11_11_000003_create_sales_quotation_item_taxes_table.php
CREATE TABLE IF NOT EXISTS sales_quotation_item_taxes (
    id BIGSERIAL PRIMARY KEY,
    item_id BIGINT NOT NULL,
    tax_name VARCHAR(255) NOT NULL,
    tax_rate NUMERIC(5, 2) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_quotation_item_taxes_item_id_foreign FOREIGN KEY (item_id) REFERENCES sales_quotation_items(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_quotation_item_taxes_item_id_index ON sales_quotation_item_taxes (item_id);
