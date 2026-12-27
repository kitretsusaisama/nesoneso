-- Generated from database/migrations/2025_09_02_043140_create_email_templates_table.php
CREATE TABLE IF NOT EXISTS email_templates (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255),
    "from" VARCHAR(255),
    module_name VARCHAR(255),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT email_templates_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT email_templates_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS email_templates_creator_id_index ON email_templates (creator_id);
CREATE INDEX IF NOT EXISTS email_templates_created_by_index ON email_templates (created_by);
