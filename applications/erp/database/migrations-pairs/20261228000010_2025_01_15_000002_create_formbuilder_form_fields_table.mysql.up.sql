-- Generated from packages/workdo/FormBuilder/src/Database/Migrations/2025_01_15_000002_create_formbuilder_form_fields_table.php
CREATE TABLE IF NOT EXISTS `form_fields` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `form_id` BIGINT NOT NULL,
    `label` VARCHAR(255) NOT NULL,
    `type` VARCHAR(255) NOT NULL CHECK (type IN ('text', 'email', 'number', 'tel', 'url', 'password', 'textarea', 'select', 'radio', 'checkbox', 'date', 'time')),
    `required` TINYINT(1) NOT NULL DEFAULT 0,
    `placeholder` VARCHAR(255) NULL,
    `options` JSON NULL,
    `order` INT NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `form_fields_form_id_foreign` FOREIGN KEY (`form_id`) REFERENCES `forms`(`id`) ON DELETE CASCADE,
    CONSTRAINT `form_fields_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `form_fields_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `form_fields_creator_id_index` (`creator_id`),
    KEY `form_fields_created_by_index` (`created_by`)
);
