-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_051742_create_pipelines_table.php
CREATE TABLE IF NOT EXISTS `pipelines` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `pipelines_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `pipelines_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `pipelines_creator_id_index` (`creator_id`),
    KEY `pipelines_created_by_index` (`created_by`)
);
