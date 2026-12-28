-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095255_create_lead_discussions_table.php
CREATE TABLE IF NOT EXISTS lead_discussions (
    id BIGSERIAL PRIMARY KEY,
    lead_id BIGINT NOT NULL,
    comment TEXT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT lead_discussions_lead_id_foreign FOREIGN KEY (lead_id) REFERENCES leads(id) ON DELETE CASCADE,
    CONSTRAINT lead_discussions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT lead_discussions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS lead_discussions_lead_id_index ON lead_discussions (lead_id);
CREATE INDEX IF NOT EXISTS lead_discussions_creator_id_index ON lead_discussions (creator_id);
CREATE INDEX IF NOT EXISTS lead_discussions_created_by_index ON lead_discussions (created_by);
