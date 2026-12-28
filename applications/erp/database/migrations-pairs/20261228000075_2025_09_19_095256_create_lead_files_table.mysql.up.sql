-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095256_create_lead_files_table.php
CREATE TABLE IF NOT EXISTS `lead_files` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `lead_id` BIGINT NOT NULL,
    `file_name` VARCHAR(255) NOT NULL,
    `file_path` VARCHAR(255) NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `lead_files_lead_id_foreign` FOREIGN KEY (`lead_id`) REFERENCES `leads`(`id`) ON DELETE CASCADE,
    KEY `lead_files_lead_id_index` (`lead_id`)
);
