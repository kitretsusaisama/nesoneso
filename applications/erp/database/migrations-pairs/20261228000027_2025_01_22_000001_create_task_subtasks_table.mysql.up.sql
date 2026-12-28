-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_22_000001_create_task_subtasks_table.php
CREATE TABLE IF NOT EXISTS `task_subtasks` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `task_id` BIGINT NOT NULL,
    `name` VARCHAR(255) NOT NULL,
    `due_date` DATE NULL,
    `is_completed` TINYINT(1) NOT NULL DEFAULT 0,
    `user_id` BIGINT NOT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `task_subtasks_task_id_foreign` FOREIGN KEY (`task_id`) REFERENCES `project_tasks`(`id`) ON DELETE CASCADE,
    CONSTRAINT `task_subtasks_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE
);
