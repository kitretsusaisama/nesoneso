-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000001_create_formbuilder_forms_table.php
CREATE TABLE IF NOT EXISTS forms (
    id BIGSERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    code VARCHAR(255) NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    default_layout VARCHAR(255) NOT NULL DEFAULT 'single' CHECK (default_layout IN ('single', 'two-column', 'card')),
    creator_id BIGINT,
    created_by BIGINT,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE,
    CONSTRAINT forms_creator_id_foreign FOREIGN KEY (creator_id) REFERENCES users(id) ON DELETE SET NULL,
    CONSTRAINT forms_created_by_foreign FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS forms_creator_id_index ON forms (creator_id);
CREATE INDEX IF NOT EXISTS forms_created_by_index ON forms (created_by);
CREATE UNIQUE INDEX IF NOT EXISTS forms_code_unique ON forms (code);
