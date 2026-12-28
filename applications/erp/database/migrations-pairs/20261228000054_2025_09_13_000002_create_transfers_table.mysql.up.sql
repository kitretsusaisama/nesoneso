-- Generated from database/migrations/2025_09_13_000002_create_transfers_table.php
CREATE TABLE IF NOT EXISTS `transfers` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `from_warehouse` BIGINT NULL,
    `to_warehouse` BIGINT NULL,
    `product_id` BIGINT NULL,
    `quantity` DECIMAL(15, 2) NOT NULL,
    `date` DATE NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `transfers_from_warehouse_foreign` FOREIGN KEY (`from_warehouse`) REFERENCES `warehouses`(`id`) ON DELETE CASCADE,
    CONSTRAINT `transfers_to_warehouse_foreign` FOREIGN KEY (`to_warehouse`) REFERENCES `warehouses`(`id`) ON DELETE CASCADE,
    CONSTRAINT `transfers_product_id_foreign` FOREIGN KEY (`product_id`) REFERENCES `product_service_items`(`id`) ON DELETE CASCADE,
    CONSTRAINT `transfers_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `transfers_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `transfers_from_warehouse_index` (`from_warehouse`),
    KEY `transfers_to_warehouse_index` (`to_warehouse`),
    KEY `transfers_product_id_index` (`product_id`),
    KEY `transfers_creator_id_index` (`creator_id`),
    KEY `transfers_created_by_index` (`created_by`)
);
