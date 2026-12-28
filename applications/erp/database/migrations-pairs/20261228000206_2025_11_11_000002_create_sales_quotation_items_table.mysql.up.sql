-- Generated from packages/workdo/Quotation/src/Database/Migrations/2025_11_11_000002_create_sales_quotation_items_table.php
CREATE TABLE IF NOT EXISTS `sales_quotation_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `quotation_id` BIGINT NOT NULL,
    `product_id` BIGINT NOT NULL,
    `quantity` DECIMAL(10, 2) NOT NULL,
    `unit_price` DECIMAL(15, 2) NOT NULL,
    `discount_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `discount_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `tax_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `tax_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `total_amount` DECIMAL(15, 2) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `sales_quotation_items_quotation_id_foreign` FOREIGN KEY (`quotation_id`) REFERENCES `sales_quotations`(`id`) ON DELETE CASCADE,
    KEY `sales_quotation_items_quotation_id_index` (`quotation_id`),
    KEY `sales_quotation_items_product_id_index` (`product_id`)
);
