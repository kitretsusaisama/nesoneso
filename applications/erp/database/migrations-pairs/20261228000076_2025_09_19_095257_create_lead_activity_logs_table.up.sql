-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095257_create_lead_activity_logs_table.php
CREATE TABLE IF NOT EXISTS lead_activity_logs (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    lead_id BIGINT NOT NULL,
    log_type VARCHAR(255) NOT NULL,
    remark TEXT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT lead_activity_logs_lead_id_foreign FOREIGN KEY (lead_id) REFERENCES leads(id) ON DELETE CASCADE,
    CONSTRAINT lead_activity_logs_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS lead_activity_logs_user_id_index ON lead_activity_logs (user_id);
CREATE INDEX IF NOT EXISTS lead_activity_logs_lead_id_index ON lead_activity_logs (lead_id);
