-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104500_create_offers_table.php
CREATE TABLE IF NOT EXISTS offers (
    id BIGSERIAL PRIMARY KEY,
    candidate_id BIGINT NOT NULL,
    job_id BIGINT,
    offer_date DATE NOT NULL,
    position VARCHAR(255) NOT NULL,
    department_id BIGINT,
    salary NUMERIC(10, 2) NOT NULL,
    bonus NUMERIC(10, 2),
    equity VARCHAR(255),
    benefits TEXT,
    start_date DATE NOT NULL,
    expiration_date DATE NOT NULL,
    offer_letter_path VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT '0',
    response_date DATE,
    decline_reason TEXT,
    converted_to_employee BOOLEAN NOT NULL DEFAULT FALSE,
    employee_id BIGINT,
    approved_by BIGINT,
    approval_status VARCHAR(255) NOT NULL DEFAULT 'pending',
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT offers_candidate_id_foreign FOREIGN KEY (candidate_id) REFERENCES candidates(id) ON DELETE CASCADE,
    CONSTRAINT offers_job_id_foreign FOREIGN KEY (job_id) REFERENCES job_postings(id) ON DELETE SET NULL,
    CONSTRAINT offers_department_id_foreign FOREIGN KEY (department_id) REFERENCES departments(id) ON DELETE SET NULL,
    CONSTRAINT offers_employee_id_foreign FOREIGN KEY (employee_id) REFERENCES employees(id) ON DELETE SET NULL,
    CONSTRAINT offers_approved_by_foreign FOREIGN KEY (approved_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT offers_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT offers_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS offers_candidate_id_index ON offers (candidate_id);
CREATE INDEX IF NOT EXISTS offers_job_id_index ON offers (job_id);
CREATE INDEX IF NOT EXISTS offers_department_id_index ON offers (department_id);
CREATE INDEX IF NOT EXISTS offers_employee_id_index ON offers (employee_id);
CREATE INDEX IF NOT EXISTS offers_approved_by_index ON offers (approved_by);
CREATE INDEX IF NOT EXISTS offers_creator_id_index ON offers (creator_id);
CREATE INDEX IF NOT EXISTS offers_created_by_index ON offers (created_by);
