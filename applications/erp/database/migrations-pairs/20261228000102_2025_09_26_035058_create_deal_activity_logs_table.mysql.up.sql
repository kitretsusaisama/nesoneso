-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035058_create_deal_activity_logs_table.php
CREATE TABLE IF NOT EXISTS `deal_activity_logs` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `deal_id` BIGINT NOT NULL,
    `log_type` VARCHAR(255) NOT NULL,
    `remark` TEXT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deal_activity_logs_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `deal_activity_logs_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    KEY `deal_activity_logs_user_id_index` (`user_id`),
    KEY `deal_activity_logs_deal_id_index` (`deal_id`)
);
