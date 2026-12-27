-- Generated from database/migrations/2025_01_15_120002_create_helpdesk_replies_table.php
CREATE TABLE IF NOT EXISTS `helpdesk_replies` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `ticket_id` BIGINT NOT NULL,
    `message` TEXT NOT NULL,
    `attachments` JSON NULL,
    `is_internal` TINYINT(1) NOT NULL DEFAULT 0,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `helpdesk_replies_ticket_id_foreign` FOREIGN KEY (`ticket_id`) REFERENCES `helpdesk_tickets`(`id`) ON DELETE CASCADE,
    CONSTRAINT `helpdesk_replies_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `helpdesk_replies_ticket_id_index` (`ticket_id`),
    KEY `helpdesk_replies_created_by_index` (`created_by`)
);
