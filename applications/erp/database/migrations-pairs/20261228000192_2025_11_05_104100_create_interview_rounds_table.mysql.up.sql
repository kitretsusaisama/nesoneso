-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104100_create_interview_rounds_table.php
CREATE TABLE IF NOT EXISTS `interview_rounds` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `sequence_number` INT NULL,
    `description` TEXT NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT '0',
    `job_id` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `interview_rounds_job_id_foreign` FOREIGN KEY (`job_id`) REFERENCES `job_postings`(`id`) ON DELETE SET NULL,
    CONSTRAINT `interview_rounds_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `interview_rounds_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `interview_rounds_job_id_index` (`job_id`),
    KEY `interview_rounds_creator_id_index` (`creator_id`),
    KEY `interview_rounds_created_by_index` (`created_by`)
);
