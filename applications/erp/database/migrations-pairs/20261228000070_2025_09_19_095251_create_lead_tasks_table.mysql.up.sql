-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_19_095251_create_lead_tasks_table.php
CREATE TABLE IF NOT EXISTS `lead_tasks` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `lead_id` BIGINT NOT NULL,
    `name` VARCHAR(255) NOT NULL,
    `date` DATE NOT NULL,
    `priority` VARCHAR(255) NOT NULL,
    `status` VARCHAR(255) NOT NULL,
    `created_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `lead_tasks_lead_id_foreign` FOREIGN KEY (`lead_id`) REFERENCES `leads`(`id`) ON DELETE CASCADE,
    CONSTRAINT `lead_tasks_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`),
    CONSTRAINT `lead_tasks_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `lead_tasks_lead_id_index` (`lead_id`),
    KEY `lead_tasks_created_by_index` (`created_by`),
    KEY `lead_tasks_creator_id_index` (`creator_id`)
);
