-- Generated from packages/workdo/ProductService/src/Database/Migrations/2025_09_09_091805_create_product_service_categories_table.php
CREATE TABLE IF NOT EXISTS `product_service_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `color` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `product_service_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`),
    CONSTRAINT `product_service_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `product_service_categories_creator_id_index` (`creator_id`),
    KEY `product_service_categories_created_by_index` (`created_by`)
);
