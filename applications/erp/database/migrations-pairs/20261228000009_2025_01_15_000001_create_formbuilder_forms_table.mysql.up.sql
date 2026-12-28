-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000001_create_formbuilder_forms_table.php
CREATE TABLE IF NOT EXISTS `forms` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `code` VARCHAR(255) NOT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `default_layout` VARCHAR(255) NOT NULL DEFAULT 'single' CHECK (default_layout IN ('single', 'two-column', 'card')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `forms_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `forms_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `forms_code_unique` (`code`),
    KEY `forms_creator_id_index` (`creator_id`),
    KEY `forms_created_by_index` (`created_by`)
);
