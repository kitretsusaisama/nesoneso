-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104700_create_checklist_items_table.php
CREATE TABLE IF NOT EXISTS checklist_items (
    id BIGSERIAL PRIMARY KEY,
    task_name VARCHAR(255) NOT NULL,
    description TEXT,
    category VARCHAR(255),
    assigned_to_role VARCHAR(255),
    due_day INTEGER,
    is_required BOOLEAN NOT NULL DEFAULT FALSE,
    status BOOLEAN NOT NULL DEFAULT TRUE,
    checklist_id BIGINT NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT checklist_items_checklist_id_foreign FOREIGN KEY (checklist_id) REFERENCES onboarding_checklists(id) ON DELETE CASCADE,
    CONSTRAINT checklist_items_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT checklist_items_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS checklist_items_checklist_id_index ON checklist_items (checklist_id);
CREATE INDEX IF NOT EXISTS checklist_items_creator_id_index ON checklist_items (creator_id);
CREATE INDEX IF NOT EXISTS checklist_items_created_by_index ON checklist_items (created_by);
