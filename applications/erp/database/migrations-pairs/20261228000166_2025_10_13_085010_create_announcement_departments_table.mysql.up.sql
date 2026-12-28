-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_13_085010_create_announcement_departments_table.php
CREATE TABLE IF NOT EXISTS `announcement_departments` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `announcement_id` BIGINT NOT NULL,
    `department_id` BIGINT NOT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `announcement_departments_announcement_id_foreign` FOREIGN KEY (`announcement_id`) REFERENCES `announcements`(`id`) ON DELETE CASCADE,
    CONSTRAINT `announcement_departments_department_id_foreign` FOREIGN KEY (`department_id`) REFERENCES `departments`(`id`) ON DELETE CASCADE,
    CONSTRAINT `announcement_departments_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `announcement_departments_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `announcement_departments_announcement_id_department_id_unique` (`announcement_id`, `department_id`),
    KEY `announcement_departments_creator_id_index` (`creator_id`),
    KEY `announcement_departments_created_by_index` (`created_by`)
);
