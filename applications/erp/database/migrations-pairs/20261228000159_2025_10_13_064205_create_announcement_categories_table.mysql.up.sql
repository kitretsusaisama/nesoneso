-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_13_064205_create_announcement_categories_table.php
CREATE TABLE IF NOT EXISTS `announcement_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `announcement_category` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `announcement_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `announcement_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `announcement_categories_creator_id_index` (`creator_id`),
    KEY `announcement_categories_created_by_index` (`created_by`)
);
