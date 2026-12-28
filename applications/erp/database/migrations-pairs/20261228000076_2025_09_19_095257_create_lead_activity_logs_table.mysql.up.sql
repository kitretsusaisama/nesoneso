-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095257_create_lead_activity_logs_table.php
CREATE TABLE IF NOT EXISTS `lead_activity_logs` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `lead_id` BIGINT NOT NULL,
    `log_type` VARCHAR(255) NOT NULL,
    `remark` TEXT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `lead_activity_logs_lead_id_foreign` FOREIGN KEY (`lead_id`) REFERENCES `leads`(`id`) ON DELETE CASCADE,
    CONSTRAINT `lead_activity_logs_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `lead_activity_logs_user_id_index` (`user_id`),
    KEY `lead_activity_logs_lead_id_index` (`lead_id`)
);
