-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044503_create_goal_tracking_table.php
CREATE TABLE IF NOT EXISTS `goal_tracking` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `goal_id` BIGINT NOT NULL,
    `tracking_date` DATE NOT NULL,
    `previous_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `contribution_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `current_amount` DECIMAL(15, 2) NOT NULL DEFAULT 0,
    `progress_percentage` DECIMAL(5, 2) NOT NULL DEFAULT 0,
    `days_remaining` INT NOT NULL DEFAULT 0,
    `projected_completion_date` DATE NULL,
    `on_track_status` VARCHAR(255) NOT NULL DEFAULT 'on_track' CHECK (on_track_status IN ('ahead', 'on_track', 'behind', 'critical')),
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `goal_tracking_goal_id_foreign` FOREIGN KEY (`goal_id`) REFERENCES `goals`(`id`) ON DELETE CASCADE,
    CONSTRAINT `goal_tracking_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `goal_tracking_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `goal_tracking_creator_id_index` (`creator_id`),
    KEY `goal_tracking_created_by_index` (`created_by`)
);
