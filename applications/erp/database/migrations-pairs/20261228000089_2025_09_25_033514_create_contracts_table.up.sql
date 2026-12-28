-- Generated from packages/workdo/Contract/src/Database/Migrations/2025_09_25_033514_create_contracts_table.php
CREATE TABLE IF NOT EXISTS contracts (
    id BIGSERIAL PRIMARY KEY,
    subject VARCHAR(255) NOT NULL,
    value NUMERIC(10, 2),
    start_date DATE,
    end_date DATE,
    description TEXT,
    status VARCHAR(255) NOT NULL DEFAULT '0',
    source_type VARCHAR(255) NOT NULL DEFAULT 'contract',
    template_number VARCHAR(255),
    contract_number VARCHAR(255),
    user_id BIGINT,
    type_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT contracts_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT contracts_type_id_foreign FOREIGN KEY (type_id) REFERENCES contract_types(id) ON DELETE SET NULL,
    CONSTRAINT contracts_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT contracts_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS contracts_creator_id_index ON contracts (creator_id);
CREATE INDEX IF NOT EXISTS contracts_created_by_index ON contracts (created_by);
