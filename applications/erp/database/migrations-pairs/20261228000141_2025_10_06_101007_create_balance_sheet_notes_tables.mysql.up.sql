-- Generated from packages/workdo/DoubleEntry/src/Database/Migrations/2025_10_06_101007_create_balance_sheet_notes_tables.php
CREATE TABLE IF NOT EXISTS `balance_sheet_notes` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `balance_sheet_id` BIGINT NOT NULL,
    `note_number` INT NOT NULL,
    `note_title` VARCHAR(255) NOT NULL,
    `note_content` TEXT NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `balance_sheet_notes_balance_sheet_id_foreign` FOREIGN KEY (`balance_sheet_id`) REFERENCES `balance_sheets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `balance_sheet_notes_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `balance_sheet_notes_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `balance_sheet_notes_creator_id_index` (`creator_id`),
    KEY `balance_sheet_notes_created_by_index` (`created_by`)
);
