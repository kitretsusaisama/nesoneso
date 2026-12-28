-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104400_create_candidate_assessments_table.php
CREATE TABLE IF NOT EXISTS `candidate_assessments` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `assessment_name` VARCHAR(255) NOT NULL,
    `score` INT NULL,
    `max_score` INT NULL,
    `pass_fail_status` VARCHAR(255) NOT NULL DEFAULT '0',
    `comments` TEXT NULL,
    `assessment_date` VARCHAR(255) NOT NULL,
    `candidate_id` BIGINT NULL,
    `conducted_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `candidate_assessments_candidate_id_foreign` FOREIGN KEY (`candidate_id`) REFERENCES `candidates`(`id`) ON DELETE SET NULL,
    CONSTRAINT `candidate_assessments_conducted_by_foreign` FOREIGN KEY (`conducted_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `candidate_assessments_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `candidate_assessments_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `candidate_assessments_candidate_id_index` (`candidate_id`),
    KEY `candidate_assessments_conducted_by_index` (`conducted_by`),
    KEY `candidate_assessments_creator_id_index` (`creator_id`),
    KEY `candidate_assessments_created_by_index` (`created_by`)
);
