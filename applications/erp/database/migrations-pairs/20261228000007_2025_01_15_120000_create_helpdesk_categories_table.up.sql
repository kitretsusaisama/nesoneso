-- Generated from database/migrations/2025_01_15_120000_create_helpdesk_categories_table.php
CREATE TABLE IF NOT EXISTS helpdesk_categories (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    color VARCHAR(7) NOT NULL DEFAULT '#3B82F6',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT helpdesk_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT helpdesk_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS helpdesk_categories_creator_id_index ON helpdesk_categories (creator_id);
CREATE INDEX IF NOT EXISTS helpdesk_categories_created_by_index ON helpdesk_categories (created_by);
