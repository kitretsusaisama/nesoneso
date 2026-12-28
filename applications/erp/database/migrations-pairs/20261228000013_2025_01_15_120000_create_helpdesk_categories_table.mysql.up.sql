-- Generated from database/migrations/2025_01_15_120000_create_helpdesk_categories_table.php
CREATE TABLE IF NOT EXISTS `helpdesk_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `color` VARCHAR(7) NOT NULL DEFAULT '#3B82F6',
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `helpdesk_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `helpdesk_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `helpdesk_categories_creator_id_index` (`creator_id`),
    KEY `helpdesk_categories_created_by_index` (`created_by`)
);
