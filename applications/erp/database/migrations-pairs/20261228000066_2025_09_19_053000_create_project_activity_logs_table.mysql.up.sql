-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_09_19_053000_create_project_activity_logs_table.php
CREATE TABLE IF NOT EXISTS `project_activity_logs` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `user_id` BIGINT NOT NULL,
    `user_type` TEXT NOT NULL,
    `project_id` BIGINT NOT NULL,
    `log_type` VARCHAR(255) NOT NULL,
    `remark` TEXT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL
);
