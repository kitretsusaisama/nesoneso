-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_15_035216_create_event_departments_table.php
CREATE TABLE IF NOT EXISTS event_departments (
    id BIGSERIAL PRIMARY KEY,
    event_id BIGINT NOT NULL,
    department_id BIGINT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT event_departments_department_id_foreign FOREIGN KEY (department_id) REFERENCES departments(id) ON DELETE CASCADE,
    CONSTRAINT event_departments_event_id_foreign FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE,
    CONSTRAINT event_departments_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT event_departments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS event_departments_creator_id_index ON event_departments (creator_id);
CREATE INDEX IF NOT EXISTS event_departments_created_by_index ON event_departments (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS event_departments_event_id_department_id_unique ON event_departments (event_id, department_id);
