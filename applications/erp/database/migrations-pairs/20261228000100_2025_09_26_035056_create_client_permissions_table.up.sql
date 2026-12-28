-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035056_create_client_permissions_table.php
CREATE TABLE IF NOT EXISTS client_permissions (
    id BIGSERIAL PRIMARY KEY,
    client_id BIGINT NOT NULL,
    deal_id BIGINT NOT NULL,
    permissions JSONB,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT client_permissions_client_id_foreign FOREIGN KEY (client_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT client_permissions_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS client_permissions_client_id_index ON client_permissions (client_id);
CREATE INDEX IF NOT EXISTS client_permissions_deal_id_index ON client_permissions (deal_id);
CREATE UNIQUE INDEX IF NOT EXISTS client_permissions_client_id_deal_id_unique ON client_permissions (client_id, deal_id);
