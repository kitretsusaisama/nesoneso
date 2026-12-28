-- Generated from packages/workdo/AIAssistant/src/Database/Migrations/2024_01_01_000001_create_ai_prompts_table.php
CREATE TABLE IF NOT EXISTS `ai_prompts` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `module` VARCHAR(255) NULL,
    `submodule` VARCHAR(255) NULL,
    `field_type` VARCHAR(255) NOT NULL,
    `prompt_template` TEXT NOT NULL,
    `description` VARCHAR(255) NULL,
    `status` TINYINT(1) NOT NULL DEFAULT 1,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    KEY `ai_prompts_module_submodule_field_type_index` (`module`, `submodule`, `field_type`)
);
