-- Generated from packages/workdo/Performance/src/Database/Migrations/2025_10_14_100001_create_performance_indicators_table.php
CREATE TABLE IF NOT EXISTS `performance_indicators` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `category_id` BIGINT NULL,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `measurement_unit` VARCHAR(255) NULL,
    `target_value` VARCHAR(50) NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `performance_indicators_category_id_foreign` FOREIGN KEY (`category_id`) REFERENCES `performance_indicator_categories`(`id`) ON DELETE CASCADE,
    CONSTRAINT `performance_indicators_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `performance_indicators_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `performance_indicators_category_id_index` (`category_id`),
    KEY `performance_indicators_creator_id_index` (`creator_id`),
    KEY `performance_indicators_created_by_index` (`created_by`)
);
