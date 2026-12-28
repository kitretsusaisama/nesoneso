-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_24_095534_create_deal_emails_table.php
CREATE TABLE IF NOT EXISTS deal_emails (
    id BIGSERIAL PRIMARY KEY,
    deal_id BIGINT NOT NULL,
    "to" VARCHAR(255) NOT NULL,
    subject VARCHAR(255) NOT NULL,
    description TEXT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deal_emails_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deal_emails_deal_id_index ON deal_emails (deal_id);
