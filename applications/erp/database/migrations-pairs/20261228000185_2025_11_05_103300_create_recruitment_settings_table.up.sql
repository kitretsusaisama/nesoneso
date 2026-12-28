-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103300_create_recruitment_settings_table.php
CREATE TABLE IF NOT EXISTS recruitment_settings (
    id BIGSERIAL PRIMARY KEY,
    key VARCHAR(255) NOT NULL,
    value TEXT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT recruitment_settings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS recruitment_settings_created_by_index ON recruitment_settings (created_by);
