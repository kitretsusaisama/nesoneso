-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_07_093544_create_terminations_table.php
CREATE TABLE IF NOT EXISTS terminations (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    termination_type_id BIGINT,
    notice_date DATE,
    termination_date DATE,
    reason VARCHAR(255) NOT NULL,
    description TEXT,
    document VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT terminations_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT terminations_termination_type_id_foreign FOREIGN KEY (termination_type_id) REFERENCES termination_types(id) ON DELETE SET NULL,
    CONSTRAINT terminations_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT terminations_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT terminations_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS terminations_creator_id_index ON terminations (creator_id);
CREATE INDEX IF NOT EXISTS terminations_created_by_index ON terminations (created_by);
