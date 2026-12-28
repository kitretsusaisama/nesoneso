-- Generated from packages/workdo/Webhook/src/Database/Migrations/2025_09_19_000001_create_webhook_modules_table.php
CREATE TABLE IF NOT EXISTS webhook_modules (
    id BIGSERIAL PRIMARY KEY,
    module VARCHAR(255) NOT NULL,
    submodule VARCHAR(255) NOT NULL,
    type VARCHAR(255) NOT NULL DEFAULT 'company',
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
