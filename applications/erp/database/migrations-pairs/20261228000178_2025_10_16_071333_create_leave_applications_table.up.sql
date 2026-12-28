-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_16_071333_create_leave_applications_table.php
CREATE TABLE IF NOT EXISTS leave_applications (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    leave_type_id BIGINT,
    start_date DATE,
    end_date DATE,
    total_days INTEGER,
    reason TEXT NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    attachment VARCHAR(255),
    approver_comment TEXT,
    approved_by BIGINT,
    approved_at TIMESTAMP(0) WITHOUT TIME ZONE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT leave_applications_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT leave_applications_leave_type_id_foreign FOREIGN KEY (leave_type_id) REFERENCES leave_types(id) ON DELETE SET NULL,
    CONSTRAINT leave_applications_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT leave_applications_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT leave_applications_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS leave_applications_creator_id_index ON leave_applications (creator_id);
CREATE INDEX IF NOT EXISTS leave_applications_created_by_index ON leave_applications (created_by);
