-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_19_113908_create_account_types_table.php
CREATE TABLE IF NOT EXISTS account_types (
    id BIGSERIAL PRIMARY KEY,
    category_id BIGINT NOT NULL,
    name VARCHAR(255) NOT NULL,
    code VARCHAR(255) NOT NULL,
    normal_balance VARCHAR(255) NOT NULL CHECK (normal_balance IN ('debit', 'credit')),
    description TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    is_system_type BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT account_types_category_id_foreign FOREIGN KEY (category_id) REFERENCES account_categories(id) ON DELETE CASCADE,
    CONSTRAINT account_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT account_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS account_types_creator_id_index ON account_types (creator_id);
CREATE INDEX IF NOT EXISTS account_types_created_by_index ON account_types (created_by);
