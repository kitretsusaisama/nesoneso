-- Generated from database/migrations/2025_09_26_102344_create_sales_invoice_returns_table.php
CREATE TABLE IF NOT EXISTS sales_invoice_returns (
    id BIGSERIAL PRIMARY KEY,
    return_number VARCHAR(255) NOT NULL,
    return_date DATE NOT NULL,
    customer_id BIGINT NOT NULL,
    warehouse_id BIGINT,
    original_invoice_id BIGINT NOT NULL,
    reason VARCHAR(255) NOT NULL DEFAULT 'defective' CHECK (reason IN ('defective', 'wrong_item', 'damaged', 'excess_quantity', 'other')),
    subtotal NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'completed', 'cancelled')),
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_invoice_returns_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT sales_invoice_returns_original_invoice_id_foreign FOREIGN KEY (original_invoice_id) REFERENCES sales_invoices(id) ON DELETE CASCADE,
    CONSTRAINT sales_invoice_returns_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT sales_invoice_returns_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_invoice_returns_creator_id_index ON sales_invoice_returns (creator_id);
CREATE INDEX IF NOT EXISTS sales_invoice_returns_created_by_index ON sales_invoice_returns (created_by);
CREATE INDEX IF NOT EXISTS sales_invoice_returns_status_return_date_index ON sales_invoice_returns (status, return_date);
CREATE INDEX IF NOT EXISTS sales_invoice_returns_customer_id_index ON sales_invoice_returns (customer_id);
