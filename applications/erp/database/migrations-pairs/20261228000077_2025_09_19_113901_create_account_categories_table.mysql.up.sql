-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_19_113901_create_account_categories_table.php
CREATE TABLE IF NOT EXISTS `account_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `code` VARCHAR(255) NOT NULL,
    `type` VARCHAR(255) NOT NULL CHECK (type IN ('assets', 'liabilities', 'equity', 'revenue', 'expenses')),
    `description` TEXT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 1,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `account_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `account_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `account_categories_creator_id_index` (`creator_id`),
    KEY `account_categories_created_by_index` (`created_by`)
);
