-- Generated from packages/workdo/Hrm/src/Database/Migrations/2025_10_03_072103_create_designations_table.php
CREATE TABLE IF NOT EXISTS `designations` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `designation_name` VARCHAR(255) NOT NULL,
    `branch_id` BIGINT NULL,
    `department_id` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `designations_branch_id_foreign` FOREIGN KEY (`branch_id`) REFERENCES `branches`(`id`) ON DELETE SET NULL,
    CONSTRAINT `designations_department_id_foreign` FOREIGN KEY (`department_id`) REFERENCES `departments`(`id`) ON DELETE SET NULL,
    CONSTRAINT `designations_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `designations_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `designations_creator_id_index` (`creator_id`),
    KEY `designations_created_by_index` (`created_by`)
);
