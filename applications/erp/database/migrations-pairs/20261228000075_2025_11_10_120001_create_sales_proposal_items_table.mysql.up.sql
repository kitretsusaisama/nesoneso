-- Generated from database/migrations/2025_11_10_120001_create_sales_proposal_items_table.php
CREATE TABLE IF NOT EXISTS `sales_proposal_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `proposal_id` BIGINT NOT NULL,
    `product_id` BIGINT NOT NULL,
    `quantity` INT NOT NULL,
    `unit_price` DECIMAL(15, 2) NOT NULL,
    `discount_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `discount_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `tax_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `tax_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `total_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `sales_proposal_items_proposal_id_foreign` FOREIGN KEY (`proposal_id`) REFERENCES `sales_proposals`(`id`) ON DELETE CASCADE,
    KEY `sales_proposal_items_proposal_id_index` (`proposal_id`),
    KEY `sales_proposal_items_product_id_index` (`product_id`)
);
