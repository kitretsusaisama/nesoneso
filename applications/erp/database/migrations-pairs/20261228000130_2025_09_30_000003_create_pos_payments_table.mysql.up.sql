-- Generated from packages/workdo/Pos/src/Database/Migrations/2025_09_30_000003_create_pos_payments_table.php
CREATE TABLE IF NOT EXISTS `pos_payments` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `pos_id` BIGINT NULL,
    `discount` DECIMAL(10, 2) NOT NULL,
    `amount` DECIMAL(10, 2) NOT NULL,
    `discount_amount` DECIMAL(10, 2) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `pos_payments_pos_id_foreign` FOREIGN KEY (`pos_id`) REFERENCES `pos`(`id`) ON DELETE CASCADE,
    CONSTRAINT `pos_payments_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `pos_payments_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `pos_payments_pos_id_index` (`pos_id`),
    KEY `pos_payments_creator_id_index` (`creator_id`),
    KEY `pos_payments_created_by_index` (`created_by`)
);
