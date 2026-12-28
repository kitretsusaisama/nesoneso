-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104600_create_onboarding_checklists_table.php
CREATE TABLE IF NOT EXISTS onboarding_checklists (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    status BOOLEAN NOT NULL DEFAULT TRUE,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT onboarding_checklists_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT onboarding_checklists_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS onboarding_checklists_creator_id_index ON onboarding_checklists (creator_id);
CREATE INDEX IF NOT EXISTS onboarding_checklists_created_by_index ON onboarding_checklists (created_by);
