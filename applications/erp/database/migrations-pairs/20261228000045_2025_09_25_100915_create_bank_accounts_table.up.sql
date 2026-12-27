-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100915_create_bank_accounts_table.php
CREATE TABLE IF NOT EXISTS bank_accounts (
    id BIGSERIAL PRIMARY KEY,
    account_number VARCHAR(255) NOT NULL,
    account_name VARCHAR(255) NOT NULL,
    bank_name VARCHAR(255) NOT NULL,
    branch_name VARCHAR(255),
    account_type VARCHAR(255) NOT NULL DEFAULT '0',
    payment_gateway VARCHAR(255),
    opening_balance NUMERIC(10, 2),
    current_balance NUMERIC(10, 2),
    iban VARCHAR(255),
    swift_code VARCHAR(255),
    routing_number VARCHAR(255),
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    gl_account_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT bank_accounts_gl_account_id_foreign FOREIGN KEY (gl_account_id) REFERENCES chart_of_accounts(id) ON DELETE SET NULL,
    CONSTRAINT bank_accounts_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT bank_accounts_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS bank_accounts_creator_id_index ON bank_accounts (creator_id);
CREATE INDEX IF NOT EXISTS bank_accounts_created_by_index ON bank_accounts (created_by);
