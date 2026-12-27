-- Generated from database/migrations/2025_09_26_102345_create_sales_invoice_return_items_table.php
CREATE TABLE IF NOT EXISTS `sales_invoice_return_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `return_id` BIGINT NOT NULL,
    `product_id` BIGINT NOT NULL,
    `original_invoice_item_id` BIGINT NULL,
    `original_quantity` INT NOT NULL,
    `return_quantity` INT NOT NULL,
    `unit_price` DECIMAL(15, 2) NOT NULL,
    `discount_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `discount_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `tax_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `tax_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `total_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `reason` VARCHAR(255) NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `sales_invoice_return_items_return_id_foreign` FOREIGN KEY (`return_id`) REFERENCES `sales_invoice_returns`(`id`) ON DELETE CASCADE
);
