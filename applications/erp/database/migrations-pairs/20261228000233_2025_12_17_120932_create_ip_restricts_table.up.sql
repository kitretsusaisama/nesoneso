-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_12_17_120932_create_ip_restricts_table.php
CREATE TABLE IF NOT EXISTS ip_restricts (
    id BIGSERIAL PRIMARY KEY,
    ip VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT ip_restricts_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT ip_restricts_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ip_restricts_creator_id_index ON ip_restricts (creator_id);
CREATE INDEX IF NOT EXISTS ip_restricts_created_by_index ON ip_restricts (created_by);
