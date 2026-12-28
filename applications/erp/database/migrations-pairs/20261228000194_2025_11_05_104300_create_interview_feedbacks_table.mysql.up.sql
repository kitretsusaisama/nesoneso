-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104300_create_interview_feedbacks_table.php
CREATE TABLE IF NOT EXISTS `interview_feedbacks` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `technical_rating` INT NULL,
    `communication_rating` INT NULL,
    `cultural_fit_rating` INT NULL,
    `overall_rating` INT NULL,
    `strengths` TEXT NULL,
    `weaknesses` TEXT NULL,
    `comments` TEXT NULL,
    `recommendation` VARCHAR(255) NOT NULL DEFAULT '0',
    `interview_id` BIGINT NULL,
    `interviewer_ids` JSON NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `interview_feedbacks_interview_id_foreign` FOREIGN KEY (`interview_id`) REFERENCES `interviews`(`id`) ON DELETE SET NULL,
    CONSTRAINT `interview_feedbacks_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `interview_feedbacks_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `interview_feedbacks_interview_id_index` (`interview_id`),
    KEY `interview_feedbacks_creator_id_index` (`creator_id`),
    KEY `interview_feedbacks_created_by_index` (`created_by`)
);
