-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101006_create_balance_sheet_items_tables.php
CREATE TABLE IF NOT EXISTS `balance_sheet_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `balance_sheet_id` BIGINT NOT NULL,
    `account_id` BIGINT NOT NULL,
    `section_type` VARCHAR(255) NOT NULL CHECK (section_type IN ('assets', 'liabilities', 'equity', 'other')),
    `sub_section` VARCHAR(255) NOT NULL CHECK (sub_section IN ('current_assets', 'fixed_assets', 'other_assets', 'current_liabilities', 'long_term_liabilities', 'equity', 'other')),
    `amount` DECIMAL(15, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `balance_sheet_items_balance_sheet_id_foreign` FOREIGN KEY (`balance_sheet_id`) REFERENCES `balance_sheets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `balance_sheet_items_account_id_foreign` FOREIGN KEY (`account_id`) REFERENCES `chart_of_accounts`(`id`) ON DELETE CASCADE,
    CONSTRAINT `balance_sheet_items_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `balance_sheet_items_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `balance_sheet_items_creator_id_index` (`creator_id`),
    KEY `balance_sheet_items_created_by_index` (`created_by`)
);
