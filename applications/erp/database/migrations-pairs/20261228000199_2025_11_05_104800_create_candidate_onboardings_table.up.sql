-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104800_create_candidate_onboardings_table.php
CREATE TABLE IF NOT EXISTS candidate_onboardings (
    id BIGSERIAL PRIMARY KEY,
    start_date DATE NOT NULL,
    status VARCHAR(255) NOT NULL DEFAULT 'Pending' CHECK (status IN ('Pending', 'In Progress', 'Completed')),
    candidate_id BIGINT NOT NULL,
    checklist_id BIGINT NOT NULL,
    buddy_employee_id BIGINT,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT candidate_onboardings_candidate_id_foreign FOREIGN KEY (candidate_id) REFERENCES candidates(id) ON DELETE CASCADE,
    CONSTRAINT candidate_onboardings_checklist_id_foreign FOREIGN KEY (checklist_id) REFERENCES onboarding_checklists(id) ON DELETE CASCADE,
    CONSTRAINT candidate_onboardings_buddy_employee_id_foreign FOREIGN KEY (buddy_employee_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT candidate_onboardings_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT candidate_onboardings_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS candidate_onboardings_candidate_id_index ON candidate_onboardings (candidate_id);
CREATE INDEX IF NOT EXISTS candidate_onboardings_checklist_id_index ON candidate_onboardings (checklist_id);
CREATE INDEX IF NOT EXISTS candidate_onboardings_buddy_employee_id_index ON candidate_onboardings (buddy_employee_id);
CREATE INDEX IF NOT EXISTS candidate_onboardings_creator_id_index ON candidate_onboardings (creator_id);
CREATE INDEX IF NOT EXISTS candidate_onboardings_created_by_index ON candidate_onboardings (created_by);
