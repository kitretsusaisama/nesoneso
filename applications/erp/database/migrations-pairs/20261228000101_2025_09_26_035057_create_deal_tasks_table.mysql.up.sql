-- Generated from packages/workdo/Lead/src/Database/Migrations/2025_09_26_035057_create_deal_tasks_table.php
CREATE TABLE IF NOT EXISTS `deal_tasks` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `deal_id` BIGINT NOT NULL,
    `name` VARCHAR(255) NOT NULL,
    `date` DATE NOT NULL,
    `priority` VARCHAR(255) NOT NULL,
    `status` VARCHAR(255) NOT NULL,
    `created_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `deal_tasks_deal_id_foreign` FOREIGN KEY (`deal_id`) REFERENCES `deals`(`id`) ON DELETE CASCADE,
    CONSTRAINT `deal_tasks_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`),
    CONSTRAINT `deal_tasks_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `deal_tasks_deal_id_index` (`deal_id`),
    KEY `deal_tasks_created_by_index` (`created_by`),
    KEY `deal_tasks_creator_id_index` (`creator_id`)
);
