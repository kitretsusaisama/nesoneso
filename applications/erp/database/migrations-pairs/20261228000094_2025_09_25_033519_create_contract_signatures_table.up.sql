-- Generated from packages/workdo/Contract/src/Database/Migrations/2025_09_25_033519_create_contract_signatures_table.php
CREATE TABLE IF NOT EXISTS contract_signatures (
    id BIGSERIAL PRIMARY KEY,
    contract_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    signature_type VARCHAR(255) NOT NULL DEFAULT 'digital',
    signature_data TEXT NOT NULL,
    signed_at TIMESTAMP(0) WITHOUT TIME ZONE NOT NULL,
    creator_id BIGINT,
    created_by BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT contract_signatures_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT contract_signatures_contract_id_foreign FOREIGN KEY (contract_id) REFERENCES contracts(id) ON DELETE CASCADE,
    CONSTRAINT contract_signatures_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS contract_signatures_contract_id_user_id_unique ON contract_signatures (contract_id, user_id);
