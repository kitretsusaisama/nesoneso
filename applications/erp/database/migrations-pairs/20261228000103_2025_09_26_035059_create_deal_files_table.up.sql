-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035059_create_deal_files_table.php
CREATE TABLE IF NOT EXISTS deal_files (
    id BIGSERIAL PRIMARY KEY,
    deal_id BIGINT NOT NULL,
    file_name VARCHAR(255) NOT NULL,
    file_path VARCHAR(255) NOT NULL,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deal_files_deal_id_foreign FOREIGN KEY (deal_id) REFERENCES deals(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deal_files_deal_id_index ON deal_files (deal_id);
