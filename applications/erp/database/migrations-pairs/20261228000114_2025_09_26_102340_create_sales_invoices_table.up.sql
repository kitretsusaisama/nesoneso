-- Generated from database/migrations/2025_09_26_102340_create_sales_invoices_table.php
CREATE TABLE IF NOT EXISTS sales_invoices (
    id BIGSERIAL PRIMARY KEY,
    invoice_number VARCHAR(255) NOT NULL,
    invoice_date DATE NOT NULL,
    due_date DATE NOT NULL,
    customer_id BIGINT NOT NULL,
    warehouse_id BIGINT,
    subtotal NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    paid_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    balance_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted', 'partial', 'paid', 'overdue')),
    type VARCHAR(255) NOT NULL DEFAULT 'product' CHECK (type IN ('product', 'service')),
    payment_terms VARCHAR(255),
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_invoices_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT sales_invoices_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT sales_invoices_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_invoices_creator_id_index ON sales_invoices (creator_id);
CREATE INDEX IF NOT EXISTS sales_invoices_created_by_index ON sales_invoices (created_by);
CREATE INDEX IF NOT EXISTS sales_invoices_status_invoice_date_index ON sales_invoices (status, invoice_date);
CREATE INDEX IF NOT EXISTS sales_invoices_customer_id_index ON sales_invoices (customer_id);
