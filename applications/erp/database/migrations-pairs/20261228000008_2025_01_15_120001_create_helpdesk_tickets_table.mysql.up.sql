-- Generated from database/migrations/2025_01_15_120001_create_helpdesk_tickets_table.php
CREATE TABLE IF NOT EXISTS `helpdesk_tickets` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `ticket_id` VARCHAR(255) NOT NULL,
    `title` VARCHAR(255) NOT NULL,
    `description` TEXT NOT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_progress', 'resolved', 'closed')),
    `priority` VARCHAR(255) NOT NULL DEFAULT 'medium' CHECK (priority IN ('low', 'medium', 'high', 'urgent')),
    `category_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `resolved_at` TIMESTAMP NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `helpdesk_tickets_category_id_foreign` FOREIGN KEY (`category_id`) REFERENCES `helpdesk_categories`(`id`) ON DELETE SET NULL,
    CONSTRAINT `helpdesk_tickets_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `helpdesk_tickets_ticket_id_unique` (`ticket_id`),
    KEY `helpdesk_tickets_category_id_index` (`category_id`),
    KEY `helpdesk_tickets_created_by_index` (`created_by`)
);
