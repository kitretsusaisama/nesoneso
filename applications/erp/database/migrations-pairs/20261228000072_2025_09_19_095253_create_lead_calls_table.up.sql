-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095253_create_lead_calls_table.php
CREATE TABLE IF NOT EXISTS lead_calls (
    id BIGSERIAL PRIMARY KEY,
    lead_id BIGINT NOT NULL,
    subject VARCHAR(255) NOT NULL,
    call_type VARCHAR(255) NOT NULL,
    duration VARCHAR(255) NOT NULL,
    user_id BIGINT NOT NULL,
    description TEXT,
    call_result TEXT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT lead_calls_lead_id_foreign FOREIGN KEY (lead_id) REFERENCES leads(id) ON DELETE CASCADE,
    CONSTRAINT lead_calls_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS lead_calls_lead_id_index ON lead_calls (lead_id);
CREATE INDEX IF NOT EXISTS lead_calls_user_id_index ON lead_calls (user_id);
