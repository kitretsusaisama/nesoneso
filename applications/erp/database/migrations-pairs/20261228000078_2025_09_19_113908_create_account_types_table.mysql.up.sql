-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_19_113908_create_account_types_table.php
CREATE TABLE IF NOT EXISTS `account_types` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `category_id` BIGINT NOT NULL,
    `name` VARCHAR(255) NOT NULL,
    `code` VARCHAR(255) NOT NULL,
    `normal_balance` VARCHAR(255) NOT NULL CHECK (normal_balance IN ('debit', 'credit')),
    `description` TEXT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `is_system_type` TINYINT(1) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `account_types_category_id_foreign` FOREIGN KEY (`category_id`) REFERENCES `account_categories`(`id`) ON DELETE CASCADE,
    CONSTRAINT `account_types_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `account_types_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `account_types_creator_id_index` (`creator_id`),
    KEY `account_types_created_by_index` (`created_by`)
);
