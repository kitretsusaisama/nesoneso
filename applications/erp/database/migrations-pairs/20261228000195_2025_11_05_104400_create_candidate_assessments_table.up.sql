-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104400_create_candidate_assessments_table.php
CREATE TABLE IF NOT EXISTS candidate_assessments (
    id BIGSERIAL PRIMARY KEY,
    assessment_name VARCHAR(255) NOT NULL,
    score INTEGER,
    max_score INTEGER,
    pass_fail_status VARCHAR(255) NOT NULL DEFAULT '0',
    comments TEXT,
    assessment_date VARCHAR(255) NOT NULL,
    candidate_id BIGINT,
    conducted_by BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT candidate_assessments_candidate_id_foreign FOREIGN KEY (candidate_id) REFERENCES candidates(id) ON DELETE SET NULL,
    CONSTRAINT candidate_assessments_conducted_by_foreign FOREIGN KEY (conducted_by) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT candidate_assessments_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT candidate_assessments_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS candidate_assessments_candidate_id_index ON candidate_assessments (candidate_id);
CREATE INDEX IF NOT EXISTS candidate_assessments_conducted_by_index ON candidate_assessments (conducted_by);
CREATE INDEX IF NOT EXISTS candidate_assessments_creator_id_index ON candidate_assessments (creator_id);
CREATE INDEX IF NOT EXISTS candidate_assessments_created_by_index ON candidate_assessments (created_by);
