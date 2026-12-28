-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_103200_create_candidate_sources_table.php
CREATE TABLE IF NOT EXISTS `candidate_sources` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `is_active` TINYINT(1) NOT NULL DEFAULT 0,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `candidate_sources_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `candidate_sources_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `candidate_sources_creator_id_index` (`creator_id`),
    KEY `candidate_sources_created_by_index` (`created_by`)
);
