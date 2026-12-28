-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104100_create_interview_rounds_table.php
CREATE TABLE IF NOT EXISTS interview_rounds (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    sequence_number INTEGER,
    description TEXT,
    status VARCHAR(255) NOT NULL DEFAULT '0',
    job_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT interview_rounds_job_id_foreign FOREIGN KEY (job_id) REFERENCES job_postings(id) ON DELETE SET NULL,
    CONSTRAINT interview_rounds_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT interview_rounds_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS interview_rounds_job_id_index ON interview_rounds (job_id);
CREATE INDEX IF NOT EXISTS interview_rounds_creator_id_index ON interview_rounds (creator_id);
CREATE INDEX IF NOT EXISTS interview_rounds_created_by_index ON interview_rounds (created_by);
