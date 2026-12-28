-- Generated from packages/workdo/Performance/src/Database/Migrations/2025_10_14_100004_create_performance_review_cycles_table.php
CREATE TABLE IF NOT EXISTS `performance_review_cycles` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `frequency` VARCHAR(255) NOT NULL CHECK (frequency IN ('monthly', 'quarterly', 'semi-annual', 'annual')),
    `description` TEXT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `performance_review_cycles_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `performance_review_cycles_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `performance_review_cycles_creator_id_index` (`creator_id`),
    KEY `performance_review_cycles_created_by_index` (`created_by`)
);
