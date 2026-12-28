-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_01_18_000002_create_support_ticket_custom_pages_table.php
CREATE TABLE IF NOT EXISTS `support_ticket_custom_pages` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `slug` VARCHAR(255) NOT NULL,
    `enable_page_footer` VARCHAR(255) NOT NULL DEFAULT 'on',
    `contents` TEXT NOT NULL,
    `description` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `support_ticket_custom_pages_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `support_ticket_custom_pages_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `support_ticket_custom_pages_creator_id_index` (`creator_id`),
    KEY `support_ticket_custom_pages_created_by_index` (`created_by`)
);
