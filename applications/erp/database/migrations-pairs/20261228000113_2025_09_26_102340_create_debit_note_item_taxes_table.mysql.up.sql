-- Generated from packages/workdo/Account/src/Database/Migrations/2025_09_26_102340_create_debit_note_item_taxes_table.php
CREATE TABLE IF NOT EXISTS `debit_note_item_taxes` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `item_id` BIGINT NOT NULL,
    `tax_name` VARCHAR(255) NOT NULL,
    `tax_rate` DECIMAL(5, 2) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `debit_note_item_taxes_item_id_foreign` FOREIGN KEY (`item_id`) REFERENCES `debit_note_items`(`id`) ON DELETE CASCADE
);
