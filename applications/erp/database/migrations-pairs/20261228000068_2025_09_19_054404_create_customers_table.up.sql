-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_19_054404_create_customers_table.php
CREATE TABLE IF NOT EXISTS customers (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT,
    customer_code VARCHAR(255) NOT NULL,
    company_name VARCHAR(255) NOT NULL,
    contact_person_name VARCHAR(255) NOT NULL,
    contact_person_email VARCHAR(255) NOT NULL,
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
    CONSTRAINT customers_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT customers_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT customers_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS customers_user_id_index ON customers (user_id);
CREATE INDEX IF NOT EXISTS customers_creator_id_index ON customers (creator_id);
CREATE INDEX IF NOT EXISTS customers_created_by_index ON customers (created_by);
