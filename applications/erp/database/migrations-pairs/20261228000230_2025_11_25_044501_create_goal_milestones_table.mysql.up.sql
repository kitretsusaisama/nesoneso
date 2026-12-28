-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044501_create_goal_milestones_table.php
CREATE TABLE IF NOT EXISTS `goal_milestones` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `goal_id` BIGINT NOT NULL,
    `milestone_name` VARCHAR(255) NOT NULL,
    `milestone_description` TEXT NULL,
    `target_amount` DECIMAL(15, 2) NOT NULL,
    `target_date` DATE NOT NULL,
    `achieved_date` DATE NULL,
    `achieved_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `status` VARCHAR(255) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'achieved')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `goal_milestones_goal_id_foreign` FOREIGN KEY (`goal_id`) REFERENCES `goals`(`id`) ON DELETE CASCADE,
    CONSTRAINT `goal_milestones_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `goal_milestones_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `goal_milestones_creator_id_index` (`creator_id`),
    KEY `goal_milestones_created_by_index` (`created_by`)
);
