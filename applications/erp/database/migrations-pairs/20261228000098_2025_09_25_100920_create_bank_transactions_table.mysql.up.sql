-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100920_create_bank_transactions_table.php
CREATE TABLE IF NOT EXISTS `bank_transactions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `bank_account_id` BIGINT NOT NULL,
    `transaction_date` DATE NOT NULL,
    `transaction_type` VARCHAR(255) NOT NULL CHECK (transaction_type IN ('debit', 'credit')),
    `reference_number` VARCHAR(255) NULL,
    `description` TEXT NOT NULL,
    `amount` DECIMAL(15, 2) NOT NULL,
    `running_balance` DECIMAL(15, 2) NOT NULL,
    `transaction_status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (transaction_status IN ('pending', 'cleared', 'cancelled')),
    `reconciliation_status` VARCHAR(255) NOT NULL DEFAULT 'unreconciled' CHECK (reconciliation_status IN ('unreconciled', 'reconciled')),
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `bank_transactions_bank_account_id_foreign` FOREIGN KEY (`bank_account_id`) REFERENCES `bank_accounts`(`id`) ON DELETE CASCADE,
    CONSTRAINT `bank_transactions_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `bank_transactions_created_by_index` (`created_by`)
);
