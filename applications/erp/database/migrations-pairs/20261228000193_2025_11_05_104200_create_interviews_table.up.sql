-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104200_create_interviews_table.php
CREATE TABLE IF NOT EXISTS interviews (
    id BIGSERIAL PRIMARY KEY,
    scheduled_date VARCHAR(255) NOT NULL,
    scheduled_time VARCHAR(255) NOT NULL,
    duration INTEGER,
    location VARCHAR(255),
    meeting_link VARCHAR(255),
    interviewer_ids JSONB,
    status VARCHAR(255) NOT NULL DEFAULT '0',
    feedback_submitted BOOLEAN NOT NULL DEFAULT FALSE,
    candidate_id BIGINT,
    job_id BIGINT,
    round_id BIGINT,
    interview_type_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT interviews_candidate_id_foreign FOREIGN KEY (candidate_id) REFERENCES candidates(id) ON DELETE SET NULL,
    CONSTRAINT interviews_job_id_foreign FOREIGN KEY (job_id) REFERENCES job_postings(id) ON DELETE SET NULL,
    CONSTRAINT interviews_round_id_foreign FOREIGN KEY (round_id) REFERENCES interview_rounds(id) ON DELETE SET NULL,
    CONSTRAINT interviews_interview_type_id_foreign FOREIGN KEY (interview_type_id) REFERENCES interview_types(id) ON DELETE SET NULL,
    CONSTRAINT interviews_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT interviews_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS interviews_candidate_id_index ON interviews (candidate_id);
CREATE INDEX IF NOT EXISTS interviews_job_id_index ON interviews (job_id);
CREATE INDEX IF NOT EXISTS interviews_round_id_index ON interviews (round_id);
CREATE INDEX IF NOT EXISTS interviews_interview_type_id_index ON interviews (interview_type_id);
CREATE INDEX IF NOT EXISTS interviews_creator_id_index ON interviews (creator_id);
CREATE INDEX IF NOT EXISTS interviews_created_by_index ON interviews (created_by);
