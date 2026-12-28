-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_24_101253_create_deal_calls_table.php
CREATE TABLE IF NOT EXISTS deal_calls (
    id BIGSERIAL PRIMARY KEY,
    deal_id BIGINT NOT NULL,
    subject VARCHAR(255) NOT NULL,
    call_type VARCHAR(255) NOT NULL,
    duration VARCHAR(255) NOT NULL,
    user_id BIGINT,
    description TEXT,
    call_result TEXT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deal_calls_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE,
    CONSTRAINT deal_calls_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS deal_calls_deal_id_index ON deal_calls (deal_id);
CREATE INDEX IF NOT EXISTS deal_calls_user_id_index ON deal_calls (user_id);
