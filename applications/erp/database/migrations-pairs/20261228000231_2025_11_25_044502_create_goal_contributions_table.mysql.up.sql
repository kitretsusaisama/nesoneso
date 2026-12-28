-- Generated from packages/workdo/Goal/src/Database/Migrations/2025_11_25_044502_create_goal_contributions_table.php
CREATE TABLE IF NOT EXISTS `goal_contributions` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `goal_id` BIGINT NOT NULL,
    `contribution_date` DATE NOT NULL,
    `contribution_amount` DECIMAL(15, 2) NOT NULL,
    `contribution_type` VARCHAR(255) NOT NULL DEFAULT 'manual' CHECK (contribution_type IN ('manual', 'automatic')),
    `reference_type` VARCHAR(255) NULL CHECK (reference_type IN ('journal_entry', 'bank_transaction', 'manual')),
    `reference_id` BIGINT NULL,
    `notes` TEXT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `goal_contributions_goal_id_foreign` FOREIGN KEY (`goal_id`) REFERENCES `goals`(`id`) ON DELETE CASCADE,
    CONSTRAINT `goal_contributions_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `goal_contributions_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `goal_contributions_creator_id_index` (`creator_id`),
    KEY `goal_contributions_created_by_index` (`created_by`)
);
