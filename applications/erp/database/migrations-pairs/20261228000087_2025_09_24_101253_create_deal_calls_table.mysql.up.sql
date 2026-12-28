-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_24_101253_create_deal_calls_table.php
CREATE TABLE IF NOT EXISTS `deal_calls` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `deal_id` BIGINT NOT NULL,
    `subject` VARCHAR(255) NOT NULL,
    `call_type` VARCHAR(255) NOT NULL,
    `duration` VARCHAR(255) NOT NULL,
    `user_id` BIGINT NULL,
    `description` TEXT NULL,
    `call_result` TEXT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deal_calls_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    CONSTRAINT `deal_calls_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    KEY `deal_calls_deal_id_index` (`deal_id`),
    KEY `deal_calls_user_id_index` (`user_id`)
);
