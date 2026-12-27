-- Generated from database/migrations/2025_09_01_000001_create_plans_table.php
CREATE TABLE IF NOT EXISTS `plans` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `number_of_users` INT NOT NULL DEFAULT 1,
    `status` TINYINT(1) NOT NULL DEFAULT 1,
    `free_plan` TINYINT(1) NOT NULL DEFAULT 0,
    `modules` JSON NULL,
    `package_price_yearly` DECIMAL(10, 2) NOT NULL DEFAULT 0,
    `package_price_monthly` DECIMAL(10, 2) NOT NULL DEFAULT 0,
    `storage_limit` INT NOT NULL DEFAULT 0,
    `trial` TINYINT(1) NOT NULL DEFAULT 0,
    `trial_days` INT NOT NULL DEFAULT 0,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `plans_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `plans_created_by_index` (`created_by`)
);
