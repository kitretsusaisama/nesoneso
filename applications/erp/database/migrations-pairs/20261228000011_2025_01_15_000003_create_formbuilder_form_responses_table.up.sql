-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000003_create_formbuilder_form_responses_table.php
CREATE TABLE IF NOT EXISTS form_responses (
    id BIGSERIAL PRIMARY KEY,
    form_id BIGINT NOT NULL,
    response_data JSONB NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT form_responses_form_id_foreign FOREIGN KEY (form_id) REFERENCES forms(id) ON DELETE CASCADE,
    CONSTRAINT form_responses_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT form_responses_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS form_responses_creator_id_index ON form_responses (creator_id);
CREATE INDEX IF NOT EXISTS form_responses_created_by_index ON form_responses (created_by);
