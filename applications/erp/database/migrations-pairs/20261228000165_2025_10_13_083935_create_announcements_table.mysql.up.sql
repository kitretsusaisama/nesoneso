-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_13_083935_create_announcements_table.php
CREATE TABLE IF NOT EXISTS `announcements` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `title` VARCHAR(255) NOT NULL,
    `announcement_category_id` BIGINT NULL,
    `start_date` DATE NULL,
    `end_date` DATE NULL,
    `priority` VARCHAR(255) NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('active', 'inactive', 'draft')),
    `description` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `approved_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `announcements_announcement_category_id_foreign` FOREIGN KEY (`announcement_category_id`) REFERENCES `announcement_categories`(`id`) ON DELETE SET NULL,
    CONSTRAINT `announcements_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `announcements_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `announcements_approved_by_foreign` FOREIGN KEY (`approved_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    KEY `announcements_creator_id_index` (`creator_id`),
    KEY `announcements_created_by_index` (`created_by`),
    KEY `announcements_approved_by_index` (`approved_by`)
);
