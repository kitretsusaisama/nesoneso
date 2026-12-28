-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_24_095534_create_deal_emails_table.php
CREATE TABLE IF NOT EXISTS `deal_emails` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `deal_id` BIGINT NOT NULL,
    `to` VARCHAR(255) NOT NULL,
    `subject` VARCHAR(255) NOT NULL,
    `description` TEXT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deal_emails_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    KEY `deal_emails_deal_id_index` (`deal_id`)
);
