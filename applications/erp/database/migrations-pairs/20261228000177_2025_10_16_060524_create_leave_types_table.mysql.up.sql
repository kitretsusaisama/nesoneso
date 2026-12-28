-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_16_060524_create_leave_types_table.php
CREATE TABLE IF NOT EXISTS `leave_types` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `max_days_per_year` INT NULL,
    `is_paid` TINYINT(1) NOT NULL DEFAULT 0,
    `color` VARCHAR(7) NOT NULL DEFAULT '#FF6B6B',
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `leave_types_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `leave_types_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `leave_types_creator_id_index` (`creator_id`),
    KEY `leave_types_created_by_index` (`created_by`)
);
