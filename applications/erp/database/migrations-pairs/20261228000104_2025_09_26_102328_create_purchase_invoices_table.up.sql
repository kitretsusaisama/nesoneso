-- Generated from database/migrations/2025_09_26_102328_create_purchase_invoices_table.php
CREATE TABLE IF NOT EXISTS purchase_invoices (
    id BIGSERIAL PRIMARY KEY,
    invoice_number VARCHAR(255) NOT NULL,
    invoice_date DATE NOT NULL,
    due_date DATE NOT NULL,
    vendor_id BIGINT NOT NULL,
    warehouse_id BIGINT,
    subtotal NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    paid_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    debit_note_applied NUMERIC(15, 2) NOT NULL DEFAULT 0,
    balance_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted', 'partial', 'paid', 'overdue')),
    payment_terms VARCHAR(255),
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT purchase_invoices_vendor_id_foreign FOREIGN KEY (vendor_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT purchase_invoices_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT purchase_invoices_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS purchase_invoices_creator_id_index ON purchase_invoices (creator_id);
CREATE INDEX IF NOT EXISTS purchase_invoices_created_by_index ON purchase_invoices (created_by);
CREATE INDEX IF NOT EXISTS purchase_invoices_status_invoice_date_index ON purchase_invoices (status, invoice_date);
CREATE INDEX IF NOT EXISTS purchase_invoices_vendor_id_index ON purchase_invoices (vendor_id);
