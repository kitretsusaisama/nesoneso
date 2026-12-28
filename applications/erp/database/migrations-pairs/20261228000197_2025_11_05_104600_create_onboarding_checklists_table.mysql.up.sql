-- Generated from packages/workdo/Recruitment/src/Database/Migrations/2025_11_05_104600_create_onboarding_checklists_table.php
CREATE TABLE IF NOT EXISTS `onboarding_checklists` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `name` VARCHAR(255) NOT NULL,
    `description` TEXT NULL,
    `is_default` TINYINT(1) NOT NULL DEFAULT 0,
    `status` TINYINT(1) NOT NULL DEFAULT 1,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `onboarding_checklists_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `onboarding_checklists_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `onboarding_checklists_creator_id_index` (`creator_id`),
    KEY `onboarding_checklists_created_by_index` (`created_by`)
);
