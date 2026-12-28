-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_09_094925_create_holidays_table.php
CREATE TABLE IF NOT EXISTS `holidays` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `start_date` DATE NOT NULL,
    `end_date` DATE NOT NULL,
    `holiday_type_id` BIGINT NULL,
    `description` TEXT NULL,
    `is_paid` TINYINT(1) NOT NULL DEFAULT 1,
    `is_sync_google_calendar` TINYINT(1) NOT NULL DEFAULT 0,
    `is_sync_outlook_calendar` TINYINT(1) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `holidays_holiday_type_id_foreign` FOREIGN KEY (`holiday_type_id`) REFERENCES `holiday_types`(`id`) ON DELETE SET NULL,
    CONSTRAINT `holidays_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `holidays_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE
);
