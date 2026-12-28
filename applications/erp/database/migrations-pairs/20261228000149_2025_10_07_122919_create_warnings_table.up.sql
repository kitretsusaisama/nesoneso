-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_07_122919_create_warnings_table.php
CREATE TABLE IF NOT EXISTS warnings (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL,
    warning_by BIGINT,
    warning_type_id BIGINT,
    subject VARCHAR(255) NOT NULL,
    severity VARCHAR(255) NOT NULL,
    warning_date DATE,
    description TEXT,
    document VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    employee_response VARCHAR(255),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT warnings_warning_type_id_foreign FOREIGN KEY (warning_type_id) REFERENCES warning_types(id) ON DELETE SET NULL,
    CONSTRAINT warnings_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT warnings_warning_by_foreign FOREIGN KEY (warning_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT warnings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT warnings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS warnings_creator_id_index ON warnings (creator_id);
CREATE INDEX IF NOT EXISTS warnings_created_by_index ON warnings (created_by);
