-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_06_093852_create_awards_table.php
CREATE TABLE IF NOT EXISTS `awards` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `employee_id` BIGINT NOT NULL,
    `award_type_id` BIGINT NOT NULL,
    `award_date` VARCHAR(255) NOT NULL,
    `description` VARCHAR(255) NULL,
    `certificate` VARCHAR(255) NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `awards_employee_id_foreign` FOREIGN KEY (`employee_id`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    CONSTRAINT `awards_award_type_id_foreign` FOREIGN KEY (`award_type_id`) REFERENCES `award_types`(`id`) ON DELETE CASCADE,
    CONSTRAINT `awards_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `awards_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `awards_creator_id_index` (`creator_id`),
    KEY `awards_created_by_index` (`created_by`)
);
