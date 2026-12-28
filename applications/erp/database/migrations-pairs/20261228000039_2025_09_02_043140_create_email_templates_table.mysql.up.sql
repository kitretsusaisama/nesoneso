-- Generated from database/migrations/2025_09_02_043140_create_email_templates_table.php
CREATE TABLE IF NOT EXISTS `email_templates` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NULL,
    `from` VARCHAR(255) NULL,
    `module_name` VARCHAR(255) NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `email_templates_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `email_templates_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `email_templates_creator_id_index` (`creator_id`),
    KEY `email_templates_created_by_index` (`created_by`)
);
