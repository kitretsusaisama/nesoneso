-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095253_create_lead_calls_table.php
CREATE TABLE IF NOT EXISTS `lead_calls` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `lead_id` BIGINT NOT NULL,
    `subject` VARCHAR(255) NOT NULL,
    `call_type` VARCHAR(255) NOT NULL,
    `duration` VARCHAR(255) NOT NULL,
    `user_id` BIGINT NOT NULL,
    `description` TEXT NULL,
    `call_result` TEXT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `lead_calls_lead_id_foreign` FOREIGN KEY (`lead_id`) REFERENCES `leads`(`id`) ON DELETE CASCADE,
    CONSTRAINT `lead_calls_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `lead_calls_lead_id_index` (`lead_id`),
    KEY `lead_calls_user_id_index` (`user_id`)
);
