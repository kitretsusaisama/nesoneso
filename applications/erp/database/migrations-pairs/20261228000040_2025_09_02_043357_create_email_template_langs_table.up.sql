-- Generated from database/migrations/2025_09_02_043357_create_email_template_langs_table.php
CREATE TABLE IF NOT EXISTS email_template_langs (
    id BIGSERIAL PRIMARY KEY,
    parent_id INTEGER NOT NULL DEFAULT 0,
    lang VARCHAR(255),
    subject VARCHAR(255),
    content TEXT,
    module_name VARCHAR(255),
    variables JSONB,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
