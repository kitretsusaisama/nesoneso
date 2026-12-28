-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103700_create_job_locations_table.php
CREATE TABLE IF NOT EXISTS `job_locations` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `remote_work` TINYINT(1) NOT NULL DEFAULT 0,
    `address` TEXT NULL,
    `city` VARCHAR(255) NULL,
    `state` VARCHAR(255) NULL,
    `country` VARCHAR(255) NULL,
    `postal_code` VARCHAR(255) NULL,
    `status` TINYINT(1) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `job_locations_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `job_locations_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `job_locations_creator_id_index` (`creator_id`),
    KEY `job_locations_created_by_index` (`created_by`)
);
