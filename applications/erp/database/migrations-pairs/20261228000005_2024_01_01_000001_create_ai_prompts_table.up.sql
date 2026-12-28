-- Generated from packages/workdo/AIAssistant/src/Database/Migrations/2024_01_01_000001_create_ai_prompts_table.php
CREATE TABLE IF NOT EXISTS ai_prompts (
    id BIGSERIAL PRIMARY KEY,
    module VARCHAR(255),
    submodule VARCHAR(255),
    field_type VARCHAR(255) NOT NULL,
    prompt_template TEXT NOT NULL,
    description VARCHAR(255),
    status BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMP(0) WITHOUT TIME ZONE,
    updated_at TIMESTAMP(0) WITHOUT TIME ZONE
);
CREATE INDEX IF NOT EXISTS ai_prompts_module_submodule_field_type_index ON ai_prompts (module, submodule, field_type);
