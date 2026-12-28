-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104700_create_checklist_items_table.php
CREATE TABLE IF NOT EXISTS `checklist_items` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `task_name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `category` VARCHAR(255) NULL,
    `assigned_to_role` VARCHAR(255) NULL,
    `due_day` INT NULL,
    `is_required` TINYINT(1) NOT NULL DEFAULT 0,
    `status` TINYINT(1) NOT NULL DEFAULT 1,
    `checklist_id` BIGINT NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `checklist_items_checklist_id_foreign` FOREIGN KEY (`checklist_id`) REFERENCES `onboarding_checklists`(`id`) ON DELETE CASCADE,
    CONSTRAINT `checklist_items_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `checklist_items_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `checklist_items_checklist_id_index` (`checklist_id`),
    KEY `checklist_items_creator_id_index` (`creator_id`),
    KEY `checklist_items_created_by_index` (`created_by`)
);
