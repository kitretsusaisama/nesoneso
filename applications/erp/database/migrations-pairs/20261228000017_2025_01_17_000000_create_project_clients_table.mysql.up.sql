-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_17_000000_create_project_clients_table.php
CREATE TABLE IF NOT EXISTS `project_clients` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `project_id` BIGINT NOT NULL,
    `client_id` BIGINT NOT NULL,
    CONSTRAINT `project_clients_project_id_foreign` FOREIGN KEY (`project_id`) REFERENCES `projects`(`id`) ON DELETE CASCADE,
    CONSTRAINT `project_clients_client_id_foreign` FOREIGN KEY (`client_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `project_clients_project_id_client_id_unique` (`project_id`, `client_id`)
);
