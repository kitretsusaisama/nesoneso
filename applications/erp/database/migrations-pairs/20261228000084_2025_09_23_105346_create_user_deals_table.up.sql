-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_23_105346_create_user_deals_table.php
CREATE TABLE IF NOT EXISTS user_deals (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    deal_id BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT user_deals_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT user_deals_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS user_deals_user_id_index ON user_deals (user_id);
CREATE INDEX IF NOT EXISTS user_deals_deal_id_index ON user_deals (deal_id);
CREATE UNIQUE INDEX IF NOT EXISTS user_deals_user_id_deal_id_unique ON user_deals (user_id, deal_id);
