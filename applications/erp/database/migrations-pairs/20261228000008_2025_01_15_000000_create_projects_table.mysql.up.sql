-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_15_000000_create_projects_table.php
CREATE TABLE IF NOT EXISTS `projects` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `budget` DECIMAL(10, 2) NULL,
    `start_date` DATE NULL,
    `end_date` DATE NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'Ongoing' CHECK (status IN ('Ongoing', 'Onhold', 'Finished')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `projects_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `projects_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `projects_creator_id_index` (`creator_id`),
    KEY `projects_created_by_index` (`created_by`)
);
