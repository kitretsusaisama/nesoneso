-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_18_000000_create_project_milestones_table.php
CREATE TABLE IF NOT EXISTS `project_milestones` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `project_id` BIGINT NOT NULL,
    `title` VARCHAR(255) NOT NULL,
    `cost` DECIMAL(10, 2) NULL,
    `start_date` DATE NULL,
    `end_date` DATE NULL,
    `summary` TEXT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'Incomplete',
    `progress` INT NOT NULL DEFAULT 0,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `project_milestones_project_id_foreign` FOREIGN KEY (`project_id`) REFERENCES `projects`(`id`) ON DELETE CASCADE
);
