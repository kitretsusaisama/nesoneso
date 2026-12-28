-- Generated from packages/workdo/SupportTicket/src/Database/Migrations/2025_11_12_000008_create_ticket_fields_table.php
CREATE TABLE IF NOT EXISTS `ticket_fields` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NULL,
    `type` VARCHAR(255) NOT NULL DEFAULT 'text',
    `placeholder` VARCHAR(255) NULL,
    `width` VARCHAR(255) NOT NULL DEFAULT '6',
    `order` INT NOT NULL DEFAULT 0,
    `status` INT NOT NULL DEFAULT 1,
    `is_required` TINYINT(1) NOT NULL DEFAULT '1',
    `custom_id` INT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `ticket_fields_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `ticket_fields_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `ticket_fields_creator_id_index` (`creator_id`),
    KEY `ticket_fields_created_by_index` (`created_by`)
);
