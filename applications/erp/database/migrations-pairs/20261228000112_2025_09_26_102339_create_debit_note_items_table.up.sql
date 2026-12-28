-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102339_create_debit_note_items_table.php
CREATE TABLE IF NOT EXISTS debit_note_items (
    id BIGSERIAL PRIMARY KEY,
    debit_note_id BIGINT NOT NULL,
    product_id BIGINT NOT NULL,
    quantity NUMERIC(15, 2) NOT NULL,
    unit_price NUMERIC(15, 2) NOT NULL,
    discount_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    discount_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    tax_percentage NUMERIC(5, 2) NOT NULL DEFAULT 0,
    tax_amount NUMERIC(15, 2) NOT NULL DEFAULT 0,
    total_amount NUMERIC(15, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT debit_note_items_debit_note_id_foreign FOREIGN KEY (debit_note_id) REFERENCES debit_notes(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS debit_note_items_creator_id_index ON debit_note_items (creator_id);
CREATE INDEX IF NOT EXISTS debit_note_items_created_by_index ON debit_note_items (created_by);
