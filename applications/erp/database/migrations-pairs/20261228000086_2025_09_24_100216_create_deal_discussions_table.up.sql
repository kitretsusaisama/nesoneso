-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_24_100216_create_deal_discussions_table.php
CREATE TABLE IF NOT EXISTS deal_discussions (
    id BIGSERIAL PRIMARY KEY,
    deal_id BIGINT NOT NULL,
    comment TEXT NOT NULL,
    creator_id BIGINT NOT NULL,
    created_by BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deal_discussions_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE,
    CONSTRAINT deal_discussions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT deal_discussions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deal_discussions_deal_id_index ON deal_discussions (deal_id);
CREATE INDEX IF NOT EXISTS deal_discussions_creator_id_index ON deal_discussions (creator_id);
CREATE INDEX IF NOT EXISTS deal_discussions_created_by_index ON deal_discussions (created_by);
