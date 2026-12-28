-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_061951_create_deductions_table.php
CREATE TABLE IF NOT EXISTS deductions (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    deduction_type_id BIGINT NOT NULL,
    type VARCHAR(255) NOT NULL CHECK (type IN ('fixed', 'percentage')),
    amount NUMERIC(10, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT deductions_deduction_type_id_foreign FOREIGN KEY (deduction_type_id) REFERENCES deduction_types(id) ON DELETE CASCADE,
    CONSTRAINT deductions_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT deductions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT deductions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS deductions_creator_id_index ON deductions (creator_id);
CREATE INDEX IF NOT EXISTS deductions_created_by_index ON deductions (created_by);
