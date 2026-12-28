-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000004_create_formbuilder_form_conversions_table.php
CREATE TABLE IF NOT EXISTS form_conversions (
    id BIGSERIAL PRIMARY KEY,
    form_id BIGINT NOT NULL,
    module_name VARCHAR(255) NOT NULL,
    submodule_name VARCHAR(255),
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    field_mappings JSONB NOT NULL,
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT form_conversions_form_id_foreign FOREIGN KEY (form_id) REFERENCES forms(id) ON DELETE CASCADE,
    CONSTRAINT form_conversions_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT form_conversions_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS form_conversions_creator_id_index ON form_conversions (creator_id);
CREATE INDEX IF NOT EXISTS form_conversions_created_by_index ON form_conversions (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS form_conversions_form_id_unique ON form_conversions (form_id);
