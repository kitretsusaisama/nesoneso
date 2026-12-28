-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_06_112503_create_promotions_table.php
CREATE TABLE IF NOT EXISTS promotions (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    previous_branch_id BIGINT,
    previous_department_id BIGINT,
    previous_designation_id BIGINT,
    current_branch_id BIGINT,
    current_department_id BIGINT,
    current_designation_id BIGINT,
    effective_date VARCHAR(255),
    reason VARCHAR(255),
    document VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    approved_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT promotions_previous_branch_id_foreign FOREIGN KEY (previous_branch_id) REFERENCES branches(id) ON DELETE SET NULL,
    CONSTRAINT promotions_previous_department_id_foreign FOREIGN KEY (previous_department_id) REFERENCES departments(id) ON DELETE SET NULL,
    CONSTRAINT promotions_previous_designation_id_foreign FOREIGN KEY (previous_designation_id) REFERENCES designations(id) ON DELETE SET NULL,
    CONSTRAINT promotions_current_branch_id_foreign FOREIGN KEY (current_branch_id) REFERENCES branches(id) ON DELETE SET NULL,
    CONSTRAINT promotions_current_department_id_foreign FOREIGN KEY (current_department_id) REFERENCES departments(id) ON DELETE SET NULL,
    CONSTRAINT promotions_current_designation_id_foreign FOREIGN KEY (current_designation_id) REFERENCES designations(id) ON DELETE SET NULL,
    CONSTRAINT promotions_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT promotions_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT promotions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT promotions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS promotions_creator_id_index ON promotions (creator_id);
CREATE INDEX IF NOT EXISTS promotions_created_by_index ON promotions (created_by);
