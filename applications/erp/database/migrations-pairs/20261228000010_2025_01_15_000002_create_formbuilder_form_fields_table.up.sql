-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000002_create_formbuilder_form_fields_table.php
CREATE TABLE IF NOT EXISTS form_fields (
    id BIGSERIAL PRIMARY KEY,
    form_id BIGINT NOT NULL,
    label VARCHAR(255) NOT NULL,
    type VARCHAR(255) NOT NULL CHECK (type IN ('text', 'email', 'number', 'tel', 'url', 'password', 'textarea', 'select', 'radio', 'checkbox', 'date', 'time')),
    required BOOLEAN NOT NULL DEFAULT FALSE,
    placeholder VARCHAR(255),
    options JSONB,
    "order" INTEGER NOT NULL DEFAULT 0,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT form_fields_form_id_foreign FOREIGN KEY (form_id) REFERENCES forms(id) ON DELETE CASCADE,
    CONSTRAINT form_fields_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT form_fields_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS form_fields_creator_id_index ON form_fields (creator_id);
CREATE INDEX IF NOT EXISTS form_fields_created_by_index ON form_fields (created_by);
