-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095255_create_lead_discussions_table.php
CREATE TABLE IF NOT EXISTS `lead_discussions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `lead_id` BIGINT NOT NULL,
    `comment` TEXT NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `lead_discussions_lead_id_foreign` FOREIGN KEY (`lead_id`) REFERENCES `leads`(`id`) ON DELETE CASCADE,
    CONSTRAINT `lead_discussions_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `lead_discussions_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `lead_discussions_lead_id_index` (`lead_id`),
    KEY `lead_discussions_creator_id_index` (`creator_id`),
    KEY `lead_discussions_created_by_index` (`created_by`)
);
