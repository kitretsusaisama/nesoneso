-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103900_create_job_postings_table.php
CREATE TABLE IF NOT EXISTS job_postings (
    id BIGSERIAL PRIMARY KEY,
    code VARCHAR(255) NOT NULL,
    posting_code VARCHAR(255) NOT NULL,
    title VARCHAR(255) NOT NULL,
    position INTEGER,
    priority VARCHAR(255) NOT NULL DEFAULT '0',
    min_experience NUMERIC(10, 1),
    max_experience NUMERIC(10, 1),
    min_salary NUMERIC(10, 2),
    max_salary NUMERIC(10, 2),
    description TEXT,
    requirements TEXT,
    skills TEXT,
    benefits TEXT,
    terms_condition TEXT,
    show_terms_condition BOOLEAN NOT NULL DEFAULT FALSE,
    application_deadline VARCHAR(255),
    is_published BOOLEAN NOT NULL DEFAULT FALSE,
    publish_date VARCHAR(255),
    is_featured BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(255) NOT NULL DEFAULT '0',
    job_application VARCHAR(255) NOT NULL DEFAULT 'existing',
    application_url VARCHAR(255),
    applicant JSONB,
    visibility JSONB,
    custom_questions JSONB,
    branch_id BIGINT,
    job_type_id BIGINT,
    location_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT job_postings_branch_id_foreign FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL,
    CONSTRAINT job_postings_job_type_id_foreign FOREIGN KEY (job_type_id) REFERENCES job_types(id) ON DELETE SET NULL,
    CONSTRAINT job_postings_location_id_foreign FOREIGN KEY (location_id) REFERENCES job_locations(id) ON DELETE SET NULL,
    CONSTRAINT job_postings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT job_postings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS job_postings_branch_id_index ON job_postings (branch_id);
CREATE INDEX IF NOT EXISTS job_postings_job_type_id_index ON job_postings (job_type_id);
CREATE INDEX IF NOT EXISTS job_postings_location_id_index ON job_postings (location_id);
CREATE INDEX IF NOT EXISTS job_postings_creator_id_index ON job_postings (creator_id);
CREATE INDEX IF NOT EXISTS job_postings_created_by_index ON job_postings (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS job_postings_posting_code_unique ON job_postings (posting_code);
