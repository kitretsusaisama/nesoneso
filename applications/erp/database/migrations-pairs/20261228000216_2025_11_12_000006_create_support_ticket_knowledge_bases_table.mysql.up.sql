-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000006_create_support_ticket_knowledge_bases_table.php
CREATE TABLE IF NOT EXISTS `support_ticket_knowledge_bases` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `description` TEXT NOT NULL,
    `category` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `support_ticket_knowledge_bases_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `support_ticket_knowledge_bases_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `support_ticket_knowledge_bases_creator_id_index` (`creator_id`),
    KEY `support_ticket_knowledge_bases_created_by_index` (`created_by`)
);
