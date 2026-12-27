-- Generated from database/migrations/2025_11_10_120001_create_sales_proposal_items_table.php
CREATE TABLE IF NOT EXISTS sales_proposal_items (
    id BIGSERIAL PRIMARY KEY,
    proposal_id BIGINT NOT NULL,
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
    CONSTRAINT sales_proposal_items_proposal_id_foreign FOREIGN KEY (proposal_id) REFERENCES sales_proposals(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_proposal_items_proposal_id_index ON sales_proposal_items (proposal_id);
CREATE INDEX IF NOT EXISTS sales_proposal_items_product_id_index ON sales_proposal_items (product_id);
