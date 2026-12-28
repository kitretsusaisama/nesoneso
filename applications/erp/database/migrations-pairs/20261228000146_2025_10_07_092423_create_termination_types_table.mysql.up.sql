-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_07_092423_create_termination_types_table.php
CREATE TABLE IF NOT EXISTS `termination_types` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `termination_type` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `termination_types_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `termination_types_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `termination_types_creator_id_index` (`creator_id`),
    KEY `termination_types_created_by_index` (`created_by`)
);
