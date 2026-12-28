-- Generated from packages/workdo/Training/src/Database/Migrations/2025_10_13_064210_create_training_feedbacks_table.php
CREATE TABLE IF NOT EXISTS `training_feedback` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `training_task_id` BIGINT NOT NULL,
    `user_id` BIGINT NOT NULL,
    `rating` INT NOT NULL DEFAULT 1,
    `comments` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `training_feedback_training_task_id_foreign` FOREIGN KEY (`training_task_id`) REFERENCES `training_tasks`(`id`) ON DELETE CASCADE,
    CONSTRAINT `training_feedback_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `training_feedback_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `training_feedback_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `training_feedback_creator_id_index` (`creator_id`),
    KEY `training_feedback_created_by_index` (`created_by`)
);
