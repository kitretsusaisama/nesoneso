-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_12_17_120932_create_ip_restricts_table.php
CREATE TABLE IF NOT EXISTS `ip_restricts` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `ip` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `ip_restricts_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `ip_restricts_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `ip_restricts_creator_id_index` (`creator_id`),
    KEY `ip_restricts_created_by_index` (`created_by`)
);
