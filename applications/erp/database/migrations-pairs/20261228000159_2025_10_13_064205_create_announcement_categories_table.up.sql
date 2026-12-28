-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_13_064205_create_announcement_categories_table.php
CREATE TABLE IF NOT EXISTS announcement_categories (
    id BIGSERIAL PRIMARY KEY,
    announcement_category VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT announcement_categories_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT announcement_categories_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS announcement_categories_creator_id_index ON announcement_categories (creator_id);
CREATE INDEX IF NOT EXISTS announcement_categories_created_by_index ON announcement_categories (created_by);
