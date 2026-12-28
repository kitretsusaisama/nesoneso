-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_22_101716_create_chart_of_accounts_table.php
CREATE TABLE IF NOT EXISTS `chart_of_accounts` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `account_code` VARCHAR(255) NOT NULL,
    `account_name` VARCHAR(255) NOT NULL,
    `account_type_id` BIGINT NOT NULL,
    `parent_account_id` BIGINT NULL,
    `level` INT NOT NULL DEFAULT 1,
    `normal_balance` VARCHAR(255) NOT NULL CHECK (normal_balance IN ('debit', 'credit')),
    `opening_balance` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `current_balance` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `is_system_account` TINYINT(1) NOT NULL DEFAULT 0,
    `description` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `chart_of_accounts_account_type_id_foreign` FOREIGN KEY (`account_type_id`) REFERENCES `account_types`(`id`) ON DELETE CASCADE,
    CONSTRAINT `chart_of_accounts_parent_account_id_foreign` FOREIGN KEY (`parent_account_id`) REFERENCES `chart_of_accounts`(`id`) ON DELETE CASCADE,
    CONSTRAINT `chart_of_accounts_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `chart_of_accounts_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE SET NULL
);
