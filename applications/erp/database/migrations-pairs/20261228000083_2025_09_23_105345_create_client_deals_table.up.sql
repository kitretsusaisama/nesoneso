-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_23_105345_create_client_deals_table.php
CREATE TABLE IF NOT EXISTS client_deals (
    id BIGSERIAL PRIMARY KEY,
    client_id BIGINT NOT NULL,
    deal_id BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT client_deals_client_id_foreign FOREIGN KEY (client_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT client_deals_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS client_deals_client_id_index ON client_deals (client_id);
CREATE INDEX IF NOT EXISTS client_deals_deal_id_index ON client_deals (deal_id);
CREATE UNIQUE INDEX IF NOT EXISTS client_deals_client_id_deal_id_unique ON client_deals (client_id, deal_id);
