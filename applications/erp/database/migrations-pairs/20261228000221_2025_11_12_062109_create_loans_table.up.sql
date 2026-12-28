-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_12_062109_create_loans_table.php
CREATE TABLE IF NOT EXISTS loans (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    employee_id BIGINT NOT NULL,
    loan_type_id BIGINT NOT NULL,
    type VARCHAR(255) NOT NULL CHECK (type IN ('fixed', 'percentage')),
    amount NUMERIC(10, 2) NOT NULL,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    reason TEXT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT loans_loan_type_id_foreign FOREIGN KEY (loan_type_id) REFERENCES loan_types(id) ON DELETE CASCADE,
    CONSTRAINT loans_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT loans_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT loans_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS loans_creator_id_index ON loans (creator_id);
CREATE INDEX IF NOT EXISTS loans_created_by_index ON loans (created_by);
