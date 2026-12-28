-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104000_create_candidates_table.php
CREATE TABLE IF NOT EXISTS candidates (
    id BIGSERIAL PRIMARY KEY,
    tracking_id VARCHAR(255),
    first_name VARCHAR(255) NOT NULL,
    last_name VARCHAR(255) NOT NULL,
    email VARCHAR(255) NOT NULL,
    phone VARCHAR(255),
    gender VARCHAR(255),
    dob DATE,
    country VARCHAR(255),
    state VARCHAR(255),
    city VARCHAR(255),
    current_company VARCHAR(255),
    current_position VARCHAR(255),
    experience_years NUMERIC(10, 2),
    current_salary NUMERIC(10, 2),
    expected_salary NUMERIC(10, 2),
    notice_period VARCHAR(255),
    skills TEXT,
    education TEXT,
    portfolio_url VARCHAR(255),
    linkedin_url VARCHAR(255),
    profile_path VARCHAR(255),
    resume_path VARCHAR(255),
    cover_letter_path VARCHAR(255),
    status VARCHAR(255) NOT NULL DEFAULT '0',
    application_date DATE,
    custom_question TEXT,
    job_id BIGINT,
    user_id BIGINT,
    source_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT candidates_job_id_foreign FOREIGN KEY (job_id) REFERENCES job_postings(id) ON DELETE SET NULL,
    CONSTRAINT candidates_user_id_foreign FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT candidates_source_id_foreign FOREIGN KEY (source_id) REFERENCES candidate_sources(id) ON DELETE SET NULL,
    CONSTRAINT candidates_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT candidates_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS candidates_job_id_index ON candidates (job_id);
CREATE INDEX IF NOT EXISTS candidates_user_id_index ON candidates (user_id);
CREATE INDEX IF NOT EXISTS candidates_source_id_index ON candidates (source_id);
CREATE INDEX IF NOT EXISTS candidates_creator_id_index ON candidates (creator_id);
CREATE INDEX IF NOT EXISTS candidates_created_by_index ON candidates (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS candidates_tracking_id_unique ON candidates (tracking_id);
