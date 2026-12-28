-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101008_create_comparative_balance_sheets_tables.php
CREATE TABLE IF NOT EXISTS `comparative_balance_sheets` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `current_period_id` BIGINT NOT NULL,
    `previous_period_id` BIGINT NOT NULL,
    `comparison_date` DATE NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `comparative_balance_sheets_current_period_id_foreign` FOREIGN KEY (`current_period_id`) REFERENCES `balance_sheets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `comparative_balance_sheets_previous_period_id_foreign` FOREIGN KEY (`previous_period_id`) REFERENCES `balance_sheets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `comparative_balance_sheets_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `comparative_balance_sheets_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `comparative_balance_sheets_creator_id_index` (`creator_id`),
    KEY `comparative_balance_sheets_created_by_index` (`created_by`)
);
