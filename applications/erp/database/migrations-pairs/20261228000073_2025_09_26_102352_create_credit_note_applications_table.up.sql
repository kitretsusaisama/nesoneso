-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102352_create_credit_note_applications_table.php
CREATE TABLE IF NOT EXISTS credit_note_applications (
    id BIGSERIAL PRIMARY KEY,
    credit_note_id BIGINT NOT NULL,
    payment_id BIGINT,
    applied_amount NUMERIC(15, 2) NOT NULL,
    application_date DATE NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT credit_note_applications_credit_note_id_foreign FOREIGN KEY (credit_note_id) REFERENCES credit_notes(id) ON DELETE CASCADE,
    CONSTRAINT credit_note_applications_payment_id_foreign FOREIGN KEY (payment_id) REFERENCES customer_payments(id) ON DELETE CASCADE,
    CONSTRAINT credit_note_applications_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT credit_note_applications_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS credit_note_applications_creator_id_index ON credit_note_applications (creator_id);
CREATE INDEX IF NOT EXISTS credit_note_applications_created_by_index ON credit_note_applications (created_by);
