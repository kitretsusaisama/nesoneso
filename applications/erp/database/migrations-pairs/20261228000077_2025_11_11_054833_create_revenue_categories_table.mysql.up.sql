-- Generated from packages/workdo/Account/src/Database/Migrations/2025_11_11_054833_create_revenue_categories_table.php
CREATE TABLE IF NOT EXISTS `revenue_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `category_name` VARCHAR(255) NOT NULL,
    `category_code` VARCHAR(255) NOT NULL,
    `description` VARCHAR(255) NULL,
    `is_active` VARCHAR(255) NOT NULL,
    `gl_account_id` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `revenue_categories_gl_account_id_foreign` FOREIGN KEY (`gl_account_id`) REFERENCES `chart_of_accounts`(`id`) ON DELETE SET NULL,
    CONSTRAINT `revenue_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `revenue_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `revenue_categories_creator_id_index` (`creator_id`),
    KEY `revenue_categories_created_by_index` (`created_by`)
);
