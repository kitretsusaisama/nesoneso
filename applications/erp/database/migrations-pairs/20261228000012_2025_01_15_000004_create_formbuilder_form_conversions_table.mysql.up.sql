-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000004_create_formbuilder_form_conversions_table.php
CREATE TABLE IF NOT EXISTS `form_conversions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `form_id` BIGINT NOT NULL,
    `module_name` VARCHAR(255) NOT NULL,
    `submodule_name` VARCHAR(255) NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 0,
    `field_mappings` JSON NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `form_conversions_form_id_foreign` FOREIGN KEY (`form_id`) REFERENCES `forms`(`id`) ON DELETE CASCADE,
    CONSTRAINT `form_conversions_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `form_conversions_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `form_conversions_form_id_unique` (`form_id`),
    KEY `form_conversions_creator_id_index` (`creator_id`),
    KEY `form_conversions_created_by_index` (`created_by`)
);
