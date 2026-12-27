-- Generated from database/migrations/2025_09_02_120820_create_bank_transfer_payments_table.php
CREATE TABLE IF NOT EXISTS `bank_transfer_payments` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `price` DECIMAL(10, 2) NULL,
    `order_id` VARCHAR(255) NOT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    `price_currency` VARCHAR(3) NOT NULL DEFAULT 'USD',
    `attachment` VARCHAR(255) NULL,
    `request` TEXT NULL,
    `type` VARCHAR(255) NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `bank_transfer_payments_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `bank_transfer_payments_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `bank_transfer_payments_order_id_unique` (`order_id`),
    KEY `bank_transfer_payments_created_by_index` (`created_by`)
);
