-- Generated from packages/workdo/Pos/src/Database/Migrations/2025_09_30_000002_create_pos_items_table.php
CREATE TABLE IF NOT EXISTS `pos_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `pos_id` BIGINT NULL,
    `product_id` BIGINT NULL,
    `quantity` DECIMAL(8, 2) NOT NULL,
    `price` DECIMAL(10, 2) NOT NULL,
    `subtotal` DECIMAL(10, 2) NOT NULL,
    `tax_ids` JSON NULL,
    `tax_amount` DECIMAL(10, 2) NOT NULL DEFAULT 0,
    `total_amount` DECIMAL(10, 2) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `pos_items_pos_id_foreign` FOREIGN KEY (`pos_id`) REFERENCES `pos`(`id`) ON DELETE CASCADE,
    CONSTRAINT `pos_items_product_id_foreign` FOREIGN KEY (`product_id`) REFERENCES `product_service_items`(`id`) ON DELETE CASCADE,
    CONSTRAINT `pos_items_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `pos_items_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `pos_items_pos_id_index` (`pos_id`),
    KEY `pos_items_product_id_index` (`product_id`),
    KEY `pos_items_creator_id_index` (`creator_id`),
    KEY `pos_items_created_by_index` (`created_by`)
);
