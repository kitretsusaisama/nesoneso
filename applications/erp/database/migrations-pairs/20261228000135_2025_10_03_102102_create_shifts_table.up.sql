-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_03_102102_create_shifts_table.php
CREATE TABLE IF NOT EXISTS shifts (
    id BIGSERIAL PRIMARY KEY,
    shift_name VARCHAR(255) NOT NULL,
    is_night_shift BOOLEAN NOT NULL DEFAULT FALSE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT shifts_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT shifts_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS shifts_creator_id_index ON shifts (creator_id);
CREATE INDEX IF NOT EXISTS shifts_created_by_index ON shifts (created_by);
