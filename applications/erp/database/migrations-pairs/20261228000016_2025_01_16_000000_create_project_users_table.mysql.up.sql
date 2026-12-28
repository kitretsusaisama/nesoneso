-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_16_000000_create_project_users_table.php
CREATE TABLE IF NOT EXISTS `project_users` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `project_id` BIGINT NOT NULL,
    `user_id` BIGINT NOT NULL,
    CONSTRAINT `project_users_project_id_foreign` FOREIGN KEY (`project_id`) REFERENCES `projects`(`id`) ON DELETE CASCADE,
    CONSTRAINT `project_users_user_id_foreign` FOREIGN KEY (`user_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `project_users_project_id_user_id_unique` (`project_id`, `user_id`)
);
