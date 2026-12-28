-- Generated from packages/workdo/Quotation/src/Database/Migrations/2025_11_11_000003_create_sales_quotation_item_taxes_table.php
CREATE TABLE IF NOT EXISTS `sales_quotation_item_taxes` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `item_id` BIGINT NOT NULL,
    `tax_name` VARCHAR(255) NOT NULL,
    `tax_rate` DECIMAL(5, 2) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `sales_quotation_item_taxes_item_id_foreign` FOREIGN KEY (`item_id`) REFERENCES `sales_quotation_items`(`id`) ON DELETE CASCADE,
    KEY `sales_quotation_item_taxes_item_id_index` (`item_id`)
);
