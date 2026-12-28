-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000000_create_ticket_categories_table.php
CREATE TABLE IF NOT EXISTS `ticket_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `color` VARCHAR(255) NOT NULL DEFAULT '#000000',
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `ticket_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `ticket_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `ticket_categories_creator_id_index` (`creator_id`),
    KEY `ticket_categories_created_by_index` (`created_by`)
);
