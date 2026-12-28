-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095252_create_user_leads_table.php
CREATE TABLE IF NOT EXISTS user_leads (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    lead_id BIGINT NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT user_leads_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT user_leads_lead_id_foreign FOREIGN KEY (lead_id) REFERENCES leads(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS user_leads_user_id_index ON user_leads (user_id);
CREATE INDEX IF NOT EXISTS user_leads_lead_id_index ON user_leads (lead_id);
CREATE UNIQUE INDEX IF NOT EXISTS user_leads_user_id_lead_id_unique ON user_leads (user_id, lead_id);
