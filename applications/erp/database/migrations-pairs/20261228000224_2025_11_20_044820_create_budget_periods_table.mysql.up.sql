-- Generated from packages/workdo/BudgetPlanner/src/Database/Migrations/2025_11_20_044820_create_budget_periods_table.php
CREATE TABLE IF NOT EXISTS `budget_periods` (
    `id` BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    `period_name` VARCHAR(255) NOT NULL,
    `financial_year` VARCHAR(255) NOT NULL,
    `start_date` DATE NULL,
    `end_date` DATE NULL,
    `status` VARCHAR(255) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved', 'active', 'closed')),
    `approved_by` BIGINT NULL,
    `creator_id` BIGINT NULL,
    `created_by` BIGINT NULL,
    `created_at` TIMESTAMP NULL,
    `updated_at` TIMESTAMP NULL,
    CONSTRAINT `budget_periods_approved_by_foreign` FOREIGN KEY (`approved_by`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `budget_periods_creator_id_foreign` FOREIGN KEY (`creator_id`) REFERENCES `users`(`id`) ON DELETE SET NULL,
    CONSTRAINT `budget_periods_created_by_foreign` FOREIGN KEY (`created_by`) REFERENCES `users`(`id`) ON DELETE CASCADE,
    KEY `budget_periods_creator_id_index` (`creator_id`),
    KEY `budget_periods_created_by_index` (`created_by`)
);
