-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_07_060235_create_resignations_table.php
CREATE TABLE IF NOT EXISTS resignations (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT,
    last_working_date VARCHAR(255) NOT NULL,
    reason VARCHAR(255) NOT NULL,
    description VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'rejected')),
    document VARCHAR(255),
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT resignations_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT resignations_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT resignations_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT resignations_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS resignations_creator_id_index ON resignations (creator_id);
CREATE INDEX IF NOT EXISTS resignations_created_by_index ON resignations (created_by);
