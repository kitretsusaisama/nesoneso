-- Generated from packages/workdo/Quotation/src/Database/Migrations/2025_11_11_000001_create_sales_quotations_table.php
CREATE TABLE IF NOT EXISTS sales_quotations (
    id BIGSERIAL PRIMARY KEY,
    quotation_number VARCHAR(255) NOT NULL,
    revision_number INTEGER NOT NULL DEFAULT 1,
    parent_quotation_id BIGINT,
    quotation_date DATE NOT NULL,
    due_date DATE NOT NULL,
    customer_id BIGINT NOT NULL,
    warehouse_id BIGINT,
    subtotal NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'sent', 'accepted', 'rejected')),
    converted_to_invoice BOOLEAN NOT NULL DEFAULT FALSE,
    invoice_id BIGINT,
    payment_terms TEXT,
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_quotations_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT sales_quotations_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES sales_invoices(id) ON DELETE CASCADE,
    CONSTRAINT sales_quotations_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT sales_quotations_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_quotations_customer_id_index ON sales_quotations (customer_id);
CREATE INDEX IF NOT EXISTS sales_quotations_invoice_id_index ON sales_quotations (invoice_id);
CREATE INDEX IF NOT EXISTS sales_quotations_creator_id_index ON sales_quotations (creator_id);
CREATE INDEX IF NOT EXISTS sales_quotations_created_by_index ON sales_quotations (created_by);
