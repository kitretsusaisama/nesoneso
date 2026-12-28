-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_13_085010_create_announcement_departments_table.php
CREATE TABLE IF NOT EXISTS announcement_departments (
    id BIGSERIAL PRIMARY KEY,
    announcement_id BIGINT NOT NULL,
    department_id BIGINT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT announcement_departments_announcement_id_foreign FOREIGN KEY (announcement_id) REFERENCES announcements(id) ON DELETE CASCADE,
    CONSTRAINT announcement_departments_department_id_foreign FOREIGN KEY (department_id) REFERENCES departments(id) ON DELETE CASCADE,
    CONSTRAINT announcement_departments_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT announcement_departments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS announcement_departments_creator_id_index ON announcement_departments (creator_id);
CREATE INDEX IF NOT EXISTS announcement_departments_created_by_index ON announcement_departments (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS announcement_departments_announcement_id_department_id_unique ON announcement_departments (announcement_id, department_id);
