-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_19_054403_create_vendors_table.php
CREATE TABLE IF NOT EXISTS vendors (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    vendor_code VARCHAR(255) NOT NULL,
    company_name VARCHAR(255) NOT NULL,
    contact_person_name VARCHAR(255) NOT NULL,
    contact_person_email VARCHAR(255),
    contact_person_mobile VARCHAR(255),
    tax_number VARCHAR(255),
    payment_terms VARCHAR(255),
    billing_address JSONB,
    shipping_address JSONB,
    same_as_billing BOOLEAN NOT NULL DEFAULT FALSE,
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT vendors_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT vendors_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT vendors_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS vendors_user_id_index ON vendors (user_id);
CREATE INDEX IF NOT EXISTS vendors_creator_id_index ON vendors (creator_id);
CREATE INDEX IF NOT EXISTS vendors_created_by_index ON vendors (created_by);
