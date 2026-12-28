-- Generated from packages/workdo/Webhook/src/Database/Migrations/2025_09_19_000002_create_webhooks_table.php
CREATE TABLE IF NOT EXISTS webhooks (
    id BIGSERIAL PRIMARY KEY,
    method VARCHAR(255) NOT NULL DEFAULT 'POST' CHECK (method IN ('GET', 'POST')),
    action BIGINT,
    url VARCHAR(255) NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT webhooks_action_foreign FOREIGN KEY (action) REFERENCES webhook_modules(id) ON DELETE SET NULL,
    CONSTRAINT webhooks_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT webhooks_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS webhooks_action_index ON webhooks (action);
CREATE INDEX IF NOT EXISTS webhooks_creator_id_index ON webhooks (creator_id);
CREATE INDEX IF NOT EXISTS webhooks_created_by_index ON webhooks (created_by);
