-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_14_065758_create_events_table.php
CREATE TABLE IF NOT EXISTS `events` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `event_type_id` BIGINT NULL,
    `start_date` DATE NULL,
    `end_date` DATE NULL,
    `location` VARCHAR(255) NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'reject')),
    `description` TEXT NULL,
    `color` VARCHAR(255) NULL,
    `approved_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `events_event_type_id_foreign` FOREIGN KEY (`event_type_id`) REFERENCES `event_types`(`id`) ON DELETE SET NULL,
    CONSTRAINT `events_approved_by_foreign` FOREIGN KEY (`approved_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `events_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `events_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `events_creator_id_index` (`creator_id`),
    KEY `events_created_by_index` (`created_by`)
);
