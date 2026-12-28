-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103300_create_recruitment_settings_table.php
CREATE TABLE IF NOT EXISTS `recruitment_settings` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `key` VARCHAR(255) NOT NULL,
    `value` TEXT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `recruitment_settings_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `recruitment_settings_created_by_index` (`created_by`)
);
