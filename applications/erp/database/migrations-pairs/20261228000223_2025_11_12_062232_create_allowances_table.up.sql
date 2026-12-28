-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_062232_create_allowances_table.php
CREATE TABLE IF NOT EXISTS allowances (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    allowance_type_id BIGINT NOT NULL,
    type VARCHAR(255) NOT NULL CHECK (type IN ('fixed', 'percentage')),
    amount NUMERIC(10, 2) NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT allowances_allowance_type_id_foreign FOREIGN KEY (allowance_type_id) REFERENCES allowance_types(id) ON DELETE CASCADE,
    CONSTRAINT allowances_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT allowances_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT allowances_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS allowances_creator_id_index ON allowances (creator_id);
CREATE INDEX IF NOT EXISTS allowances_created_by_index ON allowances (created_by);
