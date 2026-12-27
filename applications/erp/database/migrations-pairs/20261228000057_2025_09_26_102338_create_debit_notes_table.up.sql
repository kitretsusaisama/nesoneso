-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102338_create_debit_notes_table.php
CREATE TABLE IF NOT EXISTS debit_notes (
    id BIGSERIAL PRIMARY KEY,
    debit_note_number VARCHAR(255) NOT NULL,
    debit_note_date DATE NOT NULL,
    vendor_id BIGINT NOT NULL,
    invoice_id BIGINT,
    return_id BIGINT,
    reason VARCHAR(255) NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'partial', 'applied')),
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
    CONSTRAINT debit_notes_vendor_id_foreign FOREIGN KEY (vendor_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT debit_notes_invoice_id_foreign FOREIGN KEY (invoice_id) REFERENCES purchase_invoices(id) ON DELETE SET NULL,
    CONSTRAINT debit_notes_return_id_foreign FOREIGN KEY (return_id) REFERENCES purchase_returns(id) ON DELETE SET NULL,
    CONSTRAINT debit_notes_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT debit_notes_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT debit_notes_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS debit_notes_creator_id_index ON debit_notes (creator_id);
CREATE INDEX IF NOT EXISTS debit_notes_created_by_index ON debit_notes (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS debit_notes_debit_note_number_unique ON debit_notes (debit_note_number);
