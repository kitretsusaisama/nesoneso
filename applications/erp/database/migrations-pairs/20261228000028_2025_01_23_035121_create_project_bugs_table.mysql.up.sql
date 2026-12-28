-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_23_035121_create_project_bugs_table.php
CREATE TABLE IF NOT EXISTS `project_bugs` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `project_id` BIGINT NOT NULL,
    `title` VARCHAR(255) NOT NULL,
    `priority` VARCHAR(255) NOT NULL DEFAULT 'Medium' CHECK (priority IN ('High', 'Medium', 'Low')),
    `assigned_to` JSON NULL,
    `stage_id` BIGINT NULL,
    `description` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `project_bugs_project_id_foreign` FOREIGN KEY (`project_id`) REFERENCES `projects`(`id`) ON DELETE CASCADE,
    CONSTRAINT `project_bugs_stage_id_foreign` FOREIGN KEY (`stage_id`) REFERENCES `bug_stages`(`id`) ON DELETE CASCADE,
    CONSTRAINT `project_bugs_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `project_bugs_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `project_bugs_project_id_index` (`project_id`),
    KEY `project_bugs_stage_id_index` (`stage_id`),
    KEY `project_bugs_creator_id_index` (`creator_id`),
    KEY `project_bugs_created_by_index` (`created_by`)
);
