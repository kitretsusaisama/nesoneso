-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_13_083935_create_announcements_table.php
CREATE TABLE IF NOT EXISTS announcements (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    announcement_category_id BIGINT,
    start_date DATE,
    end_date DATE,
    priority VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('active', 'inactive', 'draft')),
    description TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    approved_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT announcements_announcement_category_id_foreign FOREIGN KEY (announcement_category_id) REFERENCES announcement_categories(id) ON DELETE SET NULL,
    CONSTRAINT announcements_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT announcements_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT announcements_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS announcements_creator_id_index ON announcements (creator_id);
CREATE INDEX IF NOT EXISTS announcements_created_by_index ON announcements (created_by);
CREATE INDEX IF NOT EXISTS announcements_approved_by_index ON announcements (approved_by);
