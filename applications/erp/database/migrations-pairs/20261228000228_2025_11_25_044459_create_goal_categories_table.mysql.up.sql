-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044459_create_goal_categories_table.php
CREATE TABLE IF NOT EXISTS `goal_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `category_name` VARCHAR(255) NOT NULL,
    `category_code` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `goal_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `goal_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `goal_categories_creator_id_index` (`creator_id`),
    KEY `goal_categories_created_by_index` (`created_by`)
);
