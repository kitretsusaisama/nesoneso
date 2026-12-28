-- Generated from database/migrations/2025_09_26_102335_create_purchase_invoice_item_taxes_table.php
CREATE TABLE IF NOT EXISTS `purchase_invoice_item_taxes` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `item_id` BIGINT NOT NULL,
    `tax_name` VARCHAR(255) NOT NULL,
    `tax_rate` DECIMAL(5, 2) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `purchase_invoice_item_taxes_item_id_foreign` FOREIGN KEY (`item_id`) REFERENCES `purchase_invoice_items`(`id`) ON DELETE CASCADE,
    KEY `purchase_invoice_item_taxes_item_id_index` (`item_id`)
);
