-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_25_100917_create_journal_entry_items_table.php
CREATE TABLE IF NOT EXISTS `journal_entry_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `journal_entry_id` BIGINT NOT NULL,
    `account_id` BIGINT NOT NULL,
    `description` TEXT NOT NULL,
    `debit_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `credit_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `journal_entry_items_journal_entry_id_foreign` FOREIGN KEY (`journal_entry_id`) REFERENCES `journal_entries`(`id`) ON DELETE CASCADE,
    CONSTRAINT `journal_entry_items_account_id_foreign` FOREIGN KEY (`account_id`) REFERENCES `chart_of_accounts`(`id`) ON DELETE CASCADE,
    CONSTRAINT `journal_entry_items_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `journal_entry_items_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `journal_entry_items_creator_id_index` (`creator_id`),
    KEY `journal_entry_items_created_by_index` (`created_by`),
    KEY `journal_entry_items_journal_entry_id_index` (`journal_entry_id`),
    KEY `journal_entry_items_account_id_index` (`account_id`)
);
