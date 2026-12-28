-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_03_102102_create_shifts_table.php
CREATE TABLE IF NOT EXISTS `shifts` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `shift_name` VARCHAR(255) NOT NULL,
    `is_night_shift` TINYINT(1) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `shifts_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `shifts_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `shifts_creator_id_index` (`creator_id`),
    KEY `shifts_created_by_index` (`created_by`)
);
