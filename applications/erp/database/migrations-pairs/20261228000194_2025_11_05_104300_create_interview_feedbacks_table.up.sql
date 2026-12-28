-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104300_create_interview_feedbacks_table.php
CREATE TABLE IF NOT EXISTS interview_feedbacks (
    id BIGSERIAL PRIMARY KEY,
    technical_rating INTEGER,
    communication_rating INTEGER,
    cultural_fit_rating INTEGER,
    overall_rating INTEGER,
    strengths TEXT,
    weaknesses TEXT,
    comments TEXT,
    recommendation VARCHAR(255) NOT NULL DEFAULT '0',
    interview_id BIGINT,
    interviewer_ids JSONB,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT interview_feedbacks_interview_id_foreign FOREIGN KEY (interview_id) REFERENCES interviews(id) ON DELETE SET NULL,
    CONSTRAINT interview_feedbacks_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT interview_feedbacks_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS interview_feedbacks_interview_id_index ON interview_feedbacks (interview_id);
CREATE INDEX IF NOT EXISTS interview_feedbacks_creator_id_index ON interview_feedbacks (creator_id);
CREATE INDEX IF NOT EXISTS interview_feedbacks_created_by_index ON interview_feedbacks (created_by);
