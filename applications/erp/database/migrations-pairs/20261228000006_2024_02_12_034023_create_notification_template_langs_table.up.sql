-- Generated from database/migrations/2024_02_12_034023_create_notification_template_langs_table.php
CREATE TABLE IF NOT EXISTS notification_template_langs (
    id BIGSERIAL PRIMARY KEY,
    parent_id INTEGER NOT NULL DEFAULT 0,
    lang VARCHAR(255),
    module VARCHAR(255),
    content TEXT,
    variables JSONB,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
