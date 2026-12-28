-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095254_create_lead_emails_table.php
CREATE TABLE IF NOT EXISTS lead_emails (
    id BIGSERIAL PRIMARY KEY,
    lead_id BIGINT NOT NULL,
    "to" VARCHAR(255) NOT NULL,
    subject VARCHAR(255) NOT NULL,
    description TEXT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT lead_emails_lead_id_foreign FOREIGN KEY (lead_id) REFERENCES leads(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS lead_emails_lead_id_index ON lead_emails (lead_id);
