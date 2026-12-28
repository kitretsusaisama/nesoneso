-- Generated from packages/workdo/Training/src/Database/Migrations/2025_10_13_064207_create_trainers_table.php
CREATE TABLE IF NOT EXISTS `trainers` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `contact` VARCHAR(20) NOT NULL,
    `email` VARCHAR(255) NOT NULL,
    `experience` VARCHAR(255) NOT NULL,
    `branch_id` BIGINT NULL,
    `department_id` BIGINT NULL,
    `expertise` TEXT NULL,
    `qualification` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `trainers_branch_id_foreign` FOREIGN KEY (`branch_id`) REFERENCES `branches`(`id`) ON DELETE SET NULL,
    CONSTRAINT `trainers_department_id_foreign` FOREIGN KEY (`department_id`) REFERENCES `departments`(`id`) ON DELETE SET NULL,
    CONSTRAINT `trainers_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `trainers_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    UNIQUE KEY `trainers_email_unique` (`email`),
    KEY `trainers_creator_id_index` (`creator_id`),
    KEY `trainers_created_by_index` (`created_by`)
);
