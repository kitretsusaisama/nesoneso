-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_09_071422_create_holiday_types_table.php
CREATE TABLE IF NOT EXISTS holiday_types (
    id BIGSERIAL PRIMARY KEY,
    holiday_type VARCHAR(255) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT holiday_types_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT holiday_types_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS holiday_types_creator_id_index ON holiday_types (creator_id);
CREATE INDEX IF NOT EXISTS holiday_types_created_by_index ON holiday_types (created_by);
