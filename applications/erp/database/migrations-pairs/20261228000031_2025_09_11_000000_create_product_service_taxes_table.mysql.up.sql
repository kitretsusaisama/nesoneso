-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_11_000000_create_product_service_taxes_table.php
CREATE TABLE IF NOT EXISTS `product_service_taxes` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `tax_name` VARCHAR(255) NOT NULL,
    `rate` DECIMAL(5, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `product_service_taxes_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`),
    CONSTRAINT `product_service_taxes_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `product_service_taxes_creator_id_index` (`creator_id`),
    KEY `product_service_taxes_created_by_index` (`created_by`)
);
