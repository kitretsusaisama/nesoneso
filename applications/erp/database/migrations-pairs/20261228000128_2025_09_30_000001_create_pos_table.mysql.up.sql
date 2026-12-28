-- Generated from packages/workdo/Pos/src/Database/Migrations/2025_09_30_000001_create_pos_table.php
CREATE TABLE IF NOT EXISTS `pos` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `sale_number` VARCHAR(255) NOT NULL,
    `customer_id` BIGINT NULL,
    `warehouse_id` BIGINT NULL,
    `pos_date` DATE NOT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'completed' CHECK (status IN ('completed', 'pending', 'cancelled')),
    `bank_account_id` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `pos_bank_account_id_foreign` FOREIGN KEY (`bank_account_id`) REFERENCES `bank_accounts`(`id`) ON DELETE SET NULL,
    CONSTRAINT `pos_customer_id_foreign` FOREIGN KEY (`customer_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `pos_warehouse_id_foreign` FOREIGN KEY (`warehouse_id`) REFERENCES `warehouses`(`id`) ON DELETE CASCADE,
    CONSTRAINT `pos_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `pos_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `pos_customer_id_index` (`customer_id`),
    KEY `pos_warehouse_id_index` (`warehouse_id`),
    KEY `pos_creator_id_index` (`creator_id`),
    KEY `pos_created_by_index` (`created_by`)
);
