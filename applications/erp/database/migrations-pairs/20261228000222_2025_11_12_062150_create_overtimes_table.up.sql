-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_062150_create_overtimes_table.php
CREATE TABLE IF NOT EXISTS overtimes (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    employee_id BIGINT NOT NULL,
    total_days INTEGER NOT NULL,
    hours NUMERIC(8, 2) NOT NULL,
    rate NUMERIC(10, 2) NOT NULL,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    notes TEXT,
    status VARCHAR(255) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'expired')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT overtimes_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT overtimes_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT overtimes_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS overtimes_creator_id_index ON overtimes (creator_id);
CREATE INDEX IF NOT EXISTS overtimes_created_by_index ON overtimes (created_by);
