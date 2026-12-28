-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101005_create_balance_sheets_tables.php
CREATE TABLE IF NOT EXISTS `balance_sheets` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `balance_sheet_date` DATE NOT NULL,
    `financial_year` VARCHAR(255) NOT NULL,
    `total_assets` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `total_liabilities` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `total_equity` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `is_balanced` TINYINT(1) NOT NULL DEFAULT 0,
    `status` VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'finalized')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `balance_sheets_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `balance_sheets_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `balance_sheets_creator_id_index` (`creator_id`),
    KEY `balance_sheets_created_by_index` (`created_by`)
);
