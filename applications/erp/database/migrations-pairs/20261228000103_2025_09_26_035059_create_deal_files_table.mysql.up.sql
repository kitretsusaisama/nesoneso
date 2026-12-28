-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035059_create_deal_files_table.php
CREATE TABLE IF NOT EXISTS `deal_files` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `deal_id` BIGINT NOT NULL,
    `file_name` VARCHAR(255) NOT NULL,
    `file_path` VARCHAR(255) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deal_files_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    KEY `deal_files_deal_id_index` (`deal_id`)
);
