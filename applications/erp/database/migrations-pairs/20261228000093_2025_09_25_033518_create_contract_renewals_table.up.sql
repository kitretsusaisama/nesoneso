-- Generated from packages/workdo/Contract/src/Database/Migrations/2025_09_25_033518_create_contract_renewals_table.php
CREATE TABLE IF NOT EXISTS contract_renewals (
    id BIGSERIAL PRIMARY KEY,
    contract_id BIGINT NOT NULL,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    value NUMERIC(10, 2),
    notes TEXT,
    status VARCHAR(255) NOT NULL DEFAULT 'pending',
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT contract_renewals_contract_id_foreign FOREIGN KEY (contract_id) REFERENCES contracts(id) ON DELETE CASCADE,
    CONSTRAINT contract_renewals_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT contract_renewals_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
