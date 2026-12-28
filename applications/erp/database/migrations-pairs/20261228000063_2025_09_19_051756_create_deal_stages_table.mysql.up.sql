-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_051756_create_deal_stages_table.php
CREATE TABLE IF NOT EXISTS `deal_stages` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `order` INT NULL,
    `pipeline_id` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deal_stages_pipeline_id_foreign` FOREIGN KEY (`pipeline_id`) REFERENCES `pipelines`(`id`) ON DELETE SET NULL,
    CONSTRAINT `deal_stages_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `deal_stages_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `deal_stages_creator_id_index` (`creator_id`),
    KEY `deal_stages_created_by_index` (`created_by`)
);
