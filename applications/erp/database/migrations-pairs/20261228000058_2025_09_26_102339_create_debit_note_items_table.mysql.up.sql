-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102339_create_debit_note_items_table.php
CREATE TABLE IF NOT EXISTS `debit_note_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `debit_note_id` BIGINT NOT NULL,
    `product_id` BIGINT NOT NULL,
    `quantity` DECIMAL(15, 2) NOT NULL,
    `unit_price` DECIMAL(15, 2) NOT NULL,
    `discount_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `discount_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `tax_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `tax_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `total_amount` DECIMAL(15, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `debit_note_items_debit_note_id_foreign` FOREIGN KEY (`debit_note_id`) REFERENCES `debit_notes`(`id`) ON DELETE CASCADE,
    KEY `debit_note_items_creator_id_index` (`creator_id`),
    KEY `debit_note_items_created_by_index` (`created_by`)
);
