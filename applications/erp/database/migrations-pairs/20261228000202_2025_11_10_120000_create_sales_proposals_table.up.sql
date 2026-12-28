-- Generated from database/migrations/2025_11_10_120000_create_sales_proposals_table.php
CREATE TABLE IF NOT EXISTS sales_proposals (
    id BIGSERIAL PRIMARY KEY,
    proposal_number VARCHAR(255) NOT NULL,
    proposal_date DATE NOT NULL,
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
    payment_terms VARCHAR(255),
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT sales_proposals_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT sales_proposals_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES sales_invoices(id) ON DELETE SET NULL,
    CONSTRAINT sales_proposals_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT sales_proposals_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sales_proposals_creator_id_index ON sales_proposals (creator_id);
CREATE INDEX IF NOT EXISTS sales_proposals_created_by_index ON sales_proposals (created_by);
CREATE INDEX IF NOT EXISTS sales_proposals_status_proposal_date_index ON sales_proposals (status, proposal_date);
CREATE INDEX IF NOT EXISTS sales_proposals_customer_id_index ON sales_proposals (customer_id);
