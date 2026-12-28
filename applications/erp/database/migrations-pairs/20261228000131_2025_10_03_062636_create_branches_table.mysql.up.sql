-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_03_062636_create_branches_table.php
CREATE TABLE IF NOT EXISTS `branches` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `branch_name` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `branches_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `branches_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `branches_creator_id_index` (`creator_id`),
    KEY `branches_created_by_index` (`created_by`)
);
