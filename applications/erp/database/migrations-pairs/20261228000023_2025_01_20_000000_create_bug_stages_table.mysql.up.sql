-- Generated from packages/workdo/Taskly/src/Database/Migrations/2025_01_20_000000_create_bug_stages_table.php
CREATE TABLE IF NOT EXISTS `bug_stages` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `color` VARCHAR(255) NOT NULL DEFAULT '#77b6ea',
    `complete` TINYINT(1) NOT NULL,
    `order` INT NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `bug_stages_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `bug_stages_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `bug_stages_creator_id_index` (`creator_id`),
    KEY `bug_stages_created_by_index` (`created_by`)
);
