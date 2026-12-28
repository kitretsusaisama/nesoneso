-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_03_064139_create_attendances_table.php
CREATE TABLE IF NOT EXISTS attendances (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    shift_id BIGINT NOT NULL,
    date DATE NOT NULL,
    clock_in TIMESTAMP(0) WITHOUT TIME ZONE NOT NULL,
    clock_out TIMESTAMP(0) WITHOUT TIME ZONE,
    break_hour NUMERIC(8, 2) DEFAULT 0,
    total_hour NUMERIC(8, 2) DEFAULT 0,
    overtime_hours NUMERIC(8, 2) DEFAULT 0,
    overtime_amount NUMERIC(10, 2) DEFAULT 0,
    status VARCHAR(255) NOT NULL DEFAULT 'present' CHECK (status IN ('present', 'half day', 'absent')),
    notes TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT attendances_shift_id_foreign FOREIGN KEY (shift_id) REFERENCES shifts(id) ON DELETE CASCADE,
    CONSTRAINT attendances_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT attendances_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT attendances_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS attendances_creator_id_index ON attendances (creator_id);
CREATE INDEX IF NOT EXISTS attendances_created_by_index ON attendances (created_by);
