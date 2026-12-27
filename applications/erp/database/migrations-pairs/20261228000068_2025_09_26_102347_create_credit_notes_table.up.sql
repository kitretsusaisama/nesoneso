-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102347_create_credit_notes_table.php
CREATE TABLE IF NOT EXISTS credit_notes (
    id BIGSERIAL PRIMARY KEY,
    credit_note_number VARCHAR(255) NOT NULL,
    credit_note_date DATE NOT NULL,
    customer_id BIGINT NOT NULL,
    invoice_id BIGINT,
    return_id BIGINT,
    reason VARCHAR(255) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'partial', 'applied', 'cancelled')),
    subtotal NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    applied_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    balance_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    notes TEXT,
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT credit_notes_customer_id_foreign FOREIGN KEY (customer_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT credit_notes_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES sales_invoices(id) ON DELETE SET NULL,
    CONSTRAINT credit_notes_return_id_foreign FOREIGN KEY (return_id) REFERENCES sales_invoice_returns(id) ON DELETE SET NULL,
    CONSTRAINT credit_notes_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT credit_notes_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT credit_notes_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS credit_notes_approved_by_index ON credit_notes (approved_by);
CREATE INDEX IF NOT EXISTS credit_notes_creator_id_index ON credit_notes (creator_id);
CREATE INDEX IF NOT EXISTS credit_notes_created_by_index ON credit_notes (created_by);
CREATE INDEX IF NOT EXISTS credit_notes_status_credit_note_date_index ON credit_notes (status, credit_note_date);
CREATE INDEX IF NOT EXISTS credit_notes_customer_id_index ON credit_notes (customer_id);
