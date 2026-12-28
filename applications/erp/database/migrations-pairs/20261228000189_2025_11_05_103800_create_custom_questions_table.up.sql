-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103800_create_custom_questions_table.php
CREATE TABLE IF NOT EXISTS custom_questions (
    id BIGSERIAL PRIMARY KEY,
    question VARCHAR(255) NOT NULL,
    type VARCHAR(255) NOT NULL DEFAULT 'text' CHECK (type IN ('text', 'textarea', 'select', 'radio', 'checkbox', 'date', 'number')),
    options TEXT,
    is_required BOOLEAN NOT NULL DEFAULT FALSE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INTEGER,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT custom_questions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT custom_questions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS custom_questions_creator_id_index ON custom_questions (creator_id);
CREATE INDEX IF NOT EXISTS custom_questions_created_by_index ON custom_questions (created_by);
