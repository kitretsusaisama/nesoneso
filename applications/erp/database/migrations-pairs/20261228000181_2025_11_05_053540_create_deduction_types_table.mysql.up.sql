-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_11_05_053540_create_deduction_types_table.php
CREATE TABLE IF NOT EXISTS `deduction_types` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deduction_types_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `deduction_types_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `deduction_types_creator_id_index` (`creator_id`),
    KEY `deduction_types_created_by_index` (`created_by`)
);
