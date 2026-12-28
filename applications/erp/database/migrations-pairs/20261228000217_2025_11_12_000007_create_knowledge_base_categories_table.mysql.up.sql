-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000007_create_knowledge_base_categories_table.php
CREATE TABLE IF NOT EXISTS `knowledge_base_categories` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `knowledge_base_categories_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `knowledge_base_categories_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `knowledge_base_categories_creator_id_index` (`creator_id`),
    KEY `knowledge_base_categories_created_by_index` (`created_by`)
);
